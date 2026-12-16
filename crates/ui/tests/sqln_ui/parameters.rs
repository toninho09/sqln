//! The parameters panel: the reason of a value that a run cannot send.

use sqln_core::text;
use sqln_sql::sql::Dialect;
use sqln_ui::parameters::Panel;

#[test]
fn a_name_without_a_field_opens_the_panel_with_the_reason() {
    // Regression: a name that the detection had not reached returned its reason without
    // keeping it in the panel, unlike a field that fails.
    let mut panel = Panel::default();
    panel.collapsed = true;
    panel.update_names(vec!["a".into()]);
    let reason = panel
        .values(&["SELECT :b".into()], Dialect::Sqlite)
        .unwrap_err();
    assert_eq!(reason, text::parameter_missing("b"));
    assert_eq!(panel.error.as_deref(), Some(reason.as_str()));
    assert!(!panel.collapsed);
}

#[test]
fn the_first_failing_name_gives_the_reason() {
    let mut panel = Panel::default();
    panel.update_names(vec!["a".into()]);
    let reason = panel
        .values(&["SELECT :a, :b".into()], Dialect::Sqlite)
        .unwrap_err();
    assert_eq!(
        reason,
        text::parameter_field_reason("a", text::PARAMETER_FIELD_UNSET)
    );
    assert!(panel.fields[0].invalid);
}
