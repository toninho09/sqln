//! The key pages and the catalog of a Redis server.

use super::*;

#[test]
fn a_key_page_reads_each_type() {
    for uri in uris() {
        let mut h = open(&uri);
        h.run_ok(&[
            "DEL page:s page:l page:h page:t page:z page:x",
            "SET page:s text",
            "RPUSH page:l a b c d e",
            "HSET page:h f1 v1 f2 v2 f3 v3",
            "SADD page:t m1 m2 m3",
            "ZADD page:z 1 one 2 two 3 three",
            "XADD page:x 1-1 a 1",
            "XADD page:x 2-1 b 2",
        ]);

        assert_eq!(page(&mut h, "page:s", 0, 3).grid(), [["text"]]);
        assert!(page(&mut h, "page:s", 3, 3).rows.is_empty());

        assert_eq!(page(&mut h, "page:l", 0, 2).grid(), [["a"], ["b"]]);
        assert_eq!(page(&mut h, "page:l", 2, 2).grid(), [["c"], ["d"]]);
        assert_eq!(page(&mut h, "page:l", 4, 2).grid(), [["e"]]);

        let first = page(&mut h, "page:h", 0, 2);
        let second = page(&mut h, "page:h", 2, 2);
        assert_eq!(first.columns, [["field", "value"]]);
        assert_eq!(first.rows.len(), 2);
        assert_eq!(second.rows.len(), 1);
        let mut all: Vec<_> = first.grid().into_iter().chain(second.grid()).collect();
        all.sort();
        assert_eq!(all, [["f1", "v1"], ["f2", "v2"], ["f3", "v3"]]);

        let run = page(&mut h, "page:t", 0, 10);
        assert_eq!(run.columns, [["value"]]);
        assert_eq!(run.rows.len(), 3);

        let run = page(&mut h, "page:z", 1, 2);
        assert_eq!(run.columns, [["member", "score"]]);
        assert_eq!(run.grid(), [["two", "2"], ["three", "3"]]);

        let run = page(&mut h, "page:x", 1, 2);
        assert_eq!(run.columns, [["id", "fields"]]);
        assert_eq!(run.grid(), [["2-1", "[b, 2]"]]);
    }
}

#[test]
fn a_deep_stream_page_reads_past_many_parts() {
    for uri in uris() {
        let mut h = open(&uri);
        h.run_ok(&["DEL page:deep"]);
        let adds: Vec<String> = (1..=2_500)
            .map(|index| format!("XADD page:deep {index}-0 f {index}"))
            .collect();
        let adds: Vec<&str> = adds.iter().map(String::as_str).collect();
        h.run_ok(&adds);
        let run = page(&mut h, "page:deep", 2_498, 5);
        assert_eq!(
            run.grid(),
            [["2499-0", "[f, 2499]"], ["2500-0", "[f, 2500]"]]
        );
        let run = page(&mut h, "page:deep", 999, 2);
        assert_eq!(
            run.grid(),
            [["1000-0", "[f, 1000]"], ["1001-0", "[f, 1001]"]]
        );
    }
}

#[test]
fn a_key_page_reports_a_missing_key() {
    for uri in uris() {
        let mut h = open(&uri);
        h.run_ok(&["DEL page:gone"]);
        let relation = RelationRef {
            schema: "0".to_owned(),
            relation: "page:gone".to_owned(),
        };
        let run = h.run(&[&value_page(&relation, 0, 2)]);
        assert!(run.error().contains("does not exist"), "{run:?}");
    }
}

#[test]
fn the_catalog_lists_the_databases_and_their_keys() {
    for uri in uris() {
        let mut h = open(&uri);
        h.run_ok(&[
            "SELECT 8",
            "FLUSHDB",
            "SET catalog:a 1",
            "SET catalog:b 2",
            "SET \"\\xff\" 3",
        ]);
        let connector = network_connector(parse_uri(&uri).unwrap());
        assert_eq!(connector.capabilities().namespace, Namespace::Database);
        assert!(!connector.capabilities().transactions);
        let catalog = runtime().block_on(async {
            let mut session = connector.connect().await.unwrap();
            session.read_catalog().await.unwrap()
        });
        assert_eq!(catalog.current_schema.as_deref(), Some("0"));
        assert!(catalog.schema("0").is_some());
        let schema = catalog.schema("8").unwrap();
        let names: Vec<&str> = schema
            .relations
            .iter()
            .map(|key| key.name.as_str())
            .collect();
        assert_eq!(names, ["catalog:a", "catalog:b"]);
        assert!(
            schema.partial,
            "a key that is not UTF-8 stays out of the list"
        );
    }
}

#[test]
fn a_list_reads_its_databases_and_the_current_one_and_the_names_need_no_keys() {
    for uri in uris() {
        let mut h = open(&uri);
        h.run_ok(&[
            "SELECT 12",
            "FLUSHDB",
            "SELECT 11",
            "FLUSHDB",
            "SET listed:a 1",
        ]);
        let connector = network_connector(parse_uri(&uri).unwrap());
        let (catalog, names) = runtime().block_on(async {
            let mut session = connector.connect().await.unwrap();
            let catalog = session.read_catalog_of(&["12".to_owned()]).await.unwrap();
            let names = session.read_schema_names().await.unwrap();
            (catalog, names)
        });
        let found: Vec<&str> = catalog
            .schemas
            .iter()
            .map(|schema| schema.name.as_str())
            .collect();
        // A database of the list appears also when it is empty.
        assert_eq!(found, ["0", "12"]);
        assert!(names.contains(&"0".to_owned()), "{names:?}");
        assert!(names.contains(&"11".to_owned()), "{names:?}");
        assert!(!names.contains(&"12".to_owned()), "{names:?}");
        h.run_ok(&["SELECT 11", "FLUSHDB"]);
    }
}

#[test]
fn a_large_database_gives_a_partial_list() {
    for uri in uris() {
        let mut h = open(&uri);
        let keys: Vec<String> = (0..MAX_KEYS + 50).map(|key| format!("k{key} v")).collect();
        let script = format!("MSET {}", keys.join(" "));
        h.run_ok(&["SELECT 9", "FLUSHDB", &script]);
        let connector = network_connector(parse_uri(&uri).unwrap());
        let catalog = runtime().block_on(async {
            let mut session = connector.connect().await.unwrap();
            session.read_catalog().await.unwrap()
        });
        let schema = catalog.schema("9").unwrap();
        assert_eq!(schema.relations.len(), MAX_KEYS);
        assert!(schema.partial);
        h.run_ok(&["SELECT 9", "FLUSHDB"]);
    }
}

#[test]
fn the_session_stays_in_its_database_after_the_catalog() {
    for uri in uris() {
        let connector = network_connector(parse_uri(&uri).unwrap());
        let keys = runtime().block_on(async {
            let mut session = connector.connect().await.unwrap();
            session.read_catalog().await.unwrap();
            session.read_columns("0", "any").await.unwrap()
        });
        assert!(keys.is_empty());
    }
}
