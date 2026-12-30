//! Anno Mod Loader GUID range registry and new-asset GUID policy checks
//! (2026 revision, audited 2026-12-29).
//!
//! Sources:
//!
//! * <https://github.com/anno-mods/GuidRanges> (Anno 1800 table
//!   `1800/guids.md`; live `master/1800/guids.md` fetched 2026-12-29, SHA-256
//!   `EE8409FE31DB686105DF486AB080D30B7CA955F76D199891D57B60E7F6291A4F`).
//!   A byte-identical snapshot is kept at
//!   `_research/guid-ranges/1800-guids.md` and embedded in the crate as
//!   [`BUNDLED_1800_GUID_RANGES`] (`src/1800-guids.md`) for the offline
//!   `modtool mods check --no-guidranges` mode.
//! * <https://jakobharder.github.io/anno-mod-loader/annomod/#rules> and the
//!   `annomod check` implementation (2026 clone at
//!   `_research/upstream-research/clones/anno-mod-loader/cmd/annomod/src/`):
//!   `check_guid.cc` `creatorKey` (line 10), `bundledGuidRegistry` (30),
//!   `downloadGuidRegistry` (39), `reservations` (88), `checkPersonalGuids`
//!   (165), `checkGuids` (180); `check_schema.cc` `checkMetadata` (123),
//!   `checkSchema` (261); `check_build.cc` `buildValidator` (49).
//!
//! Documented policy (Anno Mod Loader and the `annomod` CLI):
//!
//! * The official safe GUID range for new Anno 1800 assets is
//!   `1.337.471.142–2.147.483.647`.
//! * `2001000000–2001009999` is the *personal use* range. It works for local
//!   experiments but personal-use asset definitions fail publication checks.
//! * Published mods must use the creator's registered range from the GUID
//!   range registry (`CreatorName` in `modinfo.json`) or additional
//!   reservations declared in `GuidRanges`. Reservation names are matched
//!   with `creator_key` semantics (annotations such as
//!   `"Taludas (Noblesse oblige pop levels)"` are stripped, case and
//!   punctuation are ignored).
//! * Special-purpose registry reservations (`Personal use`,
//!   `reserved for special cases`, `map editor exports`) and GUIDs with
//!   overlapping owners are *not* ownership errors; `annomod` reports them as
//!   informational findings that need review.
//! * Literal asset GUID outside the safe range **without** a registered
//!   reservation is an error; a registered reservation below the safe range
//!   (e.g. `Spice it Up` `900.000–930.000`) is valid for its owner.
//! * Legacy ModTool 5.5 allocates from `1400000000` (`$G_BASEGUID`), which is
//!   not by itself a reservation: `1400000000–1400099999` belongs to the
//!   `Pawel Malecki` registry entry, so publishing legacy-allocated assets
//!   collides with another creator's range.
//! * References and patches to existing (vanilla) assets keep their GUIDs.
//! * Registry modes:
//!   - [`GuidRegistryMode::Live`]: a current registry (e.g. loaded from the
//!     live `1800/guids.md`). Unknown/unowned `GuidRanges` declarations and
//!     unregistered asset GUIDs are errors.
//!   - [`GuidRegistryMode::Snapshot`]: the bundled snapshot used by
//!     `annomod check --no-guidranges`. Personal-use GUIDs, declaration syntax
//!     and contradictions with known reservations are still checked, but
//!     entries absent from the snapshot are not rejected ("Unknown
//!     reservations are not rejected"): an unknown reservation name or an
//!     unregistered GUID is skipped (`complete = false`) instead of failing.
//!
//! Live registry rows relevant to the port: safe range
//! `1337471142–2147483647`; personal range `2001000000–2001009999`;
//! **Vadim** = `2000100000–2000100999`; **Simon-SAH** =
//! `1800180000–1800180999` (new row in the 2026-12-29 live table);
//! `lookup(1400000000)` = `Pawel Malecki` `1400000000–1400099999`.

use std::collections::BTreeSet;
use std::fmt;
use std::ops::RangeInclusive;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::modinfo::{GuidRangeDeclaration, PERSONAL_GUID_RANGE};

/// Official safe GUID range for new Anno 1800 assets.
pub const SAFE_GUID_RANGE: RangeInclusive<u32> = 1_337_471_142..=2_147_483_647;

/// Byte-identical copy of `_research/guid-ranges/1800-guids.md` (live
/// `anno-mods/GuidRanges` `1800/guids.md`, fetched 2026-12-29). Embedded so
/// `modtool mods check --no-guidranges` works offline without network access.
pub const BUNDLED_1800_GUID_RANGES: &str = include_str!("1800-guids.md");

/// Provenance of a [`GuidRangeRegistry`]. Mirrors `annomod`'s
/// `provenance.mode`: `current` (live registry) vs `bundled` snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GuidRegistryMode {
    /// Current registry loaded from a file (live checks).
    #[default]
    Live,
    /// Bundled snapshot: unknown reservations/unregistered GUIDs are skipped
    /// rather than rejected.
    Snapshot,
}

/// One named GUID range from the registry table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidRange {
    /// Reservation / creator name as written in the registry table
    /// (`Personal use` for the personal range).
    pub owner: String,
    /// First GUID (inclusive).
    pub start: u32,
    /// Last GUID (inclusive).
    pub end: u32,
}

impl GuidRange {
    pub fn contains(&self, guid: u32) -> bool {
        self.start <= guid && guid <= self.end
    }

    /// Number of GUIDs in the range.
    pub fn len(&self) -> u64 {
        u64::from(self.end) - u64::from(self.start) + 1
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    /// Whether this is the documented personal-use range.
    pub fn is_personal(&self) -> bool {
        creator_key(&self.owner) == "personaluse"
    }

    /// Special-purpose reservations that `annomod` never treats as an
    /// ownership error: personal use, `reserved for special cases`, and map
    /// editor exports.
    pub fn is_special(&self) -> bool {
        let key = creator_key(&self.owner);
        key == "personaluse" || key.contains("reserved") || key == "mapeditorexports"
    }
}

/// Normalized reservation/creator name used to match `CreatorName`,
/// `GuidRanges` names and registry rows. Mirrors `annomod`'s `creatorKey`:
/// bracketed annotations `(...)`, `[...]`, `{...}`, `<...>` are stripped
/// (repeatedly) and only lowercase alphanumeric characters are kept.
///
/// Examples: `"Taludas (Noblesse oblige pop levels)"` → `"taludas"`;
/// `"*Personal use*"` → `"personaluse"`; `"Vadim"` → `"vadim"`.
pub fn creator_key(name: &str) -> String {
    let mut current = name.to_owned();
    loop {
        let stripped = strip_annotations(&current);
        if stripped == current {
            break;
        }
        current = stripped;
    }
    let mut key = String::new();
    for ch in current.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                key.push(lower);
            }
        }
    }
    key
}

fn strip_annotations(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        let close = match ch {
            '(' => Some(')'),
            '[' => Some(']'),
            '{' => Some('}'),
            '<' => Some('>'),
            _ => None,
        };
        if let Some(close) = close {
            let mut lookahead = chars.clone();
            let mut found = false;
            for inner in lookahead.by_ref() {
                if inner == close {
                    found = true;
                    break;
                }
            }
            if found {
                chars = lookahead;
                continue;
            }
        }
        result.push(ch);
    }
    result
}

/// Parsed registry table for one game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuidRangeRegistry {
    /// `7` = Anno 1800.
    pub game: u32,
    /// Provenance: live file ([`GuidRegistryMode::Live`]) or the bundled
    /// snapshot ([`GuidRegistryMode::Snapshot`]).
    pub mode: GuidRegistryMode,
    /// Official safe range when the document states it.
    pub safe_range: Option<GuidRange>,
    /// The `Personal use` range when present.
    pub personal_range: Option<GuidRange>,
    /// All rows in document order (including the personal range).
    pub ranges: Vec<GuidRange>,
}

impl GuidRangeRegistry {
    /// Parse the markdown table of the registry (`README.md` or
    /// `<game>/guids.md`). The resulting registry is in
    /// [`GuidRegistryMode::Live`] mode.
    pub fn parse_markdown(game: u32, text: &str) -> Result<Self, GuidRangeError> {
        let mut registry = Self {
            game,
            ..Self::default()
        };
        for (line_index, line) in text.lines().enumerate() {
            let current_line = line_index + 1;
            let trimmed = line.trim();
            if let Some(range) = parse_safe_range_line(trimmed) {
                registry.safe_range = Some(range);
                continue;
            }
            if !trimmed.starts_with('|') {
                continue;
            }
            let cells: Vec<&str> = trimmed
                .trim_matches('|')
                .split('|')
                .map(|cell| cell.trim())
                .collect();
            if cells.len() < 3 {
                continue;
            }
            let owner = clean_owner(cells[0]);
            if owner.is_empty() || owner.to_ascii_lowercase().contains("range end") {
                continue;
            }
            let (Some(start), Some(end)) = (
                parse_guid_number(cells[cells.len() - 2]),
                parse_guid_number(cells[cells.len() - 1]),
            ) else {
                // Header or separator row.
                continue;
            };
            if start > end {
                return Err(GuidRangeError::InvalidRange {
                    line: current_line,
                    owner,
                    start,
                    end,
                });
            }
            let range = GuidRange { owner, start, end };
            if range.is_personal() {
                registry.personal_range = Some(range.clone());
            }
            registry.ranges.push(range);
        }
        if registry.ranges.is_empty() {
            return Err(GuidRangeError::NoRanges);
        }
        Ok(registry)
    }

    /// Load a registry markdown file from disk (live mode).
    pub fn load_markdown(path: &Path, game: u32) -> Result<Self, GuidRangeError> {
        let text =
            std::fs::read_to_string(path).map_err(|error| GuidRangeError::Io(error.to_string()))?;
        Self::parse_markdown(game, &text)
    }

    /// The bundled Anno 1800 snapshot ([`BUNDLED_1800_GUID_RANGES`]) in
    /// [`GuidRegistryMode::Snapshot`] mode. Mirrors `annomod check
    /// --no-guidranges` without network access.
    pub fn bundled_1800() -> Self {
        let mut registry = Self::parse_markdown(7, BUNDLED_1800_GUID_RANGES)
            .expect("bundled Anno 1800 GUID range snapshot parses");
        registry.mode = GuidRegistryMode::Snapshot;
        registry
    }

    /// Whether this is the bundled snapshot mode.
    pub fn is_snapshot(&self) -> bool {
        self.mode == GuidRegistryMode::Snapshot
    }

    /// All ranges registered for `owner` (matched with [`creator_key`]
    /// semantics: annotations, case and punctuation are ignored; the registry
    /// lists the same name several times).
    pub fn ranges_for_owner(&self, owner: &str) -> Vec<&GuidRange> {
        let wanted = creator_key(owner);
        if wanted.is_empty() {
            return Vec::new();
        }
        self.ranges
            .iter()
            .filter(|range| creator_key(&range.owner) == wanted)
            .collect()
    }

    /// The range entry containing `guid`, if any (the personal range matches
    /// as `Personal use`).
    pub fn lookup(&self, guid: u32) -> Option<&GuidRange> {
        self.ranges.iter().find(|range| range.contains(guid))
    }

    /// Every registry range containing `guid` (overlapping reservations can
    /// have different owners).
    pub fn ranges_containing(&self, guid: u32) -> Vec<&GuidRange> {
        self.ranges
            .iter()
            .filter(|range| range.contains(guid))
            .collect()
    }

    /// Personal-use range (from the table or the documented constant).
    pub fn personal(&self) -> GuidRange {
        self.personal_range.clone().unwrap_or(GuidRange {
            owner: "Personal use".to_owned(),
            start: *PERSONAL_GUID_RANGE.start(),
            end: *PERSONAL_GUID_RANGE.end(),
        })
    }

    /// Safe range for new assets (from the document or the Anno 1800
    /// constant).
    pub fn safe(&self) -> GuidRange {
        self.safe_range.clone().unwrap_or(GuidRange {
            owner: "safe range".to_owned(),
            start: *SAFE_GUID_RANGE.start(),
            end: *SAFE_GUID_RANGE.end(),
        })
    }

    /// First GUID in `owner`'s registered ranges that is not in `used`.
    /// Returns `None` when the owner has no registered range or all GUIDs of
    /// the owner's ranges are used.
    pub fn allocate(&self, owner: &str, used: &[u32]) -> Option<u32> {
        let used: BTreeSet<u32> = used.iter().copied().collect();
        for range in self.ranges_for_owner(owner) {
            let mut candidate = u64::from(range.start);
            while candidate <= u64::from(range.end) {
                let guid = candidate as u32;
                if !used.contains(&guid) {
                    return Some(guid);
                }
                candidate += 1;
            }
        }
        None
    }

    /// Whether `guid` is in the personal-use range.
    pub fn is_personal_guid(&self, guid: u32) -> bool {
        self.personal_range.as_ref().map_or_else(
            || PERSONAL_GUID_RANGE.contains(&guid),
            |range| range.contains(guid),
        )
    }

    /// Whether `guid` is in the documented safe range.
    pub fn in_safe_range(&self, guid: u32) -> bool {
        self.safe_range.as_ref().map_or_else(
            || SAFE_GUID_RANGE.contains(&guid),
            |range| range.contains(guid),
        )
    }
}

fn clean_owner(cell: &str) -> String {
    let cleaned: String = cell
        .chars()
        .filter(|ch| !matches!(ch, '*' | '_' | '`'))
        .collect();
    cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_owned()
}

fn parse_guid_number(cell: &str) -> Option<u32> {
    let trimmed = cell.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut digits = String::new();
    for ch in trimmed.chars() {
        match ch {
            '.' | ' ' | '_' => {}
            '0'..='9' => digits.push(ch),
            _ => return None,
        }
    }
    if digits.is_empty() || digits.len() > 10 {
        return None;
    }
    digits.parse::<u32>().ok()
}

fn parse_safe_range_line(line: &str) -> Option<GuidRange> {
    if !line.to_ascii_lowercase().contains("safe") {
        return None;
    }
    let (left, right) = line.split_once(" - ")?;
    let start = left
        .split(|ch: char| ch.is_whitespace() || ch == '*')
        .rev()
        .find_map(parse_guid_number)?;
    let end = right
        .split(|ch: char| ch.is_whitespace() || ch == '*' || ch == '.' || ch == ',')
        .find_map(parse_guid_number)?;
    if start > end {
        return None;
    }
    Some(GuidRange {
        owner: "safe range".to_owned(),
        start,
        end,
    })
}

/// Error-level finding for a `modinfo.json` `GuidRanges` declaration checked
/// against the loaded registry (`annomod check`: `guid-declaration`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuidDeclarationIssue {
    /// Live registry: the reservation name is unknown or the reservation's
    /// registered ranges do not cover the complete declared interval.
    UnknownOrUncovered { owner: String },
    /// Snapshot mode: an explicit GUID/range declaration contradicts a known
    /// registry reservation (overlaps a range not owned by the declared
    /// reservation).
    ConflictsWithKnownReservation {
        owner: String,
        conflicting_owner: String,
    },
}

impl GuidDeclarationIssue {
    /// Reservation name (`GuidRanges` owner) of the invalid declaration.
    pub fn owner(&self) -> &str {
        match self {
            GuidDeclarationIssue::UnknownOrUncovered { owner } => owner,
            GuidDeclarationIssue::ConflictsWithKnownReservation { owner, .. } => owner,
        }
    }
}

impl fmt::Display for GuidDeclarationIssue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GuidDeclarationIssue::UnknownOrUncovered { owner } => write!(
                formatter,
                "GuidRanges reservation {owner:?} is unknown or does not own the complete interval in the GUID range registry"
            ),
            GuidDeclarationIssue::ConflictsWithKnownReservation {
                owner,
                conflicting_owner,
            } => write!(
                formatter,
                "GuidRanges interval for {owner:?} conflicts with a known reservation for {conflicting_owner:?}"
            ),
        }
    }
}

/// Whether sorted/clipped registered ranges of one owner fully cover
/// `start..=end`.
fn covered_by_ranges(start: u32, end: u32, ranges: &[&GuidRange]) -> bool {
    let mut clipped: Vec<(u32, u32)> = ranges
        .iter()
        .map(|range| (range.start.max(start), range.end.min(end)))
        .filter(|(left, right)| left <= right)
        .collect();
    clipped.sort_unstable();
    let mut next = u64::from(start);
    let end = u64::from(end);
    for (left, right) in clipped {
        if u64::from(right) < next {
            continue;
        }
        if u64::from(left) > next {
            return false;
        }
        if u64::from(right) >= end {
            return true;
        }
        next = u64::from(right) + 1;
    }
    false
}

/// Validate `modinfo.json` `GuidRanges` declarations against a registry
/// (`annomod check`: invalid `GuidRanges` declarations are errors).
///
/// * [`GuidRegistryMode::Live`]: a name declaration must match at least one
///   non-special registered reservation; an explicit GUID/range declaration
///   must be completely covered by registered ranges of that reservation
///   name. Otherwise [`GuidDeclarationIssue::UnknownOrUncovered`].
/// * [`GuidRegistryMode::Snapshot`]: unknown names/ranges absent from the
///   bundled snapshot are not rejected; an explicit range that overlaps a
///   known reservation not covered by the declared owner is
///   [`GuidDeclarationIssue::ConflictsWithKnownReservation`].
///
/// Syntax errors (empty name, reversed range, non-numeric GUID) are reported
/// by [`crate::modinfo::ModInfo::validate`]; malformed entries are ignored
/// here.
pub fn validate_guid_range_declarations(
    declarations: &[GuidRangeDeclaration],
    registry: &GuidRangeRegistry,
) -> Vec<GuidDeclarationIssue> {
    let snapshot = registry.is_snapshot();
    let mut issues = Vec::new();
    for declaration in declarations {
        match declaration {
            GuidRangeDeclaration::Name(name) => {
                let key = creator_key(name);
                if key.is_empty() {
                    continue;
                }
                let known = registry
                    .ranges
                    .iter()
                    .any(|range| !range.is_special() && creator_key(&range.owner) == key);
                if !known && !snapshot {
                    issues.push(GuidDeclarationIssue::UnknownOrUncovered {
                        owner: name.clone(),
                    });
                }
            }
            GuidRangeDeclaration::Range { start, end, owner } => {
                if start > end || owner.trim().is_empty() {
                    continue;
                }
                let key = creator_key(owner);
                let matches: Vec<&GuidRange> = if key.is_empty() {
                    Vec::new()
                } else {
                    registry
                        .ranges
                        .iter()
                        .filter(|range| {
                            !range.is_special()
                                && creator_key(&range.owner) == key
                                && range.end >= *start
                                && range.start <= *end
                        })
                        .collect()
                };
                let complete = !matches.is_empty() && covered_by_ranges(*start, *end, &matches);
                if snapshot {
                    let conflict = registry.ranges.iter().find_map(|range| {
                        if range.end < *start || range.start > *end {
                            return None;
                        }
                        let overlap_start = (*start).max(range.start);
                        let overlap_end = (*end).min(range.end);
                        (!covered_by_ranges(overlap_start, overlap_end, &matches))
                            .then(|| range.owner.clone())
                    });
                    if let Some(conflicting_owner) = conflict {
                        issues.push(GuidDeclarationIssue::ConflictsWithKnownReservation {
                            owner: owner.clone(),
                            conflicting_owner,
                        });
                    }
                } else if !complete {
                    issues.push(GuidDeclarationIssue::UnknownOrUncovered {
                        owner: owner.clone(),
                    });
                }
            }
        }
    }
    issues
}

/// Publication-check finding for one new-asset GUID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuidIssue {
    /// `annomod`: personal-use asset GUID definition.
    PersonalUse { guid: u32 },
    /// `annomod`: missing CreatorName when adding assets.
    MissingCreatorName { guid: u32 },
    /// `annomod`: literal asset GUID outside the safe range without a
    /// registered reservation.
    OutsideSafeRange { guid: u32 },
    /// `annomod`: unregistered asset GUID.
    Unregistered { guid: u32 },
    /// `annomod`: asset GUID outside CreatorName and declared GuidRanges
    /// reservations.
    OutsideCreatorRange { guid: u32, actual_owner: String },
    /// `guid` falls in a declared GuidRanges override whose reservation is not
    /// registered in the loaded registry (live mode).
    UnregisteredReservation { guid: u32, reservation: String },
}

impl fmt::Display for GuidIssue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GuidIssue::PersonalUse { guid } => write!(
                formatter,
                "GUID {guid}: personal-use asset GUID definition ({}–{}); use the creator's registered range before publishing",
                PERSONAL_GUID_RANGE.start(),
                PERSONAL_GUID_RANGE.end()
            ),
            GuidIssue::MissingCreatorName { guid } => write!(
                formatter,
                "GUID {guid}: missing CreatorName when adding assets"
            ),
            GuidIssue::OutsideSafeRange { guid } => write!(
                formatter,
                "GUID {guid}: asset GUID outside the safe range {}–{} without a registered reservation",
                SAFE_GUID_RANGE.start(),
                SAFE_GUID_RANGE.end()
            ),
            GuidIssue::Unregistered { guid } => {
                write!(formatter, "GUID {guid}: unregistered asset GUID")
            }
            GuidIssue::OutsideCreatorRange { guid, actual_owner } => write!(
                formatter,
                "GUID {guid}: outside CreatorName and declared GuidRanges reservations (registered to {actual_owner:?})"
            ),
            GuidIssue::UnregisteredReservation { guid, reservation } => write!(
                formatter,
                "GUID {guid}: declared reservation {reservation:?} is not present in the GUID range registry"
            ),
        }
    }
}

/// Publication checks for new-asset GUIDs (`annomod check` rules) using the
/// loaded registry, `CreatorName` and `modinfo.json` `GuidRanges` declarations.
///
/// When `registry` is `None` only the checks that need no registry data run
/// (personal-use range, safe range, missing CreatorName). With a registry in
/// [`GuidRegistryMode::Snapshot`] mode (bundled snapshot), personal-use GUIDs
/// and ownership against known reservations are still checked, but GUIDs and
/// reservations absent from the snapshot are skipped rather than rejected.
///
/// This wrapper keeps the historical behaviour of requiring `CreatorName` for
/// every checked asset GUID; `check_mod_path` uses the crate-internal variant
/// that only requires it when the mod actually adds asset definitions
/// (`GUID` + `Template`/`BaseAssetGUID`), matching the 2026 rule.
pub fn check_new_asset_guids(
    guids: &[u32],
    creator_name: Option<&str>,
    declarations: &[GuidRangeDeclaration],
    registry: Option<&GuidRangeRegistry>,
) -> Vec<GuidIssue> {
    check_new_asset_guids_with_options(guids, creator_name, declarations, registry, true)
}

pub(crate) fn check_new_asset_guids_with_options(
    guids: &[u32],
    creator_name: Option<&str>,
    declarations: &[GuidRangeDeclaration],
    registry: Option<&GuidRangeRegistry>,
    require_creator: bool,
) -> Vec<GuidIssue> {
    let mut issues = Vec::new();
    let creator = creator_name.map(str::trim).filter(|name| !name.is_empty());
    let creator_key_value = creator.map(creator_key).filter(|key| !key.is_empty());
    for &guid in guids {
        let personal = registry
            .map(|registry| registry.is_personal_guid(guid))
            .unwrap_or_else(|| PERSONAL_GUID_RANGE.contains(&guid));
        if personal {
            issues.push(GuidIssue::PersonalUse { guid });
            continue;
        }
        let Some(registry) = registry else {
            let in_safe = SAFE_GUID_RANGE.contains(&guid);
            if !in_safe {
                issues.push(GuidIssue::OutsideSafeRange { guid });
                continue;
            }
            if creator.is_none() && require_creator {
                issues.push(GuidIssue::MissingCreatorName { guid });
            }
            continue;
        };
        let matches = registry.ranges_containing(guid);
        if registry.is_snapshot() && matches.is_empty() {
            // Bundled snapshot: an absent entry is not proof of an
            // unregistered GUID; annomod skips it and marks checks incomplete.
            continue;
        }
        if matches.is_empty() {
            if !registry.in_safe_range(guid) {
                issues.push(GuidIssue::OutsideSafeRange { guid });
            } else {
                issues.push(GuidIssue::Unregistered { guid });
            }
            continue;
        }
        // Special-purpose reservations and overlapping owners are
        // informational in annomod (ownership needs review), not errors.
        let mut owner_keys = BTreeSet::new();
        let mut special = false;
        for range in &matches {
            owner_keys.insert(creator_key(&range.owner));
            special |= range.is_special();
        }
        if special || owner_keys.len() > 1 {
            continue;
        }
        let Some(creator_key_value) = creator_key_value.as_deref() else {
            if require_creator {
                issues.push(GuidIssue::MissingCreatorName { guid });
            }
            continue;
        };
        let registered_owner = &matches[0].owner;
        let registered_key = creator_key(registered_owner);

        // A GuidRanges object entry explicitly maps this GUID/range to a
        // reservation name ("mapped to its reservation name").
        if let Some(owner) = declarations
            .iter()
            .find_map(|declaration| match declaration {
                GuidRangeDeclaration::Name(_) => None,
                GuidRangeDeclaration::Range { start, end, owner } => {
                    (*start <= guid && guid <= *end).then_some(owner.as_str())
                }
            })
        {
            let owner_key = creator_key(owner);
            let belongs_to_owner = !owner_key.is_empty() && registered_key == owner_key;
            if owner_key == creator_key_value || belongs_to_owner {
                continue;
            }
            if !registry.is_snapshot() {
                issues.push(GuidIssue::UnregisteredReservation {
                    guid,
                    reservation: owner.to_owned(),
                });
                continue;
            }
            // Snapshot mode does not reject unknown reservations; fall
            // through to the regular ownership check.
        }

        // CreatorName implicitly authorizes all registered ranges bearing
        // that name.
        if registered_key == creator_key_value {
            continue;
        }
        // Additional reservation names in `GuidRanges` authorize the
        // registered ranges of those names.
        let extra = declarations.iter().any(|declaration| match declaration {
            GuidRangeDeclaration::Name(name) => {
                let key = creator_key(name);
                key == registered_key
                    && registry
                        .ranges_for_owner(name)
                        .iter()
                        .any(|range| range.contains(guid))
            }
            GuidRangeDeclaration::Range { .. } => false,
        });
        if !extra {
            issues.push(GuidIssue::OutsideCreatorRange {
                guid,
                actual_owner: registered_owner.clone(),
            });
        }
    }
    issues
}

/// Errors from parsing or loading a GUID range registry.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum GuidRangeError {
    #[error("GUID range registry I/O error: {0}")]
    Io(String),
    #[error("no GUID range rows found in the registry document")]
    NoRanges,
    #[error("invalid GUID range on line {line} ({owner:?}: {start}–{end})")]
    InvalidRange {
        line: usize,
        owner: String,
        start: u32,
        end: u32,
    },
}
