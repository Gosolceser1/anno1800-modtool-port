use super::*;

#[test]
fn valid_guid_requires_digits_in_range() {
    assert!(valid_guid("1400000000"));
    assert!(valid_guid("2000100000"));
    assert!(valid_guid("2100000000"));
    assert!(!valid_guid("1399999999"));
    assert!(!valid_guid("2100000001"));
    assert!(!valid_guid(""));
    // Fixed defects: Number() accepted these in the original.
    assert!(!valid_guid("1400000000abc"));
    assert!(!valid_guid("1.5e9"));
    assert!(!valid_guid("1400000000.5"));
    assert!(!valid_guid(" 1400000000"));
    assert!(!valid_guid("-1400000000"));
    assert!(!valid_guid("99999999999999999999999999"));
}

#[test]
fn user_values_pipe_format_matches_autoit() {
    assert_eq!(format_user_values("name", "desc"), "name|desc");
    assert_eq!(format_user_values("name", ""), "name|");
}

#[test]
fn yesno_result_numbers_match_source_constants() {
    assert_eq!(YesNoResult::Cancel.as_i32(), 0);
    assert_eq!(YesNoResult::Yes.as_i32(), 1);
    assert_eq!(YesNoResult::No.as_i32(), 2);
    assert!(YesNoResult::Yes.is_yes());
    assert!(YesNoResult::No.is_no());
    assert!(!YesNoResult::Cancel.is_yes());
}

#[test]
fn get2val_specs_follow_source_geometry() {
    let specs = get2val_specs("10", "20");
    assert_eq!(specs.len(), 16);
    let by_var = |var: &str| specs.iter().find(|spec| spec.var == var).unwrap();
    assert_eq!(by_var("$IMODELWIDTH").rect, Rect::new(16, 118, 60, 21));
    assert_eq!(by_var("$IMODELWIDTH").text_en, "10");
    assert_eq!(by_var("$IMODELHEIGHT").rect, Rect::new(126, 118, 60, 21));
    assert_eq!(by_var("$IMODELHEIGHT").text_en, "20");
    assert_eq!(by_var("$BTOK").rect, Rect::new(72, 160, 80, 24));
    assert_eq!(by_var("$BTOK").style_value, 1);
    assert_eq!(by_var("$BTOK").text_en, "OK");
    // Fixed captions carry the English key and the German translation.
    let texts: Vec<&str> = specs
        .iter()
        .filter(|spec| spec.kind == Kind::Label || spec.kind == Kind::Button)
        .map(|spec| spec.text_de)
        .collect();
    assert!(texts.contains(&"Modell"));
    assert!(texts.contains(&"Unbekannte Größe"));
    assert!(texts.contains(&"Bitte eingeben:"));
    assert!(texts.contains(&"Breite"));
    assert!(texts.contains(&"Höhe"));
}

#[test]
fn yesno_specs_follow_mode_and_close_rules() {
    let options = YesNoOptions {
        header: "Warning",
        text: "A sufficiently long question text for 12pt?",
        ..Default::default()
    };
    let specs = yesno_specs(&options, "Warning", options.text, 24, 12.0, 164);
    // 8 chrome + header + text + 3 buttons.
    assert_eq!(specs.len(), 13);
    let cancel = specs.iter().find(|spec| spec.var == "$_CANCEL").unwrap();
    assert_eq!(cancel.rect, Rect::new(160, 124, 80, 24));
    assert!(!cancel.visible);
    assert_eq!(cancel.style_value, 0);
    assert_eq!(cancel.text_en, "Cancel");
    assert_eq!(cancel.bg, -3);
    let yes = specs.iter().find(|spec| spec.var == "$_YES").unwrap();
    assert_eq!(yes.rect, Rect::new(80, 124, 80, 24));
    assert_eq!(yes.bg, GREEN);
    // mode 0: three visible buttons at 40/160/280.
    let options = YesNoOptions { mode: 0, ..options };
    let specs = yesno_specs(&options, "Warning", options.text, 24, 12.0, 164);
    let cancel = specs.iter().find(|spec| spec.var == "$_CANCEL").unwrap();
    assert_eq!(cancel.rect, Rect::new(280, 124, 80, 24));
    assert_eq!(cancel.text_en, "Cancel");
    assert_eq!(cancel.text_de, "Abbruch");
    assert!(cancel.visible);
    assert_eq!(cancel.font.pt, 11.0);
    assert_eq!(cancel.font.weight, 700);
    // close > 0: no buttons at all.
    let options = YesNoOptions {
        close: 500,
        ..options
    };
    let specs = yesno_specs(&options, "", "Text", 24, 12.0, 84);
    assert_eq!(specs.len(), 5, "4 chrome pics + text label, no buttons");
    assert!(specs.iter().all(|spec| spec.kind != Kind::Button));
}

#[test]
fn user_values_specs_scale_with_width() {
    let options = GetUserValuesOptions {
        text: "New Trader Name",
        default_name: "Ye olde Shoppe",
        clean: false,
        width: 300,
        style: -1,
        default_desc: "desc",
    };
    let heading = leak_both("New Trader Name");
    let specs = get_user_values_specs(&options, 300, "Ye olde Shoppe", "desc", heading);
    assert_eq!(specs.len(), 10);
    let pic = |instance: &str| specs.iter().find(|spec| spec.instance == instance).unwrap();
    assert_eq!(pic("GUV-03").rect, Rect::new(296, 0, 4, 210));
    assert_eq!(pic("GUV-04").rect, Rect::new(0, 206, 300, 4));
    let by_var = |var: &str| specs.iter().find(|spec| spec.var == var).unwrap();
    assert_eq!(by_var("$DUSERINPUT").rect, Rect::new(8, 32, 284, 24));
    assert_eq!(by_var("$DUSERINPUT2").rect, Rect::new(8, 90, 284, 70));
    assert_eq!(by_var("$_OK").rect, Rect::new(20, 170, 68, 20));
    assert_eq!(by_var("$_NO").rect, Rect::new(212, 170, 68, 20));
    let specs = get_user_values_specs(&options, 400, "n", "d", leak_both("Heading"));
    let by_var = |var: &str| specs.iter().find(|spec| spec.var == var).unwrap();
    assert_eq!(by_var("$_NO").rect, Rect::new(312, 170, 68, 20));
    assert_eq!(by_var("$DTEXT").rect, Rect::new(8, 12, 384, 24));
}
