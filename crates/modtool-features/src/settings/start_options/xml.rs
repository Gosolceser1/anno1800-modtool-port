//! Writing the `<ModOp>` elements.

use super::*;

#[derive(Debug)]
enum XmlContent {
    Text(String),
    Element(XmlNode),
}

#[derive(Debug)]
pub(super) struct XmlNode {
    name: &'static str,
    attrs: Vec<(&'static str, String)>,
    content: Vec<XmlContent>,
}

impl XmlNode {
    pub(super) fn new(name: &'static str) -> Self {
        Self {
            name,
            attrs: Vec::new(),
            content: Vec::new(),
        }
    }

    pub(super) fn attr(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.attrs.push((name, value.into()));
        self
    }

    pub(super) fn child(mut self, child: XmlNode) -> Self {
        self.content.push(XmlContent::Element(child));
        self
    }

    pub(super) fn text(name: &'static str, value: impl fmt::Display) -> Self {
        Self {
            name,
            attrs: Vec::new(),
            content: vec![XmlContent::Text(value.to_string())],
        }
    }
}

fn xml_escape_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(character),
        }
    }
    out
}

fn xml_escape_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' => out.push_str("&#xD;"),
            '\n' => out.push_str("&#xA;"),
            '\t' => out.push_str("&#x9;"),
            _ => out.push(character),
        }
    }
    out
}

fn xml_indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn write_xml_node(out: &mut String, depth: usize, node: &XmlNode) {
    xml_indent(out, depth);
    out.push('<');
    out.push_str(node.name);
    for (name, value) in &node.attrs {
        out.push(' ');
        out.push_str(name);
        out.push_str("=\"");
        out.push_str(&xml_escape_attr(value));
        out.push('"');
    }
    if node.content.is_empty() {
        out.push_str(" />\r\n");
        return;
    }
    if node.content.len() == 1
        && let XmlContent::Text(text) = &node.content[0]
    {
        out.push('>');
        out.push_str(&xml_escape_text(text));
        out.push_str("</");
        out.push_str(node.name);
        out.push_str(">\r\n");
        return;
    }
    out.push_str(">\r\n");
    for content in &node.content {
        if let XmlContent::Element(child) = content {
            write_xml_node(out, depth + 1, child);
        }
    }
    xml_indent(out, depth);
    out.push_str("</");
    out.push_str(node.name);
    out.push_str(">\r\n");
}

pub(super) fn render_modops_document(children: &[XmlNode]) -> String {
    let mut out = String::from("<ModOps>\r\n");
    for child in children {
        write_xml_node(&mut out, 1, child);
    }
    out.push_str("</ModOps>");
    out
}

pub(super) fn start_credits_modop(path: &str, amount: u32) -> XmlNode {
    XmlNode::new("ModOp")
        .attr("Type", "replace")
        .attr("GUID", "2002450")
        .attr("Path", path)
        .child(
            XmlNode::new("Item")
                .child(XmlNode::text("MetaProduct", "1010017"))
                .child(XmlNode::text("amount", amount)),
        )
}

pub(super) fn locked_modop(kind: &str, guid: &str, path: &str) -> XmlNode {
    XmlNode::new("ModOp")
        .attr("Type", kind)
        .attr("GUID", guid)
        .attr("Path", path)
        .child(XmlNode::text("DefaultLockedState", "0"))
}

pub(super) fn remove_islands_modop(guids: &str) -> XmlNode {
    XmlNode::new("ModOp")
        .attr("Type", "remove")
        .attr("GUID", guids)
        .attr(
            "Path",
            "/Values/RandomIsland/IslandRegion | /Values/RandomIsland/IslandDifficulty | /Values/RandomIsland/IslandType",
        )
}

pub(super) fn southern_island_add_modop(guid: &str, allow_sandbox: bool) -> XmlNode {
    let mut node = XmlNode::new("ModOp")
        .attr("Type", "add")
        .attr("GUID", guid)
        .attr("Path", "/Values/RandomIsland")
        .child(XmlNode::text("IslandRegion", "Colony01"))
        .child(XmlNode::text("IslandDifficulty", "Normal;Hard"))
        .child(XmlNode::text("IslandType", "Normal;Starter"));
    if allow_sandbox {
        node = node.child(XmlNode::text(
            "AllowedGameType",
            "SandboxSingleplayer;SandboxMultilayer",
        ));
    }
    node
}
