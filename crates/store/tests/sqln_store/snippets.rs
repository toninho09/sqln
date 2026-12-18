// The snippet files: the description line, the precedence of the project, and a save
// that never replaces a file.

use std::fs;

use sqln_store::store::Root;
use sqln_store::store::snippets::{self, Snippet};
use sqln_testkit::temp_dir;

fn write(root: &Root, file: &str, content: &str) {
    fs::create_dir_all(root.snippets_dir()).unwrap();
    fs::write(root.snippets_dir().join(file), content).unwrap();
}

#[test]
fn a_project_snippet_hides_a_global_snippet_with_the_same_name() {
    let global = Root::global(temp_dir!("snippets_global"));
    let project = Root::global(temp_dir!("snippets_project"));
    write(&global, "top.sql", "-- Global top\nselect 1\n");
    write(&global, "alone.sql", "select 2\n");
    write(&global, "notes.txt", "not a snippet");
    write(&global, "bad name.sql", "select 3");
    write(
        &project,
        "top.sql",
        "-- Project top\nselect * from t where id = :id\n\n",
    );

    let list = snippets::load(Some(&project), Some(&global));

    assert_eq!(
        list,
        vec![
            Snippet {
                name: "alone".to_owned(),
                description: String::new(),
                text: "select 2".to_owned(),
            },
            Snippet {
                name: "top".to_owned(),
                description: "Project top".to_owned(),
                text: "select * from t where id = :id".to_owned(),
            },
        ]
    );
}

#[test]
fn a_save_refuses_a_bad_name_and_an_existing_snippet() {
    let root = Root::global(temp_dir!("snippets_save"));

    let path = snippets::save(&root, "top-10", "select 1  \n").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "--\nselect 1\n");

    let taken = snippets::save(&root, "top-10", "select 2").unwrap_err();
    assert!(taken.contains("exists"), "{taken}");
    assert_eq!(fs::read_to_string(&path).unwrap(), "--\nselect 1\n");

    let bad = snippets::save(&root, "../x", "select 3").unwrap_err();
    assert!(bad.contains("letters, digits"), "{bad}");
}

#[test]
fn a_saved_snippet_that_starts_with_a_comment_round_trips_and_a_large_selection_is_refused() {
    let root = Root::global(temp_dir!("snippets_round_trip"));
    let sql = "-- find open orders\nselect * from orders where status = 'open'";
    let path = snippets::save(&root, "open-orders", sql).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), format!("--\n{sql}\n"));
    let comment = snippets::save(&root, "only-comment", "-- only a comment").unwrap();
    assert_eq!(
        fs::read_to_string(&comment).unwrap(),
        "--\n-- only a comment\n"
    );

    let list = snippets::load(Some(&root), None);
    assert_eq!(
        list,
        vec![
            Snippet {
                name: "only-comment".to_owned(),
                description: String::new(),
                text: "-- only a comment".to_owned(),
            },
            Snippet {
                name: "open-orders".to_owned(),
                description: String::new(),
                text: sql.to_owned(),
            },
        ]
    );

    let large = "x".repeat(snippets::MOST_BYTES as usize);
    let refused = snippets::save(&root, "large", &large).unwrap_err();
    assert!(refused.contains("larger than 256 KiB"), "{refused}");
    assert!(!root.snippets_dir().join("large.sql").exists());
}
