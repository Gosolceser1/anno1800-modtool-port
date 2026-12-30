//! Conversion reports and fallback diagnostics.
//!
//! `ConversionReport`, `ConversionFallback` and `ConversionFailure` describe
//! nodes whose per-node conversion failed and was tolerated, and which marked
//! fallback nodes export preserved. This module also builds the report from
//! the value tree, resolving structural node paths before internal compression
//! detaches nested subtrees.

use super::xml::ValueTree;

/// Which interpreter rule selected a node that could not be converted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FallbackRule {
    /// An explicit `/Converts/Converts/Convert` rule; holds its `Path`.
    Convert(String),
    /// The `/Converts/Default` catch-all pass.
    Default,
}

/// Why a node was left in its original representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConversionFailure {
    /// FileDBReader's `BytesizeCheck` rejected a non-string scalar before
    /// conversion (`Wrong Bytesize` / `Wrong Boolean Bytesize` log, node
    /// ignored). A `Boolean` expects exactly two hex characters (one byte);
    /// every other type expects `2 * Marshal.SizeOf(type)` hex characters.
    WrongByteSize {
        expected_hex_chars: usize,
        found_hex_chars: usize,
    },
    /// An `<Enum>` rule has no entry for the value (`RuntimeEnum.GetValue` /
    /// `GetKey` throw).
    UnknownEnumValue { value: String },
    /// Any other conversion error (`Invalid Conversion at: ...` in the
    /// original).
    InvalidValue(String),
}

impl std::fmt::Display for ConversionFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WrongByteSize {
                expected_hex_chars,
                found_hex_chars,
            } => write!(
                formatter,
                "wrong byte size: expected {expected_hex_chars} hex chars, found {found_hex_chars}"
            ),
            Self::UnknownEnumValue { value } => {
                write!(formatter, "enum has no entry for value {value:?}")
            }
            Self::InvalidValue(reason) => formatter.write_str(reason),
        }
    }
}

/// One node whose typed conversion failed and that was left unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionFallback {
    /// Rule that selected the node.
    pub rule: FallbackRule,
    /// Structural path of the node when the failure was recorded, for example
    /// `/GameSessionManager/AreaManagerData/None[2]/Data/Content/AreaObjectManager/AmbientAreaName`.
    /// Sibling indices are only added when siblings share a name.
    pub node_path: String,
    /// Element name of the unconverted node.
    pub node_name: String,
    /// Target type requested by the rule (for example `"Int32"`).
    pub target_type: &'static str,
    /// Text left in the node: raw hex on interpret, the pre-export text on
    /// export.
    pub value: String,
    /// Why conversion failed.
    pub failure: ConversionFailure,
}

/// Diagnostics collected while interpreting or exporting a document.
///
/// The original FileDBReader only prints these failures to the console; this
/// report makes them available to callers without changing the plain
/// `interpret`/`export` signatures.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConversionReport {
    fallbacks: Vec<ConversionFallback>,
    preserved: Vec<String>,
}

impl ConversionReport {
    /// Nodes whose conversion failed and that were left unchanged.
    pub fn fallbacks(&self) -> &[ConversionFallback] {
        &self.fallbacks
    }

    /// Number of failed conversions.
    pub fn len(&self) -> usize {
        self.fallbacks.len()
    }

    /// Whether no conversion failed.
    pub fn is_empty(&self) -> bool {
        self.fallbacks.is_empty()
    }

    /// Number of failures for one explicit rule path.
    pub fn count_for_rule(&self, rule_path: &str) -> usize {
        self.fallbacks
            .iter()
            .filter(|fallback| {
                matches!(&fallback.rule, FallbackRule::Convert(path) if path == rule_path)
            })
            .count()
    }

    /// Number of failures in the `<Default>` pass.
    pub fn default_count(&self) -> usize {
        self.fallbacks
            .iter()
            .filter(|fallback| fallback.rule == FallbackRule::Default)
            .count()
    }

    /// Paths of `modtool-unconverted` fallback nodes that export deliberately
    /// left untouched. Always empty for an interpret report.
    pub fn preserved(&self) -> &[String] {
        &self.preserved
    }

    /// Number of marked fallback leaves preserved by export.
    pub fn preserved_count(&self) -> usize {
        self.preserved.len()
    }
}

#[derive(Debug)]
pub(super) struct PendingFallback {
    pub(super) node_id: usize,
    pub(super) rule: FallbackRule,
    pub(super) target_type: &'static str,
    pub(super) value: String,
    pub(super) failure: ConversionFailure,
}

impl ValueTree {
    fn parent_map(&self) -> Vec<Option<usize>> {
        let mut parents = vec![None; self.nodes.len()];
        for (id, node) in self.nodes.iter().enumerate() {
            for &child in &node.children {
                if let Some(slot) = parents.get_mut(child) {
                    *slot = Some(id);
                }
            }
        }
        parents
    }

    /// XPath-like structural path with `[n]` indices only where siblings share
    /// a name. The roots themselves have no parent.
    fn node_path(&self, id: usize, parents: &[Option<usize>]) -> String {
        let mut chain = vec![id];
        let mut current = id;
        while let Some(parent) = parents.get(current).copied().flatten() {
            chain.push(parent);
            current = parent;
        }
        chain.reverse();
        let mut path = String::new();
        for (depth, &node_id) in chain.iter().enumerate() {
            let name = self.nodes[node_id].name.as_str();
            let siblings: &[usize] = if depth == 0 {
                &self.roots
            } else {
                &self.nodes[chain[depth - 1]].children
            };
            let mut same_name = siblings
                .iter()
                .filter(|&&sibling| self.nodes[sibling].name == name);
            let count = same_name.clone().count();
            path.push('/');
            path.push_str(name);
            if count > 1 {
                let position = same_name
                    .position(|&sibling| sibling == node_id)
                    .map_or(1, |index| index + 1);
                path.push('[');
                path.push_str(&position.to_string());
                path.push(']');
            }
        }
        path
    }

    pub(super) fn finish_report(
        &self,
        pending: Vec<PendingFallback>,
        preserved: &[usize],
    ) -> ConversionReport {
        if pending.is_empty() && preserved.is_empty() {
            return ConversionReport::default();
        }
        let parents = self.parent_map();
        let fallbacks = pending
            .into_iter()
            .map(|item| ConversionFallback {
                rule: item.rule,
                node_path: self.node_path(item.node_id, &parents),
                node_name: self.nodes[item.node_id].name.clone(),
                target_type: item.target_type,
                value: item.value,
                failure: item.failure,
            })
            .collect();
        let preserved = preserved
            .iter()
            .map(|&id| self.node_path(id, &parents))
            .collect();
        ConversionReport {
            fallbacks,
            preserved,
        }
    }
}
