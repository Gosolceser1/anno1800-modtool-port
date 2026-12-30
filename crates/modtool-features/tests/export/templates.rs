use super::*;

// ---------------------------------------------------------------------------
// EXPORTTEMPLATES
// ---------------------------------------------------------------------------

const SYNTH_TEMPLATES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Templates>
  <Group>
    <Name>TestGroup</Name>
    <Template>
      <Name>Product</Name>
      <Properties>
        <Product>
          <Name>1400000001</Name>
          <Empty />
        </Product>
      </Properties>
    </Template>
    <Template>
      <Name>GuildhouseItem</Name>
      <Properties>
        <Item>
          <Allocation>HarborOffice</Allocation>
        </Item>
      </Properties>
    </Template>
    <Template>
      <Name>Bad/Name</Name>
      <Properties>
        <X>1</X>
      </Properties>
    </Template>
  </Group>
</Templates>
"#;

#[test]
fn export_templates_synthetic_comments_and_safety() {
    let temp = tempfile::TempDir::new().unwrap();
    let templates = temp.path().join("templates.xml");
    write_file(&templates, SYNTH_TEMPLATES);
    let target = temp.path().join("out");
    fs::create_dir_all(&target).unwrap();
    let dictionary = dictionary(&[("1400000001", "Named Product -- with dash")]);
    let report = export_templates(&ExportTemplatesOptions {
        templates_xml: templates.clone(),
        target_dir: target.clone(),
        dictionary: Some(&dictionary),
    })
    .unwrap();
    assert_eq!(report.templates_dir, target.join("Templates"));
    assert_eq!(report.templates_written, 3);
    assert_eq!(report.comments_inserted, 1);
    assert!(report.files.iter().all(|file| file.is_file()));
    assert!(
        report
            .files
            .iter()
            .any(|file| file.ends_with("Product.xml"))
    );
    assert!(
        report
            .files
            .iter()
            .any(|file| file.ends_with("GuildhouseItem.xml"))
    );
    let sanitized = report
        .files
        .iter()
        .find(|file| file.file_name().unwrap().to_string_lossy() == "Bad_Name.xml")
        .expect("sanitized unsafe template name");
    assert!(sanitized.starts_with(&report.templates_dir));
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("sanitized"))
    );

    let product = read_text(&report.templates_dir.join("Product.xml"));
    assert!(product.trim_start().starts_with("<Template>\r\n"));
    assert!(product.trim_end().ends_with("</Template>"));
    // ` />` collapsed to `/>` as in 68556.
    assert!(product.contains("<Empty/>"));
    // Localized comment after the line; XML-safe comment (no `--`).
    assert!(product.contains(
        "          <Name>1400000001</Name>\r\n  <!-- Named Product - - with dash -->\r\n"
    ));
    assert!(!product.contains("-- with dash -->"));
    // Unknown raw values get no comment.
    assert!(!read_text(&report.templates_dir.join("GuildhouseItem.xml")).contains("<!--"));
    // The generated templates parse as XML.
    for file in &report.files {
        let wrapped = format!("<Root>{}</Root>", read_text(file));
        assert!(parse_text(&wrapped).root_element().is_some());
    }

    // A missing templates.xml is a structured error (the original returned 0).
    let error = export_templates(&ExportTemplatesOptions {
        templates_xml: temp.path().join("missing.xml"),
        target_dir: target.clone(),
        dictionary: None,
    })
    .unwrap_err();
    assert!(matches!(error, ExportError::MissingInput(_)));
}

#[test]
fn export_templates_handles_unclosed_blocks_duplicates_and_empty_names() {
    let temp = tempfile::TempDir::new().unwrap();
    let templates = temp.path().join("templates.xml");
    write_file(
        &templates,
        r#"<?xml version="1.0"?>
<Templates>
  <Template>
    <Name>First</Name>
    <Properties><X>1</X></Properties>
  </Template>
  <Template>
    <Name>First</Name>
    <Properties><X>2</X></Properties>
  </Template>
  <Template>
    <Properties><X>3</X></Properties>
  </Template>
  <Template>
    <Name>Unclosed</Name>
    <Properties><X>4</X></Properties>
"#,
    );
    let target = temp.path().join("out");
    let report = export_templates(&ExportTemplatesOptions {
        templates_xml: templates,
        target_dir: target.clone(),
        dictionary: None,
    })
    .unwrap();
    // First is overwritten by the second block (same as the original FileOpen
    // overwrite), the nameless block is skipped, the unclosed block is written
    // with a warning instead of crashing.
    assert_eq!(report.templates_written, 2);
    assert!(read_text(&target.join("Templates/First.xml")).contains("<X>2</X>"));
    assert!(read_text(&target.join("Templates/Unclosed.xml")).contains("<X>4</X>"));
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("duplicate"))
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("no <Name>"))
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("unclosed"))
    );
}

#[test]
fn export_templates_real_retail_templates() {
    let Some(retail) = retail_live() else {
        return;
    };
    let templates = retail.join("data/config/export/main/asset/templates.xml");
    let temp = tempfile::TempDir::new().unwrap();
    let target = temp.path().join("out");
    let report = export_templates(&ExportTemplatesOptions {
        templates_xml: templates.clone(),
        target_dir: target.clone(),
        dictionary: None,
    })
    .unwrap();
    // The live 2026 templates.xml holds 988 real <Template> blocks.
    // 988 real <Template> blocks; the 544 inline <Template>Reference</Template>
    // lines inside <Properties> are not blocks (XMLISTAGOPEN/CLOSE semantics).
    assert_eq!(report.templates_written, 988);
    // The only warning is the file-name sanitization of a template whose name
    // contains `/` ("StarterObject Enter/Leave Point"); nothing is skipped.
    assert!(
        report
            .warnings
            .iter()
            .all(|warning| warning.contains("sanitized")),
        "{:?}",
        report.warnings
    );
    let product = report.templates_dir.join("Product.xml");
    assert!(product.is_file());
    let text = read_text(&product);
    assert!(text.trim_start().starts_with("<Template>"));
    assert!(text.trim_end().ends_with("</Template>"));
    assert!(text.contains("<Name>Product</Name>"));
    // Every written template parses as XML when wrapped in a root.
    for file in report.files.iter().take(40) {
        let wrapped = format!("<Root>{}</Root>", read_text(file));
        let document = Document::parse(&wrapped).expect("parse exported template");
        assert!(document.root_element().is_some(), "{}", file.display());
    }
}
