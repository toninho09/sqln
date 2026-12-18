//! Structure, diagrams, statistics, and table views.

use super::*;

#[test]
fn the_structure_queries_read_the_catalog_of_each_server() {
    for server in servers() {
        let mut h = Harness::open(&server, Settings::default());
        h.run_ok(&[
            "DROP VIEW IF EXISTS s_view",
            "DROP TABLE IF EXISTS s_child",
            "DROP TABLE IF EXISTS s_parent",
            "CREATE TABLE s_parent (a int, b int, PRIMARY KEY (a, b))",
            "CREATE TABLE s_child (\
               id int PRIMARY KEY, \
               label varchar(30) NOT NULL DEFAULT 'x', \
               pa int, \
               pb int, \
               CONSTRAINT s_fk FOREIGN KEY (pa, pb) REFERENCES s_parent (a, b) \
                 ON DELETE CASCADE)",
            "CREATE INDEX s_idx ON s_child (label, pa)",
            "CREATE VIEW s_view AS SELECT id FROM s_child",
        ]);
        h.manager.load_catalog(h.connection, 0, Vec::new());
        let catalog = h.wait_event(|event| match event {
            ExecEvent::CatalogLoaded { catalog, .. } => Some(catalog.unwrap()),
            _ => None,
        });
        let schema = catalog.current_schema.clone().unwrap();
        let dialect = match server.kind {
            Kind::Postgres => Dialect::Postgres,
            Kind::MySql => Dialect::MySql,
        };
        let child = RelationRef {
            schema: schema.clone(),
            relation: "s_child".into(),
        };
        let mut read = |scope, target: &RelationRef, section| {
            let sql = structure_sql(dialect, scope, target, section).unwrap();
            h.run_ok(&[&sql])
        };

        let columns = read(Scope::Relation, &child, Section::Columns);
        assert_eq!(
            columns.columns[0],
            ["name", "type", "nullable", "default", "key", "comment"],
            "{:?}",
            server.kind
        );
        assert_eq!(columns.rows.len(), 4, "{:?}", server.kind);
        assert_eq!(columns.text(0, 0), "id");
        assert_eq!(columns.text(0, 2), "no");
        assert_eq!(columns.text(0, 4), "PK");
        assert_eq!(
            columns.rows[1].get(4).unwrap(),
            Value::Null,
            "{:?}",
            server.kind
        );
        assert!(columns.text(1, 1).contains("30"), "{:?}", server.kind);
        assert!(columns.text(1, 3).contains('x'), "{:?}", server.kind);
        assert_eq!(columns.text(2, 2), "yes");

        let indexes = read(Scope::Relation, &child, Section::Indexes);
        assert_eq!(indexes.columns[0], ["name", "columns", "unique"]);
        let index = (0..indexes.rows.len())
            .find(|row| indexes.text(*row, 0) == "s_idx")
            .unwrap();
        assert_eq!(indexes.text(index, 1), "label, pa", "{:?}", server.kind);
        assert_eq!(indexes.text(index, 2), "no");
        let primary = (0..indexes.rows.len())
            .find(|row| indexes.text(*row, 1) == "id")
            .unwrap();
        assert_eq!(indexes.text(primary, 2), "yes");

        let keys = read(Scope::Relation, &child, Section::ForeignKeys);
        assert_eq!(
            keys.columns[0],
            ["name", "columns", "references", "on_update", "on_delete"]
        );
        assert_eq!(keys.rows.len(), 1, "{:?}", server.kind);
        assert_eq!(keys.text(0, 0), "s_fk");
        assert_eq!(keys.text(0, 1), "pa, pb");
        assert_eq!(keys.text(0, 2), format!("{schema}.s_parent (a, b)"));
        assert_eq!(keys.text(0, 3), "NO ACTION", "{:?}", server.kind);
        assert_eq!(keys.text(0, 4), "CASCADE");

        let view = RelationRef {
            schema: schema.clone(),
            relation: "s_view".into(),
        };
        let columns = read(Scope::Relation, &view, Section::Columns);
        assert_eq!(columns.rows.len(), 1, "{:?}", server.kind);

        let in_schema = RelationRef {
            schema: schema.clone(),
            relation: String::new(),
        };
        let wide = read(Scope::Schema, &in_schema, Section::Columns);
        assert_eq!(
            wide.columns[0],
            ["schema", "relation", "name", "type", "nullable", "default"]
        );
        let found = |run: &Run| {
            (0..run.rows.len())
                .filter(|row| run.text(*row, 1).starts_with("s_"))
                .count()
        };
        assert_eq!(found(&wide), 7, "{:?}", server.kind);

        let everything = read(Scope::Connection, &RelationRef::default(), Section::Columns);
        assert_eq!(found(&everything), 7, "{:?}", server.kind);
        assert!(
            !(0..everything.rows.len()).any(|row| {
                let name = everything.text(row, 0);
                name == "information_schema" || name == "mysql" || name.starts_with("pg_")
            }),
            "{:?}",
            server.kind
        );
        h.run_ok(&[
            "DROP VIEW s_view",
            "DROP TABLE s_child",
            "DROP TABLE s_parent",
        ]);
    }
}

/// Reads the diagram of a schema, with only the tables whose names start with `prefix`.
/// The tests share each server, so the schema holds the tables of other tests.
fn er_model(h: &mut Harness, dialect: Dialect, schema: &str, prefix: &str) -> Model {
    let [columns, keys] = diagram_sql(dialect, schema).unwrap();
    let ours = |name: &str| name.starts_with(prefix);
    let (column_rows, key_rows) = (h.run_ok(&[&columns]).rows, h.run_ok(&[&keys]).rows);
    let columns = column_rows.iter().filter_map(parse_column);
    let columns = columns.filter(|row| ours(&row.relation.relation)).collect();
    let keys = key_rows.iter().filter_map(parse_key);
    let keys = keys
        .filter(|row| ours(&row.relation.relation) || ours(&row.target.relation))
        .collect();
    Model::build(columns, keys, &Focus::Schema(schema.to_owned()))
}

/// Describes each link as `child(columns) -> schema.parent(columns)`.
fn er_links(model: &Model) -> Vec<String> {
    model
        .links
        .iter()
        .map(|link| {
            let (child, parent) = (&model.entities[link.child], &model.entities[link.parent]);
            let from: Vec<&str> = link
                .child_columns
                .iter()
                .map(|&column| child.columns[column].name.as_str())
                .collect();
            let to: Vec<&str> = link
                .parent_columns
                .iter()
                .map(|column| column.map_or("?", |column| parent.columns[column].name.as_str()))
                .collect();
            format!(
                "{}({}) -> {}.{}({})",
                child.relation.relation,
                from.join(","),
                parent.relation.schema,
                parent.relation.relation,
                to.join(",")
            )
        })
        .collect()
}

#[test]
fn the_diagram_queries_read_tables_keys_and_other_schemas_of_each_server() {
    for server in servers() {
        let mut h = Harness::open(&server, Settings::default());
        let (dialect, other) = match server.kind {
            Kind::Postgres => (Dialect::Postgres, "CREATE SCHEMA IF NOT EXISTS erk_other"),
            Kind::MySql => (Dialect::MySql, "CREATE DATABASE IF NOT EXISTS erk_other"),
        };
        h.manager.load_catalog(h.connection, 0, Vec::new());
        let schema = h.wait_event(|event| match event {
            ExecEvent::CatalogLoaded { catalog, .. } => {
                Some(catalog.unwrap().current_schema.unwrap())
            }
            _ => None,
        });
        let audit = format!(
            "CREATE TABLE erk_other.erk_audit (id int PRIMARY KEY, child int, \
             CONSTRAINT erk_audit_child FOREIGN KEY (child) REFERENCES {schema}.erk_child (id))"
        );
        h.run_ok(&[
            other,
            "DROP TABLE IF EXISTS erk_other.erk_audit",
            "DROP VIEW IF EXISTS erk_view",
            "DROP TABLE IF EXISTS erk_child",
            "DROP TABLE IF EXISTS erk_parent",
            "DROP TABLE IF EXISTS erk_other.erk_users",
            "CREATE TABLE erk_other.erk_users (id int PRIMARY KEY)",
            "CREATE TABLE erk_parent (a int, b int, PRIMARY KEY (a, b))",
            "CREATE TABLE erk_child (id int PRIMARY KEY, pa int NOT NULL, pb int NOT NULL, \
               owner int, \
               CONSTRAINT erk_fk FOREIGN KEY (pa, pb) REFERENCES erk_parent (a, b), \
               CONSTRAINT erk_owner FOREIGN KEY (owner) REFERENCES erk_other.erk_users (id))",
            &audit,
            "CREATE VIEW erk_view AS SELECT id FROM erk_child",
        ]);
        let model = er_model(&mut h, dialect, &schema, "erk_");
        let entities: Vec<(String, bool)> = model
            .entities
            .iter()
            .map(|entity| (entity.relation.relation.clone(), entity.stub))
            .collect();
        // The view stays out, and the tables of the other schema are stubs.
        assert_eq!(
            entities,
            [
                ("erk_child".to_owned(), false),
                ("erk_parent".to_owned(), false),
                ("erk_audit".to_owned(), true),
                ("erk_users".to_owned(), true),
            ],
            "{:?}",
            server.kind
        );
        assert_eq!(
            er_links(&model),
            [
                format!("erk_child(pa,pb) -> {schema}.erk_parent(a,b)"),
                "erk_child(owner) -> erk_other.erk_users(?)".to_owned(),
                format!("erk_audit() -> {schema}.erk_child(id)"),
            ],
            "{:?}",
            server.kind
        );
        let parent = &model.entities[1];
        assert_eq!(parent.columns[1].primary, Some(2), "{:?}", server.kind);
        assert!(parent.columns[0].ty.contains("int"), "{:?}", server.kind);
        let text = to_mermaid(&model, sqln::diagram::Detail::Full);
        assert!(text.contains("e2 ||..o{ e1 : \"pa, pb\""), "{text}");
        assert!(text.contains("e4 |o..o{ e1 : \"owner\""), "{text}");
        h.run_ok(&[
            "DROP TABLE erk_other.erk_audit",
            "DROP VIEW erk_view",
            "DROP TABLE erk_child",
            "DROP TABLE erk_parent",
            "DROP TABLE erk_other.erk_users",
        ]);
    }
}

#[test]
fn a_partitioned_table_appears_once_with_its_keys() {
    for server in servers()
        .into_iter()
        .filter(|server| server.kind == Kind::Postgres)
    {
        let mut h = Harness::open(&server, Settings::default());
        h.run_ok(&[
            "DROP TABLE IF EXISTS erp_part_ref",
            "DROP TABLE IF EXISTS erp_part",
            "DROP TABLE IF EXISTS erp_part_parent",
            "CREATE TABLE erp_part_parent (id int PRIMARY KEY)",
            "CREATE TABLE erp_part (id int, k int, owner int REFERENCES erp_part_parent, \
               PRIMARY KEY (id, k)) PARTITION BY RANGE (k)",
            "CREATE TABLE erp_part_1 PARTITION OF erp_part FOR VALUES FROM (0) TO (10)",
            "CREATE TABLE erp_part_2 PARTITION OF erp_part FOR VALUES FROM (10) TO (20)",
            "CREATE TABLE erp_part_ref (id int PRIMARY KEY, pid int, pk int, \
               FOREIGN KEY (pid, pk) REFERENCES erp_part (id, k))",
        ]);
        let model = er_model(&mut h, Dialect::Postgres, "public", "erp_");
        let names: Vec<&str> = model
            .entities
            .iter()
            .map(|entity| entity.relation.relation.as_str())
            .collect();
        assert_eq!(names, ["erp_part", "erp_part_parent", "erp_part_ref"]);
        assert_eq!(
            er_links(&model),
            [
                "erp_part(owner) -> public.erp_part_parent(id)",
                "erp_part_ref(pid,pk) -> public.erp_part(id,k)",
            ]
        );
        h.run_ok(&[
            "DROP TABLE erp_part_ref",
            "DROP TABLE erp_part",
            "DROP TABLE erp_part_parent",
        ]);
    }
}

#[test]
fn a_hostile_name_stays_a_name_in_the_structure_queries() {
    for server in servers() {
        let mut h = Harness::open(&server, Settings::default());
        let dialect = match server.kind {
            Kind::Postgres => Dialect::Postgres,
            Kind::MySql => Dialect::MySql,
        };
        let name = "x'; DROP TABLE s_safe; -- \\";
        let quoted = sqln::sql::quote_identifier(name, dialect);
        let (drop_table, create) = (
            format!("DROP TABLE IF EXISTS {quoted}"),
            format!("CREATE TABLE {quoted} (id int)"),
        );
        h.run_ok(&[
            "DROP TABLE IF EXISTS s_safe",
            "CREATE TABLE s_safe (id int)",
            &drop_table,
            &create,
        ]);
        h.manager.load_catalog(h.connection, 0, Vec::new());
        let schema = h.wait_event(|event| match event {
            ExecEvent::CatalogLoaded { catalog, .. } => {
                Some(catalog.unwrap().current_schema.unwrap())
            }
            _ => None,
        });
        let target = RelationRef {
            schema,
            relation: name.into(),
        };
        for section in Section::ALL {
            let sql = structure_sql(dialect, Scope::Relation, &target, section).unwrap();
            let run = h.run_ok(&[&sql]);
            if section == Section::Columns {
                assert_eq!(run.rows.len(), 1, "{:?}", server.kind);
            }
        }
        h.run_ok(&["SELECT * FROM s_safe", &drop_table, "DROP TABLE s_safe"]);
    }
}

#[test]
fn table_statistics_reads_one_metric_per_row() {
    for server in servers() {
        let mut h = Harness::open(&server, Settings::default());
        let dialect = match server.kind {
            Kind::Postgres => Dialect::Postgres,
            Kind::MySql => Dialect::MySql,
        };
        h.run_ok(&[
            "DROP TABLE IF EXISTS s_stats",
            "CREATE TABLE s_stats (id int)",
        ]);
        h.manager.load_catalog(h.connection, 0, Vec::new());
        let schema = h.wait_event(|event| match event {
            ExecEvent::CatalogLoaded { catalog, .. } => {
                Some(catalog.unwrap().current_schema.unwrap())
            }
            _ => None,
        });
        let target = RelationRef {
            schema,
            relation: "s_stats".into(),
        };
        let sql = structure_sql(dialect, Scope::Relation, &target, Section::Statistics).unwrap();
        let run = h.run_ok(&[&sql]);
        assert_eq!(run.columns.first().unwrap(), &["name", "value"]);
        let metrics: Vec<String> = run
            .rows
            .iter()
            .map(|row| row.get(0).unwrap().full_text().to_owned())
            .collect();
        assert_eq!(metrics.first().map(String::as_str), Some("estimated rows"));
        let expected = match server.kind {
            Kind::Postgres => 12,
            Kind::MySql => 8,
        };
        assert_eq!(metrics.len(), expected, "{:?}: {metrics:?}", server.kind);
        let has_size = metrics.iter().any(|metric| metric.ends_with("size"));
        assert!(has_size, "{:?}: {metrics:?}", server.kind);
        h.run_ok(&["DROP TABLE s_stats"]);
    }
}

#[test]
fn a_table_view_pages_filters_and_orders_rows_of_each_server() {
    for server in servers() {
        // The sort key reads the table again with `ORDER BY`.
        let mut s = Screen::open_with(&server, HeaderSort::Database);
        s.wait_for("test server");
        let fill = match server.kind {
            Kind::Postgres => {
                "INSERT INTO app_pages SELECT g, 'row' || g FROM generate_series(1, 250) g;"
            }
            Kind::MySql => {
                "INSERT INTO app_pages WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n WHERE x < 250) \
                 SELECT x, CONCAT('row', x) FROM n;"
            }
        };
        s.run_script(&format!(
            "DROP TABLE IF EXISTS app_pages;\nCREATE TABLE app_pages (id int, label varchar(30));\n{fill}"
        ));
        assert!(
            s.app
                .console()
                .messages
                .iter()
                .any(|message| message.text.contains("changed"))
        );

        s.open_table("app_pages");
        assert_eq!(s.table_ids().len(), 100);
        assert!(s.app.table().unwrap().has_more);
        s.prefix('j');
        s.code(KeyCode::Char('c'));
        s.wait_table();
        assert_eq!(s.app.table().unwrap().total, Some(250));
        assert_eq!(s.table_ids().len(), 100);
        s.wait_for("100 of 250 rows loaded");
        s.prefix('k');
        s.code(KeyCode::Tab);
        s.type_text("id ASC");
        s.code(KeyCode::Enter);
        s.wait_table();
        s.prefix('j');
        s.code(KeyCode::Char('m'));
        s.wait_table();
        assert_eq!(s.table_ids().len(), 200);
        assert_eq!(s.app.table().unwrap().result.view.row, 0);
        s.wait_for("Page 1 of 2+");

        // The next loaded page needs no load. The last page loads before the move.
        s.code(KeyCode::Char(']'));
        assert_eq!(s.app.table().unwrap().result.view.row, 100);
        s.wait_for("Page 2 of 2+");
        s.code(KeyCode::Char(']'));
        s.wait_table();
        assert_eq!(s.table_ids().len(), 250);
        assert!(!s.app.table().unwrap().has_more);
        assert_eq!(s.app.table().unwrap().result.view.row, 200);
        assert_eq!(s.table_ids()[200], "201");
        s.wait_for("Page 3 of 3");
        s.code(KeyCode::Char('['));
        assert_eq!(s.app.table().unwrap().result.view.row, 100);
        s.code(KeyCode::Char(']'));
        s.code(KeyCode::Char(']'));
        assert_eq!(s.app.table().unwrap().result.view.row, 200);
        assert!(!s.app.table().unwrap().is_busy());

        s.prefix('k');
        s.code(KeyCode::Tab);
        s.code(KeyCode::End);
        for _ in 0.."id ASC".len() {
            s.code(KeyCode::Backspace);
        }

        // The filter and the order run in the database.
        s.prefix('k');
        s.type_text("id % 50 = 0 -- a note");
        s.code(KeyCode::Tab);
        s.type_text("id DESC");
        s.code(KeyCode::Enter);
        s.wait_table();
        assert_eq!(s.table_ids(), ["250", "200", "150", "100", "50"]);

        // A text with a second statement never reaches the server.
        s.set_filter("id = 1; DROP TABLE app_pages");
        s.code(KeyCode::Enter);
        s.wait_for("must stay in one statement");
        assert!(s.table_ids().is_empty());

        // A server error clears the grid and shows its text.
        s.set_filter("no_such_column = 1");
        s.code(KeyCode::Enter);
        s.wait_table();
        assert!(s.table_ids().is_empty());
        s.wait_for("no_such_column");

        // The sort key keeps the applied filter, and the order follows the column.
        s.set_filter("");
        s.code(KeyCode::Enter);
        s.wait_table();
        s.prefix('j');
        s.code(KeyCode::Right);
        s.code(KeyCode::Char('s'));
        s.wait_table();
        assert_eq!(s.app.table().unwrap().order.text(), "label ASC");
        assert_eq!(&s.table_ids()[..3], ["1", "10", "100"]);
        s.app.shutdown();

        let mut s = Screen::open(&server);
        s.run_script("DROP TABLE app_pages;");
        s.app.shutdown();
    }
}

#[test]
fn a_table_view_quotes_the_names_of_each_server() {
    for server in servers() {
        let mut s = Screen::open(&server);
        s.wait_for("test server");
        let (create, insert, drop) = match server.kind {
            Kind::Postgres => (
                "CREATE TABLE \"App Items\" (\"select\" int, \"Mixed Case\" text)",
                "INSERT INTO \"App Items\" VALUES (1, 'a'), (2, 'b')",
                "DROP TABLE \"App Items\"",
            ),
            Kind::MySql => (
                "CREATE TABLE `App Items` (`select` int, `Mixed Case` text)",
                "INSERT INTO `App Items` VALUES (1, 'a'), (2, 'b')",
                "DROP TABLE `App Items`",
            ),
        };
        let drop_first = drop.replace("DROP TABLE", "DROP TABLE IF EXISTS");
        s.run_script(&format!("{drop_first};\n{create};\n{insert};"));
        assert!(
            s.app
                .console()
                .messages
                .iter()
                .any(|message| message.text.contains("changed"))
        );
        s.open_table("App Items");
        assert_eq!(s.table_ids(), ["1", "2"]);
        s.wait_for("Mixed Case");
        s.prefix('k');
        s.type_text("sel");
        // The list shows the keywords at once, and the columns after their read.
        s.wait_for("col select");
        s.code(KeyCode::Tab);
        // The list quotes a word that the database reserves.
        let text = s.app.table().unwrap().filter.text().to_owned();
        assert!(text.contains('"') || text.contains('`'), "{text}");
        s.type_text(" = 2");
        s.code(KeyCode::Enter);
        s.wait_table();
        assert_eq!(s.table_ids(), ["2"]);
        s.app.shutdown();

        let mut s = Screen::open(&server);
        s.run_script(&format!("{drop};"));
        s.app.shutdown();
    }
}
