//! The saved choices of import and export.

use super::*;

#[test]
fn the_import_choices_stay_in_the_global_file_only() {
    let (store, _) = two_connections("p-import-global");
    let project = fs::read_to_string(store.project.as_ref().unwrap().config_file()).unwrap();
    let choices = ImportChoices {
        encoding: Encoding::Windows1252,
        header: false,
        delimiter: Delimiter::Semicolon,
        batch: 50,
        record_mib: 64,
        folder: Some(PathBuf::from("/data/in")),
        ..ImportChoices::default()
    };
    config::change_import(&store.global, choices.clone()).unwrap();
    assert_eq!(
        fs::read_to_string(store.project.as_ref().unwrap().config_file()).unwrap(),
        project
    );
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(text.contains("\"import\""), "{text}");
    assert!(text.contains("first"), "the connections stay: {text}");
    assert!(text.contains("\"recordMib\": 64"), "{text}");
    assert_eq!(config::load(&store).config.unwrap().import, choices);
    // An older SQLN refuses an unknown key, so the default value stays out.
    config::change_import(&store.global, ImportChoices::default()).unwrap();
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(!text.contains("recordMib"), "{text}");
}

#[test]
fn a_file_without_import_choices_gives_the_defaults() {
    let (store, _) = two_connections("p-import-default");
    assert_eq!(
        config::load(&store).config.unwrap().import,
        ImportChoices::default()
    );
}

#[test]
fn import_in_a_project_file_is_a_configuration_error() {
    let (store, _) = two_connections("p-import-project");
    write_config(
        store.project.as_ref().unwrap(),
        r#"{"import":{"header":false}}"#,
        &[],
    );
    let error = config::load(&store).config.unwrap_err().to_string();
    assert!(error.contains("import"), "{error}");
}

#[test]
fn an_import_batch_of_zero_is_a_configuration_error() {
    let (store, _) = two_connections("p-import-batch");
    write_config(&store.global, r#"{"import":{"batch":0}}"#, &[]);
    let error = config::load(&store).config.unwrap_err().to_string();
    assert!(error.contains("batch"), "{error}");
}

#[test]
fn the_settings_keep_the_import_choices() {
    let choices = ImportChoices {
        header: false,
        ..ImportChoices::default()
    };
    let preferences = Preferences {
        import: Some(choices.clone()),
        ..Preferences::default()
    };
    let form = SettingsForm::new(preferences, None);
    assert_eq!(form.preferences().unwrap().import, Some(choices));
}

#[test]
fn the_export_choices_stay_in_the_global_file_only() {
    let (store, _) = two_connections("p-export-global");
    let project = fs::read_to_string(store.project.as_ref().unwrap().config_file()).unwrap();
    let choices = ExportChoices {
        format: ExportFormat::Json,
        delimiter: Delimiter::Semicolon,
        batch: 50,
        folder: Some(PathBuf::from("/data/out")),
        ..ExportChoices::default()
    };
    config::change_export(&store.global, choices.clone()).unwrap();
    assert_eq!(
        fs::read_to_string(store.project.as_ref().unwrap().config_file()).unwrap(),
        project
    );
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(text.contains("\"export\""), "{text}");
    assert!(text.contains("first"), "the connections stay: {text}");
    assert_eq!(config::load(&store).config.unwrap().export, choices);
}

#[test]
fn a_file_without_export_choices_gives_the_defaults() {
    let (store, _) = two_connections("p-export-default");
    assert_eq!(
        config::load(&store).config.unwrap().export,
        ExportChoices::default()
    );
}

#[test]
fn export_in_a_project_file_is_a_configuration_error() {
    let (store, _) = two_connections("p-export-project");
    write_config(
        store.project.as_ref().unwrap(),
        r#"{"export":{"format":"tsv"}}"#,
        &[],
    );
    let error = config::load(&store).config.unwrap_err().to_string();
    assert!(error.contains("export"), "{error}");
}

#[test]
fn a_batch_of_zero_is_a_configuration_error() {
    let (store, _) = two_connections("p-export-batch");
    write_config(&store.global, r#"{"export":{"batch":0}}"#, &[]);
    let error = config::load(&store).config.unwrap_err().to_string();
    assert!(error.contains("batch"), "{error}");
}

#[test]
fn the_settings_keep_the_export_choices() {
    let choices = ExportChoices {
        format: ExportFormat::Tsv,
        ..ExportChoices::default()
    };
    let preferences = Preferences {
        export: Some(choices.clone()),
        ..Preferences::default()
    };
    let form = SettingsForm::new(preferences, None);
    assert_eq!(form.preferences().unwrap().export, Some(choices));
}

#[test]
fn an_export_saves_its_choices_without_the_change_question() {
    let (store, base) = two_connections("p-export-session");
    let output = base.join("files").join("out.csv");
    let mut session = Session::start(&store);
    session.write("SELECT 1 AS a;");
    session.press(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT));
    session.pump_until("the run gave no result", |session| {
        let console = session.app.console();
        !console.is_busy() && !console.results.is_empty()
    });
    session.prefix('j');
    session.code(KeyCode::Char('e'));
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    for _ in 0..100 {
        session.code(KeyCode::Backspace);
    }
    session.write(&output.display().to_string());
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Right);
    session.click_text("[Export]");
    session.pump_until("the export did not end", |session| {
        !session.app.console().is_busy() && output.exists()
    });
    assert_eq!(fs::read_to_string(&output).unwrap(), "a\n1\n");
    let saved = config::load(&store).config.unwrap().export;
    assert_eq!(saved.delimiter, Delimiter::Semicolon);
    assert_eq!(saved.folder.as_deref(), output.parent());

    session.now += Duration::from_secs(10);
    session.app.tick_at(session.now);
    session.assert_not_sees("Reload");
}
