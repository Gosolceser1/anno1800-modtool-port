//! The mod file around one saved object.

use modtool_features::editors_objects::ModOpRequest;
use modtool_features::ship::VEHICLE_ANCHOR_GUID;

/// `$G_BASEGUIDLOWEST` (38958)
const MOD_GUID_BASE: u64 = 1_400_000_000;

/// Whether an object belongs to a mod (`UPDATEGUIDLABEL` 50552).
pub fn is_mod_guid(guid: &str) -> bool {
    guid.trim()
        .parse::<u64>()
        .is_ok_and(|value| value >= MOD_GUID_BASE)
}

/// `SAVEVEHICLE` (59411): an object of the game is replaced, an own one is
/// added behind the ships.
pub(crate) fn modops_wrapper(
    author: &str,
    guid: &str,
    asset_xml: &str,
    companion: &[ModOpRequest],
) -> String {
    modops_wrapper_after(VEHICLE_ANCHOR_GUID, author, guid, asset_xml, companion)
}

/// [`modops_wrapper`] that puts own objects behind `anchor`.
pub(crate) fn modops_wrapper_after(
    anchor: &str,
    author: &str,
    guid: &str,
    asset_xml: &str,
    companion: &[ModOpRequest],
) -> String {
    // "--" is not allowed in an XML comment.
    let author = author.replace("--", "-");
    let operation = if is_mod_guid(guid) {
        format!("<ModOp GUID='{anchor}' Type=\"addNextSibling\">")
    } else {
        format!("<ModOp GUID='{guid}' Type=\"Replace\" Path=\"/\">")
    };
    let mut output = format!(
        "<?xml version=\"1.0\"?>\n<!-- Author: {author} -->\n<ModOps>\n{operation}\n{asset_xml}\n</ModOp>\n"
    );
    for request in companion {
        output.push_str(&request.to_xml());
        output.push('\n');
    }
    output.push_str("</ModOps>\n");
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ship_of_the_game_is_replaced_and_an_own_one_added() {
        assert!(!is_mod_guid("100438") && is_mod_guid("1400000000"));
        let game = modops_wrapper("Pogobuckel", "100438", "<Asset/>", &[]);
        assert!(game.contains("<ModOp GUID='100438' Type=\"Replace\" Path=\"/\">"));
        assert!(game.ends_with("</ModOps>\n"));
        let own = modops_wrapper("Pogobuckel", "1400000000", "<Asset/>", &[]);
        assert!(own.contains("<ModOp GUID='114341' Type=\"addNextSibling\">"));
        assert!(!own.contains("Path="));
    }
}
