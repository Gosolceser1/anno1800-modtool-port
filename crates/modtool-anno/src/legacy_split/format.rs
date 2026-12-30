//! "`formatXML`: comments with the names behind the numbers."

use super::*;

/// Port of the per-file part of `formatXML` (lines 854-941), without the save.
///
/// 1. remove every `<VectorElement>` anywhere in the document;
/// 2. with `comments`, insert a sanitized translated comment after every
///    element whose name is in `property_names`, that has no child markup, and
///    whose `InnerText` is a translated GUID longer than 3 UTF-16 units;
/// 3. for `Cost/Costs/Item[1..6]`, drop a direct `VectorElement` child and
///    append `<Ingredient>` with the Africa/default GUID unless one already
///    exists.
///
/// The returned [`FormatReport::template`] is the `//Asset/Template` text that
/// C# reads before the ingredient loop (used for `-t`); `None` when missing
/// instead of crashing.
pub fn format_document(
    document: &mut Document,
    comments: bool,
    property_names: &HashSet<String>,
    translator: &HashMap<String, String>,
) -> Result<FormatReport, XmlError> {
    let mut report = FormatReport::default();

    // C# lines 855-858: remove all //VectorElement nodes.
    let vectors: Vec<NodeId> = element_ids(document)
        .filter(|&node| document.name(node) == Some("VectorElement"))
        .collect();
    for vector in vectors {
        if document.parent(vector).is_some() {
            document.remove(vector)?;
            report.vector_elements_removed += 1;
        }
    }

    // C# lines 859-905: localized comments.
    if comments {
        // Snapshot like SelectNodes("//*"); inserting comments does not add
        // elements, so element order is unchanged.
        let elements: Vec<NodeId> = element_ids(document).collect();
        for element in elements {
            let Some(name) = document.name(element) else {
                continue;
            };
            if !property_names.contains(name) {
                continue;
            }
            // C# `item2.InnerXml.Contains("<")`: any child markup (element,
            // comment, PI or CDATA) disqualifies the element.
            if has_child_markup(document, element) {
                continue;
            }
            let inner_text = csharp_inner_text(document, element);
            let Some(translation) = translator.get(&inner_text) else {
                continue;
            };
            // C# `if (text2.Length <= 3) continue;` on UTF-16 length.
            if translation.encode_utf16().count() <= 3 {
                continue;
            }
            let comment_text = sanitize_comment_text(translation);
            let Ok(comment) = document.new_comment(&comment_text) else {
                // C# caught CreateComment exceptions (but could insert a
                // stale previous comment node); skip cleanly. sanitize
                // collapses every hyphen run, so this guard is defensive only.
                continue;
            };
            let Some(parent) = document.parent(element) else {
                continue;
            };
            // The legacy serializer writes the root element subtree only; a
            // C# comment inserted after the root node would end up at document
            // level and be dropped by our writer. Nothing in the property-name
            // set matches the `ModOps` root in real data, but skip it so a
            // reported inserted comment can never be invisible in the file.
            if document.node_kind(parent) == Some(NodeKind::Document) {
                continue;
            }
            document.insert_after(parent, element, comment)?;
            report.comments_inserted += 1;
        }
    }

    // C# line 907: //Asset/Template read before the ingredient loop.
    report.template = find_path_anywhere(document, &["Asset", "Template"])
        .map(|node| csharp_inner_text(document, node));

    // C# lines 906-940: Ingredient fix.
    let regions = find_path_anywhere(document, &["Building", "AssociatedRegions"])
        .map(|node| csharp_inner_text(document, node))
        .unwrap_or_default();
    let ingredients = if regions.contains("Africa") {
        &COST_GUIDS_AFRICA
    } else {
        &COST_GUIDS_DEFAULT
    };
    for position in 1..=6usize {
        let Some(item) = find_cost_item(document, position) else {
            continue;
        };
        // C# removes a direct VectorElement child here too; the global pass
        // normally already removed it.
        let direct_vector = document.children_named(item, "VectorElement").next();
        if let Some(vector) = direct_vector {
            document.remove(vector)?;
            report.vector_elements_removed += 1;
        }
        if document.children_named(item, "Ingredient").next().is_none() {
            let ingredient = document.new_element("Ingredient")?;
            document.set_text_content(ingredient, ingredients[position - 1])?;
            document.append_child(item, ingredient)?;
            report.ingredients_added += 1;
        }
    }
    Ok(report)
}

/// C# `//Cost/Costs/Item[k]` first match in document order.
fn find_cost_item(document: &Document, position: usize) -> Option<NodeId> {
    if position == 0 {
        return None;
    }
    for cost in element_ids(document) {
        if document.name(cost) != Some("Cost") {
            continue;
        }
        for costs in document.children_named(cost, "Costs") {
            if let Some(item) = document.children_named(costs, "Item").nth(position - 1) {
                return Some(item);
            }
        }
    }
    None
}
