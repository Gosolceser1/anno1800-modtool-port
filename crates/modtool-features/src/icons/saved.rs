//! A saved object in the dictionaries (`SCANOBJECTIO`).

use std::path::Path;

use modtool_core::asset_xml::Document;
use modtool_core::autoit::autoit_int;
use modtool_core::path::SafeRelativePath;

use super::categories::{IconCategory, icon_category};
use super::dictionaries::IconLibrary;
use super::{elements_including_root, parse_xml_file, trimmed_text};
use crate::modmanager::CompatibilityList;

/// A saved object (53677-53726, 56207-56214): its new picture, region, inputs
/// and outputs replace the old ones. `file` is its file in `EditorFiles`.
pub fn object_saved(
    library: &mut IconLibrary,
    modgraphics: &Path,
    file: &Path,
    compatibility: &CompatibilityList,
) {
    let Some(doc) = parse_xml_file(file) else {
        return;
    };
    let guid = query_first_standard_guid(&doc).unwrap_or_default();
    if autoit_int(&guid) == 0 {
        return;
    }
    let icon = query_icon_filename(&doc)
        .and_then(|raw| SafeRelativePath::parse(&raw).ok())
        .map(|relative| modgraphics.join(relative.as_path()));
    let made = output_of(&doc, &guid, compatibility);
    library.remove_producer(&guid, made.as_deref());
    let template =
        crate::modmanager::first_modop_asset_path(&doc, &["Template"]).unwrap_or_default();
    if icon_category(&template) == Some(IconCategory::Items) {
        let rarity = query_values_path(&doc, &["Item", "Rarity"]);
        let rarity = rarity.filter(|rarity| !rarity.is_empty());
        library.replace_rarity(&guid, rarity.as_deref().unwrap_or("Common"));
    }
    scan_object(library, &guid, icon.as_deref(), &doc, compatibility);
    // ADDTOIMAGELIST (43185)
    if let Some(icon) = icon {
        library.add_icon(&guid, &icon);
    }
}

/// `SCANOBJECTIO` (44783) for one object.
fn scan_object(
    library: &mut IconLibrary,
    id: &str,
    icon: Option<&Path>,
    doc: &Document,
    compatibility: &CompatibilityList,
) {
    if crate::modmanager::first_modop_asset_path(doc, &["Template"]).is_none() {
        return;
    }
    if let Some(chain) = query_production_chain(doc).filter(|chain| autoit_int(chain) > 0) {
        library.add_icon(&chain, icon.unwrap_or(Path::new("")));
    }
    if let Some(free_area_type) = query_free_area_type(doc) {
        library.add_free_area_type(&free_area_type);
    }
    for path in [
        ["Building", "AssociatedRegions"],
        ["Product", "AssociatedRegion"],
    ] {
        if let Some(region) = query_values_path(doc, &path) {
            library.replace_region(id, &region);
        }
    }

    let products = query_factory_inputs(doc);
    let supported = |product: &String| compatibility.is_compatible(product);
    let inputs = match products.as_slice() {
        [only] if supported(only) => Some(format!("{only};000000")),
        [first, second, ..] if supported(first) && supported(second) => {
            Some(format!("{first};{second}"))
        }
        _ => None,
    };
    if let Some(inputs) = inputs {
        library.replace_inputs(id, &inputs);
    }

    if let Some(product) = output_of(doc, id, compatibility) {
        library.append_output(&product, id);
    }
}

/// The product that the dictionary of producers lists the building for
/// (44846-44850).
fn output_of(doc: &Document, id: &str, compatibility: &CompatibilityList) -> Option<String> {
    query_factory_output(doc).filter(|product| {
        !product.is_empty()
            && ![124739, 124737, 124738].contains(&autoit_int(id))
            && compatibility.is_compatible(id)
    })
}

fn query_icon_filename(doc: &Document) -> Option<String> {
    for modop in elements_including_root(doc, "ModOp") {
        let Some(asset) = doc.child(modop, "Asset") else {
            continue;
        };
        let Some(node) = doc.find_path(asset, &["Values", "Standard", "IconFilename"]) else {
            continue;
        };
        return Some(trimmed_text(doc, node));
    }
    None
}

fn query_first_standard_guid(doc: &Document) -> Option<String> {
    for standard in elements_including_root(doc, "Standard") {
        if let Some(guid) = doc.child(standard, "GUID") {
            return Some(trimmed_text(doc, guid));
        }
    }
    None
}

fn query_production_chain(doc: &Document) -> Option<String> {
    for modtool in elements_including_root(doc, "ModTool") {
        if let Some(chain) = doc.child(modtool, "ModToolProductionChain") {
            return Some(trimmed_text(doc, chain));
        }
    }
    None
}

fn query_free_area_type(doc: &Document) -> Option<String> {
    for node in elements_including_root(doc, "FreeAreaType") {
        let parent_is_productivity = doc
            .parent(node)
            .and_then(|parent| doc.name(parent))
            .is_some_and(|name| name == "FreeAreaProductivity");
        if parent_is_productivity {
            return Some(trimmed_text(doc, node));
        }
    }
    None
}

/// `//Values[1]/<inner>/<leaf>`: first `Values` element that has the direct
/// child path `inner/leaf`.
fn query_values_path(doc: &Document, path: &[&str]) -> Option<String> {
    for values in elements_including_root(doc, "Values") {
        if let Some(node) = doc.find_path(values, path) {
            return Some(trimmed_text(doc, node));
        }
    }
    None
}

/// `//FactoryBase/FactoryInputs/Item/Product` — all matching values in
/// document order.
fn query_factory_inputs(doc: &Document) -> Vec<String> {
    let mut values = Vec::new();
    for base in elements_including_root(doc, "FactoryBase") {
        for inputs in doc.children_named(base, "FactoryInputs") {
            for item in doc.children_named(inputs, "Item") {
                for product in doc.children_named(item, "Product") {
                    values.push(trimmed_text(doc, product));
                }
            }
        }
    }
    values
}

/// `//FactoryBase/FactoryOutputs/Item[1]/Product` — first matching value.
fn query_factory_output(doc: &Document) -> Option<String> {
    for base in elements_including_root(doc, "FactoryBase") {
        for outputs in doc.children_named(base, "FactoryOutputs") {
            let Some(item) = doc.child(outputs, "Item") else {
                continue;
            };
            if let Some(product) = doc.child(item, "Product") {
                return Some(trimmed_text(doc, product));
            }
        }
    }
    None
}
