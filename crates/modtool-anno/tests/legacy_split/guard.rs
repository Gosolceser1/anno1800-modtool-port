use super::*;

// ---------------------------------------------------------------------------
// Compile-time guard: keep the test's default template list in sync with the
// bundled resource and the fixlist count.
// ---------------------------------------------------------------------------

#[test]
fn shipped_constant_sizes_are_stable() {
    assert_eq!(FIXLIST.len(), 67);
    assert_eq!(TEMPLATES_USED.len(), 131);
    assert_eq!(BUNDLED_USED_TEMPLATES.lines().count(), 139);
    let _ = TemplateList::Lines(vec!["Guildhouse".to_owned()]);
}
