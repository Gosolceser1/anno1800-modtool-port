use super::*;

#[test]
fn costs_inspects_slots_previews_modops_and_resolves_templates() {
    let temp = tempdir().unwrap();
    let asset_file = temp.path().join("factory.xml");
    write_file(
        &asset_file,
        r#"<ModOps>
  <ModOp Type="replace" GUID="1500000001">
    <Asset>
      <Template>Factory</Template>
      <Values>
        <Standard><GUID>1500000001</GUID></Standard>
        <Building><AssociatedRegions>Africa</AssociatedRegions></Building>
        <Cost>
          <Costs>
            <Item><Ingredient>1010017</Ingredient><Amount>10</Amount></Item>
            <Item><Ingredient>1010196</Ingredient><Amount>20</Amount></Item>
            <Item><Ingredient>114356</Ingredient></Item>
            <Item><Ingredient>1010207</Ingredient><Amount>0</Amount></Item>
          </Costs>
        </Cost>
        <Maintenance>
          <Maintenances>
            <Item><Product>1010017</Product><Amount>5</Amount></Item>
            <Item><Product>1010196</Product><Amount>3</Amount></Item>
          </Maintenances>
        </Maintenance>
      </Values>
    </Asset>
  </ModOp>
</ModOps>"#,
    );

    let report = json_stdout(&run_ok(&[
        "features",
        "costs",
        s(&asset_file),
        "--preview",
        "--json",
    ]));
    assert_eq!(report["file"].as_str().unwrap(), s(&asset_file));
    assert_eq!(report["editor_file"].as_str().unwrap(), s(&asset_file));
    assert_eq!(report["regions"], "Africa");
    assert_eq!(report["africa"], true);

    // StandaloneCosts (loaded through CostEditor::load): raw slots 1..=6.
    let standalone = &report["standalone"];
    assert_eq!(standalone["active_slots"], 4);
    let standalone_slots = standalone["slots"].as_array().unwrap();
    assert_eq!(standalone_slots.len(), 6);
    assert_eq!(
        standalone_slots[0],
        serde_json::json!({"slot": 1, "ingredient": "1010017", "amount": "10", "empty": false})
    );
    assert_eq!(
        standalone_slots[2],
        serde_json::json!({"slot": 3, "ingredient": "114356", "amount": "", "empty": false})
    );
    // StandaloneCosts keeps the raw zero amount; FarmFactoryCosts clears it.
    assert_eq!(
        standalone_slots[3],
        serde_json::json!({"slot": 4, "ingredient": "1010207", "amount": "0", "empty": false})
    );
    assert_eq!(standalone_slots[4]["empty"], true);

    // FarmFactoryCosts panel: the third item has no amount and shows nothing (51222).
    let farm = &report["farm_factory"];
    assert_eq!(farm["active_ingredients"], 3);
    assert_eq!(farm["active_maintenance"], 2);
    let ingredients = farm["ingredients"].as_array().unwrap();
    assert_eq!(ingredients.len(), 6);
    assert_eq!(ingredients[2]["empty"], true);
    assert_eq!(
        ingredients[3],
        serde_json::json!({"slot": 4, "ingredient": "1010207", "amount": "", "empty": false})
    );
    assert_eq!(ingredients[4]["empty"], true);
    let maintenance = farm["maintenance"].as_array().unwrap();
    assert_eq!(maintenance.len(), 2);
    assert_eq!(
        maintenance[0],
        serde_json::json!({
            "slot": 1,
            "product": "1010017",
            "amount": "5",
            "empty": false,
            "inactive_amount": "2.5",
        })
    );
    assert_eq!(
        maintenance[1],
        serde_json::json!({
            "slot": 2,
            "product": "1010196",
            "amount": "3",
            "empty": false,
            "inactive_amount": null,
        })
    );
    assert_eq!(report["resolved_template"], Value::Null);

    // In-memory ModOps preview (write_modop_costs; nothing written).
    let preview = &report["preview"];
    assert_eq!(preview["items_written"], 3);
    assert_eq!(preview["maintenance_written"], 2);
    assert_eq!(preview["influence_cost_type_written"], false);
    assert_eq!(preview["influence_cost_points_written"], false);
    assert_eq!(preview["warnings"], serde_json::json!([]));
    let xml = preview["xml"].as_str().unwrap();
    assert!(xml.contains("<ModOps>"), "{xml}");
    assert!(xml.contains("<Cost>"), "{xml}");
    assert!(xml.contains("<Ingredient>1010017</Ingredient>"), "{xml}");
    assert!(xml.contains("<Ingredient>1010207</Ingredient>"), "{xml}");
    assert!(xml.contains("<Maintenance>"), "{xml}");
    assert!(xml.contains("<Product>1010017</Product>"), "{xml}");
    assert!(
        xml.contains("<InactiveAmount>2.5</InactiveAmount>"),
        "{xml}"
    );
    assert!(xml.contains("<Product>1010196</Product>"), "{xml}");
    assert!(xml.contains("<Amount>10</Amount>"), "{xml}");
    assert!(!xml.contains("<Amount>0</Amount>"), "{xml}");

    // Text output with preview.
    let output = run_ok(&["features", "costs", s(&asset_file), "--preview"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(
            "standalone 4/6 slot(s), farm/factory 3 ingredient(s), 2 maintenance slot(s)"
        ),
        "{stdout}"
    );
    assert!(stdout.contains("regions: Africa [africa]"), "{stdout}");
    assert!(stdout.contains("standalone 4: 1010207 x 0"), "{stdout}");
    assert!(stdout.contains("ingredient 4: 1010207 x -"), "{stdout}");
    assert!(
        stdout.contains("maintenance 1: 1010017 x 5 (inactive 2.5)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("preview: 3 item(s), 2 maintenance written"),
        "{stdout}"
    );
    assert!(
        stdout.contains("<InactiveAmount>2.5</InactiveAmount>"),
        "{stdout}"
    );

    // Without --preview no preview block is emitted.
    let report = json_stdout(&run_ok(&["features", "costs", s(&asset_file), "--json"]));
    assert_eq!(report["preview"], Value::Null);

    // Standalone-only cost template (/Costs without /Asset/Values).
    let standalone_file = temp.path().join("docklands-costs.xml");
    write_file(
        &standalone_file,
        "<Root><Costs><Item><Ingredient>1010196</Ingredient><Amount>2</Amount></Item></Costs></Root>",
    );
    let report = json_stdout(&run_ok(&[
        "features",
        "costs",
        s(&standalone_file),
        "--json",
    ]));
    assert_eq!(report["standalone"]["active_slots"], 1);
    assert_eq!(report["standalone"]["slots"][0]["ingredient"], "1010196");
    assert_eq!(report["standalone"]["slots"][0]["amount"], "2");
    assert_eq!(report["farm_factory"]["active_ingredients"], 0);
    assert_eq!(report["farm_factory"]["active_maintenance"], 0);
    assert_eq!(report["regions"], "");
    assert_eq!(report["africa"], false);
    assert_eq!(report["preview"], Value::Null);
    let output = run_ok(&["features", "costs", s(&standalone_file)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("regions: (none)"), "{stdout}");
    assert!(stdout.contains("standalone 1: 1010196 x 2"), "{stdout}");

    // resolve_default_template: GUID prefix lookup and direct file path.
    let templates = temp.path().join("_tAll");
    let template = templates.join("601470 [Speicherstadt].xml");
    write_file(
        &template,
        r#"<ModOps><ModOp Type="replace" GUID="601470"><Asset><Template>Factory</Template><Values><Standard><GUID>601470</GUID></Standard><Cost><Costs><Item><Ingredient>1010196</Ingredient><Amount>7</Amount></Item></Costs></Cost></Values></Asset></ModOp></ModOps>"#,
    );
    write_file(
        &templates.join("601471 [Other].xml"),
        r#"<ModOps><ModOp Type="replace" GUID="601471"><Asset><Template>Factory</Template><Values><Cost><Costs><Item><Ingredient>114356</Ingredient><Amount>9</Amount></Item></Costs></Cost></Values></Asset></ModOp></ModOps>"#,
    );
    let report = json_stdout(&run_ok(&[
        "features",
        "costs",
        "--resolve",
        "601470",
        "--templates-dir",
        s(&templates),
        "--json",
    ]));
    assert_eq!(report["file"].as_str().unwrap(), s(&template));
    assert_eq!(report["editor_file"].as_str().unwrap(), s(&template));
    assert_eq!(
        report["resolved_template"],
        serde_json::json!({
            "input": "601470",
            "templates_dir": s(&templates),
            "path": s(&template),
        })
    );
    assert_eq!(report["farm_factory"]["active_ingredients"], 1);
    assert_eq!(
        report["farm_factory"]["ingredients"][0]["ingredient"],
        "1010196"
    );
    assert_eq!(report["farm_factory"]["ingredients"][0]["amount"], "7");

    let report = json_stdout(&run_ok(&[
        "features",
        "costs",
        s(&asset_file),
        "--resolve",
        s(&template),
        "--templates-dir",
        s(&templates),
        "--json",
    ]));
    assert_eq!(report["file"].as_str().unwrap(), s(&asset_file));
    assert_eq!(
        report["resolved_template"]["path"].as_str().unwrap(),
        s(&template)
    );
    let output = run_ok(&[
        "features",
        "costs",
        "--resolve",
        "601470",
        "--templates-dir",
        s(&templates),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("resolved template:"), "{stdout}");
    assert!(stdout.contains("601470 [Speicherstadt].xml"), "{stdout}");

    // Errors and validation.
    let stderr = run_err(&["features", "costs"]);
    assert!(stderr.contains("a cost FILE or --resolve"), "{stderr}");
    let stderr = run_err(&["features", "costs", s(&temp.path().join("missing.xml"))]);
    assert!(stderr.contains("cost file not found"), "{stderr}");
    let stderr = run_err(&["features", "costs", "--resolve", "601470"]);
    assert!(
        stderr.contains("--resolve requires --templates-dir"),
        "{stderr}"
    );
    let stderr = run_err(&[
        "features",
        "costs",
        "--resolve",
        "999999",
        "--templates-dir",
        s(&templates),
    ]);
    assert!(stderr.contains("cannot resolve cost template"), "{stderr}");
    let stderr = run_err(&[
        "features",
        "costs",
        s(&asset_file),
        "--templates-dir",
        s(&temp.path().join("missing-templates")),
    ]);
    assert!(stderr.contains("templates folder not found"), "{stderr}");
    let bad = temp.path().join("bad-cost.xml");
    write_file(&bad, "<!DOCTYPE ModOps><ModOps/>");
    let stderr = run_err(&["features", "costs", s(&bad)]);
    assert!(stderr.contains("cannot parse XML"), "{stderr}");
}
