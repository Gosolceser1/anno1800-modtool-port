use super::*;

#[test]
fn triggers_render_previews_all_modes_and_writes_out() {
    let render = |args: &[&str]| -> Value {
        let mut full = vec!["features", "triggers-render"];
        full.extend_from_slice(args);
        json_stdout(&run_ok(&full))
    };

    // Default always-true: one trigger allocated from base 1400000000.
    let report = render(&["--asset", "1400000005", "--json"]);
    assert_eq!(report["asset_guid"], 1400000005u64);
    assert_eq!(report["mode"], "always-true");
    assert_eq!(report["trigger_guids"], serde_json::json!([1400000000u64]));
    assert_eq!(report["reset_guid"], Value::Null);
    assert_eq!(report["triggers"][0]["role"], "unlock");
    assert_eq!(report["triggers"][0]["kind"], "always_true");
    assert_eq!(report["triggers"][0]["fallback"], false);
    let xml = report["xml"].as_str().unwrap();
    assert!(xml.contains("<ModOp Type=\"addnextSibling\" GUID='130248'>"));
    assert!(xml.contains("<Template>ConditionAlwaysTrue</Template>"));
    assert!(xml.contains("<Asset>1400000005</Asset>"), "{xml}");

    // Objects mode: unhide + unlock triggers, deterministic GUIDs and amounts.
    let report = render(&[
        "--asset",
        "1400000005",
        "--mode",
        "objects",
        "--unhide-guid",
        "1010017",
        "--unlock-guid",
        "1010196",
        "--unhide-amount",
        "2",
        "--unlock-amount",
        "3",
        "--base-guid",
        "1400000500",
        "--json",
    ]);
    assert_eq!(report["mode"], "objects");
    assert_eq!(
        report["trigger_guids"],
        serde_json::json!([1400000500u64, 1400000501u64])
    );
    assert_eq!(report["triggers"][0]["role"], "unhide");
    assert_eq!(report["triggers"][1]["role"], "unlock");
    assert_eq!(report["triggers"][0]["kind"], "event");
    assert_eq!(report["triggers"][1]["kind"], "event");
    assert_eq!(report["triggers"][0]["fallback"], false);
    assert_eq!(report["triggers"][0]["target"]["guid"], 1010017u64);
    assert_eq!(report["triggers"][0]["target"]["amount"], 2);
    assert_eq!(report["triggers"][1]["target"]["resolved_amount"], 3);
    let xml = report["xml"].as_str().unwrap();
    assert!(xml.contains("<ConditionEvent>"), "{xml}");
    assert!(
        xml.contains("<ContextAsset>1010017</ContextAsset>"),
        "{xml}"
    );
    assert!(xml.contains("<EventCount>2</EventCount>"), "{xml}");

    // Missing unlock target falls back to the always-true trigger.
    let report = render(&[
        "--asset",
        "1400000005",
        "--mode",
        "objects",
        "--unhide-guid",
        "1010017",
        "--json",
    ]);
    assert_eq!(report["triggers"][0]["kind"], "event");
    assert_eq!(report["triggers"][1]["kind"], "always_true");
    assert_eq!(report["triggers"][1]["fallback"], true);

    // Unlock mode: ConditionUnlocked for both halves.
    let report = render(&[
        "--asset",
        "1400000005",
        "--mode",
        "unlock",
        "--unhide-guid",
        "1010017",
        "--unlock-guid",
        "1010196",
        "--json",
    ]);
    assert_eq!(report["triggers"][0]["kind"], "unlocked");
    assert_eq!(report["triggers"][1]["kind"], "unlocked");
    let xml = report["xml"].as_str().unwrap();
    assert!(xml.contains("<ConditionUnlocked>"), "{xml}");
    assert!(
        xml.contains("<UnlockNeeded>1010196</UnlockNeeded>"),
        "{xml}"
    );

    // Population mode: ConditionPlayerCounter with amounts.
    let report = render(&[
        "--asset",
        "1400000005",
        "--mode",
        "population",
        "--unhide-guid",
        "1010017",
        "--unlock-guid",
        "1010196",
        "--unhide-amount",
        "500",
        "--unlock-amount",
        "1000",
        "--json",
    ]);
    assert_eq!(report["triggers"][0]["kind"], "population");
    assert_eq!(report["triggers"][1]["kind"], "population");
    let xml = report["xml"].as_str().unwrap();
    assert!(xml.contains("<ConditionPlayerCounter>"), "{xml}");
    assert!(xml.contains("<CounterAmount>500</CounterAmount>"), "{xml}");
    assert!(xml.contains("<CounterAmount>1000</CounterAmount>"), "{xml}");

    // Anchor, passive/chain items and TEXTFORID name comments.
    let report = render(&[
        "--asset",
        "1400000005",
        "--anchor",
        "112790",
        "--passive-guid",
        "1010017",
        "--chain-guid",
        "1010196",
        "--name",
        "1400000005=Test Asset",
        "--json",
    ]);
    let xml = report["xml"].as_str().unwrap();
    assert_eq!(report["anchor_guid"], 112790u64);
    assert!(xml.contains("GUID='112790'"), "{xml}");
    assert!(xml.contains("<!-- Test Asset -->"), "{xml}");
    assert!(xml.contains("<!-- Production Chain -->"), "{xml}");
    assert!(xml.contains("<Asset>1010017</Asset>"), "{xml}");
    assert!(xml.contains("<Asset>1010196</Asset>"), "{xml}");

    // Reset trigger appends an ActionRegisterTrigger ModOp and allocates a GUID.
    let report = render(&["--asset", "1400000005", "--reset-trigger", "--json"]);
    assert_eq!(report["trigger_guids"], serde_json::json!([1400000000u64]));
    assert_eq!(report["reset_guid"], 1400000001u64);
    let xml = report["xml"].as_str().unwrap();
    assert!(xml.contains("ActionRegisterTrigger"), "{xml}");
    assert!(
        xml.contains("<TriggerAsset>1400000000</TriggerAsset>"),
        "{xml}"
    );

    // --out writes the generated XML; existing files need --overwrite.
    let temp = tempdir().unwrap();
    let out = temp.path().join("trigger.xml");
    let report = render(&[
        "--asset",
        "1400000005",
        "--mode",
        "unlock",
        "--unhide-guid",
        "1010017",
        "--unlock-guid",
        "1010196",
        "--out",
        s(&out),
        "--json",
    ]);
    assert_eq!(report["written"].as_str().unwrap(), s(&out));
    let written = fs::read_to_string(&out).unwrap();
    assert!(written.starts_with("<ModOps>\n"), "{written}");
    assert!(written.contains("<ConditionUnlocked>"), "{written}");
    let stderr = run_err(&[
        "features",
        "triggers-render",
        "--asset",
        "1400000005",
        "--out",
        s(&out),
    ]);
    assert!(stderr.contains("refusing to overwrite"), "{stderr}");
    run_ok(&[
        "features",
        "triggers-render",
        "--asset",
        "1400000005",
        "--out",
        s(&out),
        "--overwrite",
    ]);

    // Text output prints the summary and the XML.
    let output = run_ok(&["features", "triggers-render", "--asset", "1400000005"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("triggers-render: asset 1400000005 — always-true mode, 1 trigger(s)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("<Template>ConditionAlwaysTrue</Template>"),
        "{stdout}"
    );

    // Errors.
    let stderr = run_err(&["features", "triggers-render", "--asset", "not-a-guid"]);
    assert!(stderr.contains("invalid --asset"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "triggers-render",
        "--asset",
        "1400000005",
        "--mode",
        "bogus",
    ]);
    assert!(stderr.contains("unknown --mode"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "triggers-render",
        "--asset",
        "1400000005",
        "--unhide-amount",
        "5",
    ]);
    assert!(stderr.contains("requires --unhide-guid"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "triggers-render",
        "--asset",
        "1400000005",
        "--name",
        "bad",
    ]);
    assert!(stderr.contains("expected GUID=NAME"), "{stderr}");
}
