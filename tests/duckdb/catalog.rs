//! The catalog of DuckDB, also with attached databases.

use super::*;

#[test]
fn the_catalog_lists_the_schemas_and_the_relations() {
    use sqln::catalog::RelationKind;

    let mut h = Harness::open("catalog", Settings::default());
    h.run(&[
        "CREATE TABLE people(id INTEGER PRIMARY KEY, name VARCHAR)",
        "CREATE VIEW named AS SELECT name FROM people",
        "CREATE SCHEMA extra",
        "CREATE TABLE extra.other(a INTEGER)",
    ]);

    h.manager.load_catalog(h.connection, 0, Vec::new());
    let catalog = h.wait_event(|event| match event {
        ExecEvent::CatalogLoaded { catalog, .. } => Some(catalog.unwrap()),
        _ => None,
    });
    let names: Vec<&str> = catalog
        .schemas
        .iter()
        .map(|schema| schema.name.as_str())
        .collect();
    assert!(names.contains(&"main"), "{names:?}");
    assert!(names.contains(&"extra"), "{names:?}");
    assert_eq!(catalog.current_schema.as_deref(), Some("main"));

    let main = catalog.schema("main").unwrap();
    let people = main
        .relations
        .iter()
        .find(|relation| relation.name == "people")
        .expect("the table");
    assert_eq!(people.kind, RelationKind::Table);
    let named = main
        .relations
        .iter()
        .find(|relation| relation.name == "named")
        .expect("the view");
    assert_eq!(named.kind, RelationKind::View);

    let relation = RelationRef {
        schema: "main".to_owned(),
        relation: "people".to_owned(),
    };
    h.manager.load_columns(h.connection, relation.clone());
    h.wait_event(|event| match event {
        ExecEvent::ColumnsLoaded {
            relation: loaded,
            columns,
            ..
        } => {
            assert_eq!(loaded, relation);
            assert_eq!(columns.unwrap(), ["id", "name"]);
            Some(())
        }
        _ => None,
    });
}

#[test]
fn the_catalog_reports_the_schema_of_the_session() {
    let path = temp_duckdb("current-schema");
    {
        let conn = duckdb::Connection::open(&path).expect("a writable file");
        conn.execute_batch("CREATE SCHEMA analytics; CREATE TABLE analytics.t(a INTEGER)")
            .expect("the schema and the table");
    }
    let catalog = tokio::runtime::Runtime::new().unwrap().block_on(async {
        let mut target = DuckdbTarget::new(&path);
        target.allow_create = true;
        let connector = DuckdbConnector::new(target);
        let mut session = connector.connect().await.expect("a session");
        session
            .apply_context(&SessionContext {
                schema: Some("analytics".to_owned()),
                read_only: false,
                only_schema: false,
            })
            .await
            .expect("the schema of the console");
        session.read_catalog().await.expect("the catalog")
    });
    assert_eq!(catalog.current_schema.as_deref(), Some("analytics"));
    assert!(
        catalog
            .schemas
            .iter()
            .any(|schema| schema.name == "analytics"),
        "the schemas: {:?}",
        catalog
            .schemas
            .iter()
            .map(|schema| &schema.name)
            .collect::<Vec<_>>()
    );
}

/// Creates a DuckDB file with a `public.player` table for the tests of an attached
/// database, and returns the path of the file.
fn attached_duckdb(name: &str) -> PathBuf {
    let path = temp_duckdb(name).with_file_name("attached.duckdb");
    for suffix in ["", ".wal", ".tmp"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    {
        let conn = duckdb::Connection::open(&path).expect("a writable file");
        conn.execute_batch(
            "CREATE SCHEMA public; CREATE TABLE public.player(id INTEGER, name TEXT); \
             INSERT INTO public.player VALUES (1, 'one'), (2, 'two')",
        )
        .expect("the schema and the table");
    }
    path
}

#[test]
fn the_catalog_names_the_schema_of_an_attached_database() {
    let path = attached_duckdb("attach-catalog");
    let mut h = Harness::open("attach-catalog", Settings::default());
    let attach = format!("ATTACH '{}' AS db (READ_ONLY)", path.display());
    h.run(&["CREATE TABLE local(v INTEGER)", &attach]);
    let catalog = h.catalog();
    let names: Vec<&str> = catalog
        .schemas
        .iter()
        .map(|schema| schema.name.as_str())
        .collect();
    assert!(
        names.contains(&"main") && names.contains(&"db.public"),
        "the schemas: {names:?}"
    );
    let own = catalog
        .schema("main")
        .expect("the schema of the connection");
    assert!(
        own.relations
            .iter()
            .any(|relation| relation.name == "local"),
        "the own tables: {:?}",
        own.relations
    );
    let attached = catalog
        .schema("db.public")
        .expect("the schema of the attached database");
    assert!(
        attached
            .relations
            .iter()
            .any(|relation| relation.name == "player"),
        "the attached tables: {:?}",
        attached.relations
    );
}

#[test]
fn a_table_of_an_attached_database_reads() {
    let path = attached_duckdb("attach-read");
    let mut h = Harness::open("attach-read", Settings::default());
    let attach = format!("ATTACH '{}' AS db (READ_ONLY)", path.display());
    h.run(&[&attach]);
    let relation = RelationRef {
        schema: "db.public".to_owned(),
        relation: "player".to_owned(),
    };
    // The query is the one the interface builds to open the table.
    assert_eq!(
        sqln::table::from_clause(&relation, sqln::sql::Dialect::DuckDb),
        "\"db\".\"public\".\"player\""
    );
    let run = h.run(&[&format!(
        "SELECT * FROM {}",
        sqln::table::from_clause(&relation, sqln::sql::Dialect::DuckDb)
    )]);
    assert_eq!(run.statuses, success(1));
    assert_eq!(run.columns, [["id", "name"]]);
    assert_eq!(run.rows.len(), 2);
    assert_eq!(run.rows[0].get(0).unwrap(), number("1"));
    assert_eq!(run.rows[1].get(1).unwrap(), Value::Text("two"));
}

#[test]
fn the_columns_of_an_attached_relation_read() {
    let path = attached_duckdb("attach-columns");
    let columns = tokio::runtime::Runtime::new().unwrap().block_on(async {
        let mut target = DuckdbTarget::new(temp_duckdb("attach-columns"));
        target.allow_create = true;
        let connector = DuckdbConnector::new(target);
        let mut session = connector.connect().await.expect("a session");
        session
            .run(
                &format!("ATTACH '{}' AS db (READ_ONLY)", path.display()),
                sink(),
            )
            .await
            .expect("the attach");
        session
            .read_columns("db.public", "player")
            .await
            .expect("the columns of an attached relation")
    });
    assert_eq!(columns, ["id", "name"]);
}

#[test]
fn a_console_reads_the_schema_of_an_attached_database() {
    let path = attached_duckdb("attach-schema");
    let (current, count) = tokio::runtime::Runtime::new().unwrap().block_on(async {
        let mut target = DuckdbTarget::new(temp_duckdb("attach-schema"));
        target.allow_create = true;
        let connector = DuckdbConnector::new(target);
        let mut session = connector.connect().await.expect("a session");
        session
            .run(
                &format!("ATTACH '{}' AS db (READ_ONLY)", path.display()),
                sink(),
            )
            .await
            .expect("the attach");
        session
            .apply_context(&SessionContext {
                schema: Some("db.public".to_owned()),
                read_only: false,
                only_schema: false,
            })
            .await
            .expect("the schema of the console");
        let catalog = session.read_catalog().await.expect("the catalog");
        let run = session
            .run("SELECT * FROM player", sink())
            .await
            .expect("the unqualified read");
        (catalog.current_schema, run.rows)
    });
    assert_eq!(current.as_deref(), Some("db.public"));
    assert_eq!(count, 2);
}
