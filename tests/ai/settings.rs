//! The endpoint, the keys, the consent, the HTTP client, and the settings of the AI completion.

use super::*;

#[test]
fn invalid_endpoints_and_credential_destination_changes_are_refused() {
    let mut p = Provider {
        kind: Kind::Compatible,
        model: "m".into(),
        ..Provider::default()
    };
    for endpoint in [
        "http://example.com/v1",
        "https://user:password@example.com",
        "https://example.com?key=secret",
        "https://example.com/#secret",
    ] {
        p.base_url = endpoint.into();
        assert!(p.validate().is_err());
    }
    p.base_url = "https://example.com/v1".into();
    p.credential = Credential::Vault {
        id: "id".into(),
        endpoint: "https://other.example/v1".into(),
    };
    assert!(p.validate().is_err());
}

#[test]
fn rotating_key_file_is_read_again_and_never_falls_back() {
    let path = std::env::temp_dir().join(format!("sqln-key-{}", uuid::Uuid::new_v4()));
    std::fs::write(&path, "first\r\n").unwrap();
    assert_eq!(ai::credentials::read_file(&path).unwrap().expose(), "first");
    std::fs::write(&path, "second\n").unwrap();
    assert_eq!(
        ai::credentials::read_file(&path).unwrap().expose(),
        "second"
    );
    std::fs::remove_file(&path).unwrap();
    assert!(ai::credentials::read_file(&path).is_err());
}

#[test]
fn replacement_rejects_empty_truncated_and_unchanged_content() {
    assert_eq!(
        ai::replacement("", Some("stop"), ""),
        Err(ai::AiError::NoSql)
    );
    assert_eq!(
        ai::replacement("SELECT", Some("length"), ""),
        Err(ai::AiError::OutputLimit)
    );
    assert_eq!(
        ai::replacement("SELECT", Some("tool_calls"), ""),
        Err(ai::AiError::Unfinished)
    );
    assert_eq!(
        ai::replacement("a", Some("stop"), "a"),
        Err(ai::AiError::Unchanged)
    );
    assert_eq!(
        ai::replacement("```sql\n  42\n```", Some("stop"), "").unwrap(),
        "  42"
    );
}

#[test]
fn configuration_inherits_provider_as_a_unit_and_project_can_disable() {
    let global = Preferences {
        enabled: Some(true),
        max_simultaneous: None,
        provider: Some(Provider::default()),
    };
    let project = Preferences {
        enabled: Some(false),
        max_simultaneous: None,
        provider: None,
    };
    let merged = Preferences::resolve(Some(&global), Some(&project));
    assert!(!merged.enabled());
    assert_eq!(merged.provider, global.provider);
    let old: sqln::store::config::Preferences = serde_json::from_str("{}").unwrap();
    assert!(old.ai_completion.is_none());
}

#[tokio::test]
async fn client_uses_chat_without_sending_keys_in_the_body() {
    let server = Server::new("42", Duration::ZERO);
    let key = sqln::connector::target::Secret::new("test-secret");
    let cancel = tokio_util::sync::CancellationToken::new();
    let provider = server.provider();
    let prepared = ai::prepare(&provider, &context(), &snapshot(Vec::new())).unwrap();
    assert_eq!(
        ai::client::complete(&provider, &prepared, Some(&key), "", &cancel)
            .await
            .unwrap(),
        "42"
    );
    let requests = server.requests.lock().unwrap();
    assert!(requests[0].starts_with("POST /v1/chat/completions"));
    for request in requests.iter() {
        let (_, body) = request.split_once("\r\n\r\n").unwrap();
        assert!(!body.contains("test-secret"));
        let _: Value = serde_json::from_str(body).unwrap();
        assert!(
            request
                .to_lowercase()
                .contains("authorization: bearer test-secret")
        );
    }
}

#[tokio::test]
async fn http_failures_hide_external_text_and_never_retry() {
    for status in [302, 401, 403, 429, 500] {
        let server = Server::response(status, "secret_sql_and_api_key".into(), Duration::ZERO);
        let provider = server.provider();
        let prepared = ai::prepare(&provider, &context(), &snapshot(Vec::new())).unwrap();
        let error = ai::client::complete(
            &provider,
            &prepared,
            None,
            "",
            &tokio_util::sync::CancellationToken::new(),
        )
        .await
        .unwrap_err();
        assert_eq!(error, ai::AiError::Status(status));
        assert!(!error.to_string().contains("secret_sql_and_api_key"));
        assert_eq!(
            server.requests.lock().unwrap().len(),
            1,
            "status {status}: {error}"
        );
    }
}

#[tokio::test]
async fn invalid_and_excessive_http_bodies_fail_safely() {
    for body in [
        "invalid secret JSON".to_owned(),
        "x".repeat(ai::client::RESPONSE_LIMIT + 1),
    ] {
        let server = Server::response(200, body, Duration::ZERO);
        let provider = server.provider();
        let prepared = ai::prepare(&provider, &context(), &snapshot(Vec::new())).unwrap();
        let error = ai::client::complete(
            &provider,
            &prepared,
            None,
            "",
            &tokio_util::sync::CancellationToken::new(),
        )
        .await
        .unwrap_err();
        assert!(matches!(
            error,
            ai::AiError::InvalidJson | ai::AiError::TooLarge
        ));
        assert!(!error.to_string().contains("secret JSON"));
    }
}

#[tokio::test]
async fn a_cancelled_http_request_does_not_produce_a_proposal() {
    let server = Server::new("42", Duration::ZERO);
    let provider = server.provider();
    let prepared = ai::prepare(&provider, &context(), &snapshot(Vec::new())).unwrap();
    let cancel = tokio_util::sync::CancellationToken::new();
    cancel.cancel();
    assert_eq!(
        ai::client::complete(&provider, &prepared, None, "", &cancel).await,
        Err(ai::AiError::Cancelled(ai::AiTask::Completion))
    );
}

#[test]
fn key_files_reject_invalid_content_and_support_rotating_symlinks() {
    let dir = crate::common::temp_dir!("ai-rotating-key");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("key");
    for bytes in [vec![], b"key\nother".to_vec(), vec![255], vec![b'x'; 65537]] {
        std::fs::write(&path, bytes).unwrap();
        assert!(ai::credentials::read_file(&path).is_err());
    }
    assert!(ai::credentials::read_file(&dir).is_err());
    #[cfg(unix)]
    {
        let first = dir.join("first");
        let second = dir.join("second");
        let link = dir.join("current");
        std::fs::write(&first, "first").unwrap();
        std::fs::write(&second, "second").unwrap();
        std::os::unix::fs::symlink(&first, &link).unwrap();
        assert_eq!(ai::credentials::read_file(&link).unwrap().expose(), "first");
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(&second, &link).unwrap();
        assert_eq!(
            ai::credentials::read_file(&link).unwrap().expose(),
            "second"
        );
    }
}

#[test]
fn api_vault_keys_use_an_isolated_service_and_endpoint_identity() {
    let store = keyring_core::mock::Store::new().unwrap();
    let vault = sqln::creds::SystemVault::with_store(store);
    let first = ai::credentials::account("global", "key-id", "https://example.com/v1");
    let second = ai::credentials::account("project:/other", "key-id", "https://example.com/v1");
    vault
        .write_api_key(&first, &sqln::connector::target::Secret::new("api-key"))
        .unwrap();
    assert_eq!(
        vault.read_api_key(&first).unwrap().unwrap().expose(),
        "api-key"
    );
    assert!(vault.read_api_key(&second).unwrap().is_none());
}

#[test]
fn consent_is_private_and_changes_with_project_endpoint_or_key_reference() {
    let root = crate::common::temp_dir!("ai-consent");
    let dest = ai::trust::Destination {
        project: Some(root.join("project")),
        connection: "connection-id".into(),
        endpoint: "https://example.com/v1".into(),
        credential: "key-reference".into(),
    };
    assert!(!ai::trust::approved(&root, &dest).unwrap());
    ai::trust::confirm(&root, dest.clone()).unwrap();
    assert!(ai::trust::approved(&root, &dest).unwrap());
    let mut changed = dest.clone();
    changed.endpoint = "https://other.example/v1".into();
    assert!(!ai::trust::approved(&root, &changed).unwrap());
    changed = dest.clone();
    changed.credential = "new-reference".into();
    assert!(!ai::trust::approved(&root, &changed).unwrap());
    changed = dest;
    changed.project = Some(root.join("moved"));
    assert!(!ai::trust::approved(&root, &changed).unwrap());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(root.join("ai-trust.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
}

/// A settings form for a project. `project_ai` is the AI block of the project;
/// `None` inherits the global block.
fn ai_settings(
    global_ai: Preferences,
    project_ai: Option<Preferences>,
) -> sqln::settings::SettingsForm {
    let global = sqln::store::config::Preferences {
        ai_completion: Some(global_ai),
        ..Default::default()
    };
    let project = sqln::store::config::Preferences {
        ai_completion: project_ai,
        ..Default::default()
    };
    sqln::settings::SettingsForm::new(global, Some(project))
}

#[test]
fn settings_keep_text_keys_as_text_and_allow_project_disable_with_inheritance() {
    let global = Preferences {
        enabled: Some(true),
        max_simultaneous: None,
        provider: Some(Provider::default()),
    };
    let local = Preferences {
        enabled: Some(false),
        max_simultaneous: None,
        provider: None,
    };
    let mut form = ai_settings(global, Some(local.clone()));
    // The simultaneous count writes its effective value, so the fields pin it.
    let mut expected = local;
    expected.max_simultaneous = Some(3);
    assert_eq!(form.ai_preferences().unwrap(), expected);
    form.focus_on(sqln::settings::Field::AiModel);
    form.on_key(key(KeyCode::Char('j')), false);
    form.on_key(key(KeyCode::Char('k')), false);
    assert!(
        !form.ai_inherit(),
        "Typing makes the provider block custom."
    );
    assert_eq!(form.ai_preferences().unwrap().provider.unwrap().model, "jk");
}

#[tokio::test]
async fn full_completion_urls_are_not_appended_twice() {
    for (configured, expected) in [
        ("", "/v1/chat/completions"),
        ("/chat/completions/", "/v1/chat/completions"),
    ] {
        let server = Server::new("name", Duration::ZERO);
        let mut provider = server.provider();
        provider.base_url = format!("{}{configured}", server.url);
        let prepared = ai::prepare(&provider, &context(), &snapshot(Vec::new())).unwrap();
        let key = sqln::connector::target::Secret::new("fixture-key");
        ai::client::complete(
            &provider,
            &prepared,
            Some(&key),
            "",
            &tokio_util::sync::CancellationToken::new(),
        )
        .await
        .unwrap();
        ai::client::test(
            &provider,
            Some(&key),
            &tokio_util::sync::CancellationToken::new(),
        )
        .await
        .unwrap();
        let requests = server.requests.lock().unwrap();
        assert!(
            requests[0].starts_with(&format!("POST {expected} HTTP/")),
            "The client must use the configured completion URL exactly."
        );
        assert!(
            requests[1].starts_with("GET /v1/models HTTP/"),
            "The connection test must use the API base, not the completion route."
        );
    }
}

#[test]
fn the_default_endpoint_and_full_urls_keep_one_chat_route() {
    // An empty endpoint uses the OpenRouter base.
    let mut provider = Provider {
        model: "fixture".into(),
        ..Provider::default()
    };
    assert_eq!(
        provider.completion_url().unwrap(),
        "https://openrouter.ai/api/v1/chat/completions"
    );
    assert_eq!(
        provider.models_url().unwrap(),
        "https://openrouter.ai/api/v1/models"
    );
    // A full completion URL keeps its identity and uses the chat route.
    provider.base_url = "https://example.com/v1/chat/completions/".into();
    let identity = provider.endpoint().unwrap();
    provider.credential = Credential::Vault {
        id: "fixture-reference".into(),
        endpoint: identity.clone(),
    };
    provider.validate().unwrap();
    assert_eq!(
        provider.completion_url().unwrap(),
        "https://example.com/v1/chat/completions"
    );
    assert_eq!(
        provider.endpoint().unwrap(),
        identity,
        "URL routing must not change saved credential identities."
    );
}

#[test]
fn pasting_provider_fields_creates_a_project_override() {
    let server = Server::new("name", Duration::ZERO);
    let global = Preferences {
        enabled: Some(true),
        max_simultaneous: None,
        provider: Some(Provider {
            model: String::new(),
            ..server.provider()
        }),
    };
    let mut form = ai_settings(global, None);
    assert!(form.ai_inherit());
    form.focus_on(sqln::settings::Field::AiModel);
    form.paste("deepseek-flash");
    assert!(
        !form.ai_inherit(),
        "Pasting must have the same override behavior as typing."
    );
    assert_eq!(
        form.ai_preferences().unwrap().provider.unwrap().model,
        "deepseek-flash"
    );
}

#[test]
fn removed_provider_values_are_refused() {
    for (file, part) in [
        (r#"{"kind":"deepseek","model":"m"}"#, "deepseek"),
        (r#"{"kind":"openrouter","model":"m"}"#, "openrouter"),
        (
            r#"{"kind":"compatible","model":"m","protocol":"chat"}"#,
            "protocol",
        ),
    ] {
        let error = serde_json::from_str::<Provider>(file).unwrap_err();
        assert!(error.to_string().contains(part), "{file}: {error}");
    }
}

#[test]
fn the_reasoning_effort_appears_in_the_body_only_when_it_is_on() {
    let server = Server::new("1", Duration::ZERO);
    let p = server.provider();
    let ctx = context();
    let prepared = ai::prepare(&p, &ctx, &snapshot(Vec::new())).unwrap();
    assert!(
        prepared.body.get("reasoning_effort").is_none(),
        "The default provider sends no reasoning field."
    );
    assert_eq!(prepared.body["max_completion_tokens"], p.max_output_tokens);
    assert!(
        prepared.body.get("max_tokens").is_none(),
        "The body uses the current completion field, not the deprecated one."
    );
    let mut p = p;
    p.reasoning_effort = ai::Reasoning::High;
    let prepared = ai::prepare(&p, &ctx, &snapshot(Vec::new())).unwrap();
    assert_eq!(prepared.body["reasoning_effort"], "high");
    p.reasoning_effort = ai::Reasoning::None;
    let prepared = ai::prepare(&p, &ctx, &snapshot(Vec::new())).unwrap();
    assert_eq!(prepared.body["reasoning_effort"], "none");
}

#[test]
fn the_reasoning_effort_of_old_files_stays_off_when_unknown() {
    let provider: Provider = serde_json::from_str(r#"{"kind":"compatible","model":"m"}"#).unwrap();
    assert_eq!(provider.reasoning_effort, ai::Reasoning::Off);
    let saved = serde_json::to_string(&provider).unwrap();
    assert!(!saved.contains("reasoning"), "Off stays out of the file.");
    let unknown: Provider =
        serde_json::from_str(r#"{"kind":"compatible","model":"m","reasoningEffort":"minimal"}"#)
            .unwrap();
    assert_eq!(unknown.reasoning_effort, ai::Reasoning::Off);
    let set: Provider =
        serde_json::from_str(r#"{"kind":"compatible","model":"m","reasoningEffort":"none"}"#)
            .unwrap();
    assert_eq!(set.reasoning_effort, ai::Reasoning::None);
    let set: Provider =
        serde_json::from_str(r#"{"kind":"compatible","model":"m","reasoningEffort":"high"}"#)
            .unwrap();
    assert_eq!(set.reasoning_effort, ai::Reasoning::High);
}

#[test]
fn cycling_the_reasoning_effort_makes_the_block_custom_and_saves_the_value() {
    let global = Preferences {
        enabled: Some(true),
        max_simultaneous: None,
        provider: Some(Provider {
            model: "test-model".into(),
            ..Provider::default()
        }),
    };
    let mut form = ai_settings(global, None);
    assert!(form.ai_inherit());
    form.focus_on(sqln::settings::Field::AiReasoning);
    form.on_key(key(KeyCode::Right), false);
    assert!(
        !form.ai_inherit(),
        "The reasoning effort belongs to the provider block."
    );
    assert_eq!(form.ai_reasoning(), 1);
    assert_eq!(
        form.ai_preferences()
            .unwrap()
            .provider
            .unwrap()
            .reasoning_effort,
        ai::Reasoning::None
    );
    form.on_key(key(KeyCode::Right), false);
    assert_eq!(
        form.ai_preferences()
            .unwrap()
            .provider
            .unwrap()
            .reasoning_effort,
        ai::Reasoning::Low
    );
    for _ in 0..2 {
        form.on_key(key(KeyCode::Right), false);
    }
    let provider = form.ai_preferences().unwrap().provider.unwrap();
    assert_eq!(provider.reasoning_effort, ai::Reasoning::High);
    let saved = serde_json::to_string(&provider).unwrap();
    assert!(saved.contains("reasoningEffort\":\"high\""));
    // Four back steps return to Disabled, and the file keeps no field.
    for _ in 0..4 {
        form.on_key(key(KeyCode::Left), false);
    }
    assert_eq!(form.ai_reasoning(), 0);
    let provider = form.ai_preferences().unwrap().provider.unwrap();
    let saved = serde_json::to_string(&provider).unwrap();
    assert!(!saved.contains("reasoning"));
}

#[test]
fn ai_errors_keep_their_messages() {
    use ai::{AiError, AiTask};
    let cases = [
        (
            AiError::Cancelled(AiTask::Completion),
            "AI completion cancelled.",
        ),
        (
            AiError::Cancelled(AiTask::Test),
            "AI connection test cancelled.",
        ),
        (
            AiError::Cancelled(AiTask::Explanation),
            "AI explanation cancelled.",
        ),
        (
            AiError::Status(402),
            "The API balance is insufficient (HTTP 402). Check the provider account balance.",
        ),
        (
            AiError::Status(301),
            "The API redirects this request. Configure the final endpoint explicitly.",
        ),
        (
            AiError::Memory,
            "AI metadata exceeds the memory budget. Limit the connection schemas or increase the budget.",
        ),
        (
            AiError::ContextLimit,
            "The selected SQL exceeds the context limit. Select less text or increase the context window.",
        ),
        (
            AiError::PartialCatalog,
            "The catalog is incomplete. Limit the schemas and refresh before using AI.",
        ),
        (
            AiError::Status(500),
            "The API refuses this request. Check the model, endpoint, and context limits.",
        ),
        (AiError::Setup("Choose a model.".into()), "Choose a model."),
    ];
    for (error, message) in cases {
        assert_eq!(error.to_string(), message);
        assert_eq!(String::from(error), message);
    }
}
