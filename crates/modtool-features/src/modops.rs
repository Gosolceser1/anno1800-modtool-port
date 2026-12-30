//! Single `<ModOp>` elements of the mod files.

/// One companion `<ModOp>` emitted by a legacy save routine that could not be
/// expressed as a patch of the edited asset itself.
///
/// `op_type` keeps the exact legacy spelling/casing (`add`, `remove`,
/// `addnextSibling`, `addprevsibling`, `replace`, …) because mods in the
/// wild are written by that code.  `payload` is the already-serialized child
/// markup; `to_xml` wraps it exactly like the AutoIt line writers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModOpRequest {
    /// `Type` attribute (legacy spelling).
    pub op_type: String,
    /// `GUID` attribute (may be a comma-separated list for the legacy
    /// `EffectForward` fixes).
    pub guid: String,
    /// `Path` attribute.
    pub path: String,
    /// Child markup (empty for `remove`).
    pub payload: String,
}

impl ModOpRequest {
    /// Create a request.
    pub fn new(op_type: &str, guid: &str, path: &str, payload: impl Into<String>) -> Self {
        Self {
            op_type: op_type.to_string(),
            guid: guid.to_string(),
            path: path.to_string(),
            payload: payload.into(),
        }
    }

    /// Render the `<ModOp>` element (no XML declaration / `<ModOps>` wrapper).
    pub fn to_xml(&self) -> String {
        let mut xml = format!(
            "<ModOp Type=\"{}\" GUID=\"{}\" Path=\"{}\"",
            escape_xml_attr(&self.op_type),
            escape_xml_attr(&self.guid),
            escape_xml_attr(&self.path)
        );
        if self.payload.is_empty() && self.op_type.eq_ignore_ascii_case("remove") {
            xml.push_str(" />");
            return xml;
        }
        xml.push('>');
        xml.push_str(&self.payload);
        xml.push_str("</ModOp>");
        xml
    }
}

/// Render a `<ModOps>` document from requests.
pub fn modops_document(requests: &[ModOpRequest]) -> String {
    let mut out = String::from("<ModOps>\n");
    for request in requests {
        out.push_str(&request.to_xml());
        out.push('\n');
    }
    out.push_str("</ModOps>\n");
    out
}

/// Escape an XML attribute value.
fn escape_xml_attr(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}
