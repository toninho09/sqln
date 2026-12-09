//! The saved definition, the command line, and the form of DuckDB.

use super::*;

#[test]
fn a_definition_round_trips_through_the_configuration() {
    let path = temp_duckdb("definition");
    let folder = path.parent().unwrap().to_path_buf();
    let mut definition = Definition::new(
        "local",
        Source::Duckdb(DuckdbTarget {
            source: DuckdbSource::File(path.clone()),
            allow_create: true,
            read_only: false,
            storage: None,
        }),
    );
    definition.read_only = true;
    let entry = sqln::store::config::to_entry("id", &definition);
    assert_eq!(entry.kind, SourceKind::Duckdb);
    assert!(entry.read_only);
    assert_eq!(entry.file.as_deref(), Some(path.to_string_lossy().as_ref()));
    let back = sqln::store::config::to_definition(&entry, folder);
    let Source::Duckdb(target) = back.source else {
        panic!("expected a DuckDB source");
    };
    assert_eq!(target.source, DuckdbSource::File(path));
    assert!(target.read_only);
}

#[test]
fn a_relative_base_folder_resolves_the_file() {
    let definition = Definition {
        base: Some(PathBuf::from("/tmp/base")),
        ..Definition::new(
            "relative",
            Source::Duckdb(DuckdbTarget {
                source: DuckdbSource::File(PathBuf::from("data/app.duckdb")),
                allow_create: false,
                read_only: false,
                storage: None,
            }),
        )
    };
    let Source::Duckdb(target) = definition.resolved_source() else {
        panic!("expected a DuckDB source");
    };
    assert_eq!(
        target.source,
        DuckdbSource::File(PathBuf::from("/tmp/base/data/app.duckdb"))
    );
}

#[test]
fn the_cli_opens_a_duckdb_target_from_its_scheme() {
    use sqln::connector::target::{OpenTarget, open_target};

    assert_eq!(
        open_target("duckdb:data/app.duckdb"),
        Ok(OpenTarget::Duckdb("data/app.duckdb".to_owned()))
    );
    assert_eq!(
        open_target("duckdb:"),
        Ok(OpenTarget::Duckdb(String::new()))
    );
    assert_eq!(
        open_target("duckdb::memory:"),
        Ok(OpenTarget::Duckdb(":memory:".to_owned()))
    );
    // A text without the scheme stays a SQLite file.
    assert_eq!(
        open_target("data/app.db"),
        Ok(OpenTarget::File(PathBuf::from("data/app.db")))
    );
}

#[test]
fn the_form_creates_a_duckdb_definition_with_read_only_and_memory() {
    use sqln::form::ConnectionForm;

    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Duckdb;
    form.focus_on(sqln::form::Field::Name);
    form.on_paste("local");
    form.focus_on(sqln::form::Field::File);
    form.on_paste("data/app.duckdb");
    let definition = form.definition().expect("a definition");
    let Source::Duckdb(target) = definition.source else {
        panic!("expected a DuckDB source");
    };
    assert!(!target.read_only);
    assert!(!target.is_memory());

    // `:memory:` needs no file and lives in one session.
    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Duckdb;
    form.focus_on(sqln::form::Field::Name);
    form.on_paste("scratch");
    form.focus_on(sqln::form::Field::File);
    form.on_paste(":memory:");
    let definition = form.definition().expect("a definition");
    assert_eq!(definition.settings(&Settings::default()).max_connections, 1);
    let Source::Duckdb(target) = definition.source else {
        panic!("expected a DuckDB source");
    };
    assert!(target.is_memory());
}
