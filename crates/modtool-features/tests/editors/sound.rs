use super::*;

// ---------------------------------------------------------------------------
// Sound emitter copy (COPYSECTIONXML)
// ---------------------------------------------------------------------------

#[test]
fn sound_emitter_is_copied_before_maintenance_and_removed_when_absent() {
    let mut target = parse(SYNTH_FARM);
    let asset = asset_node(&target);
    let source = parse(
        "<ModOps><ModOp><Asset><Template>Other</Template><Values>\
         <Standard><GUID>555</GUID></Standard>\
         <SoundEmitter><ActiveSounds><Item><Sound>999</Sound></Item></ActiveSounds><Note>src</Note></SoundEmitter>\
         <Maintenance><Maintenances/></Maintenance>\
         </Values></Asset></ModOp></ModOps>",
    );
    assert_eq!(copy_sound_emitter(&mut target, asset, &source).unwrap(), 1);
    assert_eq!(
        path_text(&target, asset, &["Values", "SoundEmitter", "Note"]).as_deref(),
        Some("src")
    );
    assert_eq!(
        path_text(
            &target,
            asset,
            &["Values", "SoundEmitter", "ActiveSounds", "Item", "Sound"]
        )
        .as_deref(),
        Some("999")
    );
    // Inserted before <Maintenance>, like COPYSECTIONXML(..., "<Maintenance>").
    let values = target.find_path(asset, &["Values"]).unwrap();
    let names: Vec<String> = target
        .child_elements(values)
        .filter_map(|child| target.name(child).map(str::to_owned))
        .collect();
    let sound_pos = names.iter().position(|n| n == "SoundEmitter").unwrap();
    let maint_pos = names.iter().position(|n| n == "Maintenance").unwrap();
    assert!(
        sound_pos < maint_pos,
        "SoundEmitter before Maintenance: {names:?}"
    );
    // Unknown siblings untouched.
    assert_eq!(
        path_text(&target, asset, &["Values", "CustomThing"]).as_deref(),
        Some("keep me")
    );

    // Source without SoundEmitter removes the target section (original
    // deletes it before copying nothing).
    let empty_source = parse(
        "<ModOps><ModOp><Asset><Template>Other</Template><Values>\
         <Standard><GUID>556</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    assert_eq!(
        copy_sound_emitter(&mut target, asset, &empty_source).unwrap(),
        1
    );
    assert!(
        target
            .find_path(asset, &["Values", "SoundEmitter"])
            .is_none()
    );
    assert_eq!(
        copy_sound_emitter(&mut target, asset, &empty_source).unwrap(),
        0
    );
    assert_eq!(
        path_text(&target, asset, &["Values", "CustomThing"]).as_deref(),
        Some("keep me")
    );
}
