// The catalog models: the name of each object kind and its parser.

use sqln_core::catalog::ObjectKind;

/// `name` and `parse` are the inverse of each other: the agent reads a kind that the
/// catalog gives, and the parser reads the same word.
#[test]
fn each_object_kind_reads_its_name() {
    for kind in [
        ObjectKind::Function,
        ObjectKind::Procedure,
        ObjectKind::Sequence,
        ObjectKind::Trigger,
        ObjectKind::Enum,
        ObjectKind::Domain,
    ] {
        assert_eq!(
            ObjectKind::parse(kind.name()),
            Some(kind),
            "{}",
            kind.name()
        );
    }
    assert_eq!(ObjectKind::parse("table"), None);
    assert_eq!(ObjectKind::parse("Function"), None);
}
