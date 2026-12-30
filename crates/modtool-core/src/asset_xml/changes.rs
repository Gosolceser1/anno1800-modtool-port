//! Saving only what was changed.
//!
//! The editors of the original write whole sections with what their windows show, so an asset loses
//! everything else when it is saved. Here an editor writes twice, with the values as they were read
//! and with the edited ones, and only the difference gets into the asset.

use super::{Document, NodeId, XmlError};

impl Document {
    /// Does to the document what `after` does differently from `before`. Both write into copies.
    /// The head of an asset (`Template` and `Standard`) is always the one of `after`. With another
    /// template the asset also gets everything of `after` that it does not have: until now these
    /// values came from the old template.
    pub fn write_changes<E: From<XmlError>>(
        &mut self,
        before: impl FnOnce(&mut Document) -> Result<(), E>,
        after: impl FnOnce(&mut Document) -> Result<(), E>,
    ) -> Result<(), E> {
        let xml = self.to_string();
        let (mut old, mut new) = (Document::parse(&xml)?, Document::parse(&xml)?);
        before(&mut old)?;
        after(&mut new)?;
        let template = |document: &Document| {
            let asset = document
                .descendants_named(document.root(), "Asset")
                .next()?;
            let template = document.child_text(asset, "Template")?;
            Some(template.trim().to_owned())
        };
        let complete = template(self).is_some_and(|name| Some(name) != template(&new));
        self.apply(
            self.root(),
            (&old, old.root()),
            (&new, new.root()),
            complete,
        )?;
        for path in [&["Template"][..], &["Values", "Standard"]] {
            let [mine, written] = [&*self, &new].map(|document| {
                let asset = document
                    .descendants_named(document.root(), "Asset")
                    .next()?;
                document.find_path(asset, path)
            });
            if let (Some(mine), Some(written)) = (mine, written) {
                self.put_in_place(mine, &new, written)?;
            }
        }
        Ok(())
    }

    /// Replaces `node` with the one of another document.
    fn put_in_place(&mut self, node: NodeId, other: &Document, by: NodeId) -> Result<(), XmlError> {
        let copy = self.copy_from(other, by)?;
        if let Some(parent) = self.parent(node) {
            self.insert_before(parent, node, copy)?;
        }
        self.remove(node)
    }

    /// `node` changes like `old` became `new`.
    fn apply(
        &mut self,
        node: NodeId,
        (old, old_node): (&Document, NodeId),
        (new, new_node): (&Document, NodeId),
        complete: bool,
    ) -> Result<(), XmlError> {
        let equal = same((old, old_node), (new, new_node));
        if equal && !complete {
            return Ok(());
        }
        let mine: Vec<NodeId> = self.child_elements(node).collect();
        let before: Vec<NodeId> = old.child_elements(old_node).collect();
        let after: Vec<NodeId> = new.child_elements(new_node).collect();
        if before.is_empty() && after.is_empty() {
            if text(old, old_node) != text(new, new_node) {
                self.set_text_content(node, &text(new, new_node))?;
            }
            return Ok(());
        }
        // A number and its unit belong together: the writer may have turned both around.
        let unit = ["Value", "Percental"]
            .iter()
            .any(|name| new.child(new_node, name).is_some());
        if unit && equal {
            return Ok(());
        }
        if unit {
            for own in mine {
                self.remove(own)?;
            }
            for child in after {
                let copy = self.copy_from(new, child)?;
                self.append_child(node, copy)?;
            }
            return Ok(());
        }
        let names = [names(self, &mine), names(old, &before), names(new, &after)];
        if names.iter().all(|names| all_different(names)) {
            for &child in &after {
                let name = new.name(child).unwrap_or_default();
                let own = self.child(node, name);
                match (old.child(old_node, name), own) {
                    (Some(before), Some(own)) => {
                        self.apply(own, (old, before), (new, child), complete)?;
                    }
                    (Some(before), None) if !complete => {
                        if !same((old, before), (new, child)) {
                            let own = self.new_element(name)?;
                            self.append_child(node, own)?;
                            self.apply(own, (old, before), (new, child), complete)?;
                        }
                    }
                    (None, Some(own)) => self.put_in_place(own, new, child)?,
                    (_, None) => {
                        let copy = self.copy_from(new, child)?;
                        self.append_child(node, copy)?;
                    }
                }
            }
            for &child in &before {
                let name = old.name(child).unwrap_or_default();
                if new.child(new_node, name).is_none()
                    && let Some(own) = self.child(node, name)
                {
                    self.remove(own)?;
                }
            }
        } else if names[0] == names[1] && names[1] == names[2] {
            for ((own, before), after) in mine.into_iter().zip(before).zip(after) {
                self.apply(own, (old, before), (new, after), complete)?;
            }
        } else {
            // A list with another number of rows: rows that are still there stay as they are.
            let known = names[0] == names[1];
            let mut free: Vec<(NodeId, NodeId)> = Vec::new();
            if known {
                free.extend(mine.iter().copied().zip(before));
            }
            for &own in &mine {
                self.remove(own)?;
            }
            for child in after {
                let row = free
                    .iter()
                    .position(|&(_, before)| same((old, before), (new, child)));
                let row = match row {
                    Some(index) => free.remove(index).0,
                    None => self.copy_from(new, child)?,
                };
                self.append_child(node, row)?;
            }
        }
        Ok(())
    }

    /// `node` of another document as a new, unattached element.
    fn copy_from(&mut self, other: &Document, node: NodeId) -> Result<NodeId, XmlError> {
        let copy = self.new_element(other.name(node).unwrap_or_default())?;
        for attribute in other.attrs(node) {
            self.set_attr(copy, attribute.name(), &attribute.value())?;
        }
        let children: Vec<NodeId> = other.child_elements(node).collect();
        if children.is_empty() {
            let text = text(other, node);
            if !text.is_empty() {
                self.set_text_content(copy, &text)?;
            }
        }
        for child in children {
            let child = self.copy_from(other, child)?;
            self.append_child(copy, child)?;
        }
        Ok(copy)
    }
}

fn text(document: &Document, node: NodeId) -> String {
    let text = document.text_content(node).unwrap_or_default();
    if text.trim().is_empty() {
        String::new()
    } else {
        text.into_owned()
    }
}

fn names(document: &Document, nodes: &[NodeId]) -> Vec<String> {
    let names = nodes.iter().filter_map(|&node| document.name(node));
    names.map(str::to_owned).collect()
}

fn all_different(names: &[String]) -> bool {
    names
        .iter()
        .enumerate()
        .all(|(index, name)| !names[..index].contains(name))
}

/// Same names and texts in the same order; spaces between elements do not count.
fn same((a, a_node): (&Document, NodeId), (b, b_node): (&Document, NodeId)) -> bool {
    let children =
        |document: &Document, node| -> Vec<NodeId> { document.child_elements(node).collect() };
    let (a_children, b_children) = (children(a, a_node), children(b, b_node));
    a.name(a_node) == b.name(b_node)
        && a_children.len() == b_children.len()
        && (!a_children.is_empty() || text(a, a_node) == text(b, b_node))
        && a_children
            .into_iter()
            .zip(b_children)
            .all(|(a_child, b_child)| same((a, a_child), (b, b_child)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changed(asset: &str, before: &str, after: &str) -> String {
        let mut document = Document::parse(asset).unwrap();
        let write = |xml: &str| {
            let xml = xml.to_owned();
            move |document: &mut Document| {
                *document = Document::parse(&xml)?;
                Ok::<(), XmlError>(())
            }
        };
        document.write_changes(write(before), write(after)).unwrap();
        document.to_string()
    }

    #[test]
    fn what_both_write_does_not_count() {
        let asset = "<Values><A><Hidden>1</Hidden><X>2</X></A><B/></Values>";
        let shown = "<Values><A><X>2</X></A><B><Y>0</Y></B><C/></Values>";
        assert_eq!(changed(asset, shown, shown), asset);
        assert_eq!(
            changed(
                asset,
                shown,
                "<Values><A><X>3</X></A><B><Y>1</Y></B><C/></Values>"
            ),
            "<Values><A><Hidden>1</Hidden><X>3</X></A><B><Y>1</Y></B></Values>"
        );
    }

    #[test]
    fn rows_keep_what_the_window_does_not_show() {
        let asset = "<L><Item><P>1</P><T>9</T></Item><Item><P>2</P></Item></L>";
        let shown = "<L><Item><P>1</P></Item><Item><P>2</P></Item></L>";
        assert_eq!(
            changed(
                asset,
                shown,
                "<L><Item><P>1</P></Item><Item><P>5</P></Item></L>"
            ),
            "<L><Item><P>1</P><T>9</T></Item><Item><P>5</P></Item></L>"
        );
        // Another number of rows: the known ones stay as they are.
        assert_eq!(
            changed(
                asset,
                shown,
                "<L><Item><P>3</P></Item><Item><P>1</P></Item><Item><P>2</P></Item></L>"
            ),
            "<L><Item><P>3</P></Item><Item><P>1</P><T>9</T></Item><Item><P>2</P></Item></L>"
        );
    }

    #[test]
    fn a_number_is_changed_together_with_its_unit() {
        let asset = "<V><Fire><Value>-5</Value></Fire></V>";
        let entry =
            |value| format!("<V><Fire><Value>{value}</Value><Percental>1</Percental></Fire></V>");
        assert_eq!(changed(asset, &entry(-50), &entry(-50)), asset);
        assert_eq!(changed(asset, &entry(-50), &entry(-60)), entry(-60));
    }

    #[test]
    fn removed_and_new_entries() {
        let asset = "<V><A>1</A><B>2</B></V>";
        assert_eq!(changed(asset, asset, "<V><A>1</A></V>"), "<V><A>1</A></V>");
        assert_eq!(
            changed(asset, asset, "<V><A>1</A><B>2</B><C>3</C></V>"),
            "<V><A>1</A><B>2</B><C>3</C></V>"
        );
    }

    #[test]
    fn another_template_gets_all_values_of_the_window() {
        let asset = |template: &str, x: &str| {
            format!("<Asset><Template>{template}</Template><Values><A>{x}</A></Values></Asset>")
        };
        assert_eq!(
            changed(
                &asset("Old", "<Hidden>1</Hidden>"),
                &asset("Old", "<X>2</X>"),
                &asset("New", "<X>2</X>")
            ),
            asset("New", "<Hidden>1</Hidden><X>2</X>")
        );
    }

    #[test]
    fn the_head_is_always_written() {
        let asset = "<Asset><Values><Standard><GUID>1</GUID></Standard></Values></Asset>";
        let saved = "<Asset><Values><Standard><GUID>7</GUID></Standard></Values></Asset>";
        assert_eq!(changed(asset, saved, saved), saved);
    }
}
