//! The XML steps of the original's save functions. They take the same paths as
//! the AutoIt code (`//Values/Cost/Costs/Item[2]`), so a save function can be
//! ported line by line and writes its entries in the same order.

use super::{Document, NodeId, XmlError};

/// One part of a path: `Name`, `Name[2]`, `Name[last()]`, `Name[Child='x']`.
struct Step<'a> {
    name: &'a str,
    /// After `//`: at any depth.
    deep: bool,
    filters: Vec<&'a str>,
}

impl Document {
    /// The elements at `path`, in the order of the document. Knows what the
    /// original uses: `/`, `//`, positions, `last()`, `Child='x'`,
    /// `contains(Child,'x')` and `@attribute`.
    pub fn select(&self, path: &str) -> Vec<NodeId> {
        let mut found = vec![self.root()];
        for step in steps(path) {
            let mut next = Vec::new();
            for &node in &found {
                let parents: Vec<NodeId> = if step.deep {
                    std::iter::once(node)
                        .chain(self.descendants(node))
                        .collect()
                } else {
                    vec![node]
                };
                for parent in parents {
                    let mut hits: Vec<NodeId> = self
                        .child_elements(parent)
                        .filter(|&child| step.name == "*" || self.name(child) == Some(step.name))
                        .collect();
                    for filter in &step.filters {
                        hits = self.filtered(hits, filter);
                    }
                    for hit in hits {
                        if !next.contains(&hit) {
                            next.push(hit);
                        }
                    }
                }
            }
            found = next;
        }
        found
    }

    fn filtered(&self, nodes: Vec<NodeId>, filter: &str) -> Vec<NodeId> {
        let filter = filter.trim();
        if filter == "last()" {
            return nodes.last().copied().into_iter().collect();
        }
        if let Ok(position) = filter.parse::<usize>() {
            let index = position.checked_sub(1);
            return index
                .and_then(|index| nodes.get(index))
                .copied()
                .into_iter()
                .collect();
        }
        let contains = filter
            .strip_prefix("contains(")
            .and_then(|rest| rest.strip_suffix(')'))
            .and_then(|rest| rest.split_once(','));
        let (key, wanted) = match contains.or_else(|| filter.split_once('=')) {
            Some((key, value)) => (key.trim(), Some(value.trim().trim_matches(['\'', '"']))),
            None => (filter, None),
        };
        let fits = |value: &str| match wanted {
            Some(wanted) if contains.is_some() => value.contains(wanted),
            Some(wanted) => value == wanted,
            None => true,
        };
        let has = |&node: &NodeId| match key.strip_prefix('@') {
            Some(attribute) => self.attr(node, attribute).is_some_and(|value| fits(&value)),
            None => self
                .children_named(node, key)
                .any(|child| fits(&self.text_content(child).unwrap_or_default())),
        };
        nodes.into_iter().filter(has).collect()
    }

    /// `_XMLGETVALUE` (36293) for one value: the text at `path`.
    pub fn value(&self, path: &str) -> Option<String> {
        let node = *self.select(path).first()?;
        Some(self.text_content(node).unwrap_or_default().into_owned())
    }

    /// `_XMLDELETENODE` (36327): every element at `path`.
    pub fn delete_node(&mut self, path: &str) -> Result<(), XmlError> {
        for node in self.select(path) {
            self.remove(node)?;
        }
        Ok(())
    }

    /// `_XMLCREATECHILDNODE` (36628): a new last child in every element at
    /// `path`. Nothing happens when there is no such element.
    pub fn create_child_node(
        &mut self,
        path: &str,
        name: &str,
        value: &str,
    ) -> Result<(), XmlError> {
        self.create_child_with_attributes(path, name, &[], value)
    }

    /// `_XMLCREATECHILDWATTR` (36656).
    pub fn create_child_with_attributes(
        &mut self,
        path: &str,
        name: &str,
        attributes: &[(&str, &str)],
        value: &str,
    ) -> Result<(), XmlError> {
        for parent in self.select(path) {
            let child = self.new_element(name)?;
            for (attribute, value) in attributes {
                self.set_attr(child, attribute, value)?;
            }
            if !value.is_empty() {
                self.set_text_content(child, value)?;
            }
            self.append_child(parent, child)?;
        }
        Ok(())
    }

    /// `_XMLREPLACE` (54366): the element is deleted and stands last again.
    pub fn replace_node(&mut self, path: &str, name: &str, value: &str) -> Result<(), XmlError> {
        self.delete_node(&format!("{path}/{name}"))?;
        self.create_child_node(path, name, value)
    }
}

/// Slashes inside of `[...]` do not split.
fn steps(path: &str) -> Vec<Step<'_>> {
    let (mut parts, mut start, mut depth) = (Vec::new(), 0, 0);
    for (index, letter) in path.char_indices() {
        match letter {
            '[' => depth += 1,
            ']' => depth -= 1,
            '/' if depth == 0 => {
                parts.push(&path[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(&path[start..]);
    let mut found = Vec::new();
    // "//A" splits into "", "", "A" and "/A" into "", "A".
    let mut empty = 0;
    for part in parts {
        if part.is_empty() {
            empty += 1;
            continue;
        }
        let name_end = part.find('[').unwrap_or(part.len());
        let filters = part[name_end..]
            .split('[')
            .filter_map(|filter| filter.trim_end().strip_suffix(']'))
            .collect();
        let deep = empty >= if found.is_empty() { 2 } else { 1 };
        found.push(Step {
            name: &part[..name_end],
            deep,
            filters,
        });
        empty = 0;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASSET: &str = "<ModOps><ModOp GUID=\"5\"><Asset><Values><Cost><Costs>\
        <Item><Ingredient>1</Ingredient><Amount>7</Amount></Item>\
        <Item><Ingredient>2</Ingredient></Item></Costs></Cost>\
        <Standard><GUID>5</GUID><Name>A</Name></Standard></Values></Asset></ModOp></ModOps>";

    #[test]
    fn paths_of_the_original_find_their_elements() {
        let document = Document::parse(ASSET).unwrap();
        for (path, value) in [
            ("//Values/Standard/Name", Some("A")),
            ("ModOps/ModOp[1]/Asset/Values/Standard/GUID", Some("5")),
            ("/ModOps/ModOp/Asset//Amount", Some("7")),
            ("//Costs/Item[2]/Ingredient", Some("2")),
            ("//Costs/Item[last()]/Ingredient", Some("2")),
            ("//Item[Ingredient='1']/Amount", Some("7")),
            ("//Item[Ingredient=2]/Amount", None),
            ("//ModOp[@GUID='5']//Name", Some("A")),
            ("//ModOp[@GUID=\"6\"]//Name", None),
            ("//Standard[contains(Name,'A')]/GUID", Some("5")),
            ("Values/Standard", None),
        ] {
            assert_eq!(document.value(path).as_deref(), value, "{path}");
        }
        assert_eq!(document.select("//Item").len(), 2);
    }

    #[test]
    fn a_replaced_entry_stands_last() {
        let mut document = Document::parse(ASSET).unwrap();
        document
            .replace_node("//Values/Standard", "GUID", "6")
            .unwrap();
        document
            .replace_node("//Values/Standard", "Empty", "")
            .unwrap();
        document.replace_node("//Values/None", "Name", "B").unwrap();
        document.delete_node("//Costs/Item").unwrap();
        document
            .create_child_with_attributes("//ModOps", "ModOp", &[("Type", "add")], "")
            .unwrap();
        let xml = document.to_string();
        assert!(
            xml.contains("<Standard><Name>A</Name><GUID>6</GUID><Empty"),
            "{xml}"
        );
        assert!(xml.contains("<ModOp Type=\"add\""), "{xml}");
        assert_eq!(document.select("//Item"), []);
        assert_eq!(document.select("//Name").len(), 1);
    }
}
