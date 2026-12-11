//! Bounded HTTP calls. External response bodies never enter error messages.
use super::error::{AiError, AiTask};
use super::{Prepared, Provider};
use crate::connector::target::Secret;
use serde_json::Value;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub const RESPONSE_LIMIT: usize = 1024 * 1024;

fn client(provider: &Provider) -> Result<reqwest::Client, AiError> {
    let mut roots = rustls::RootCertStore::empty();
    roots.add_parsable_certificates(crate::connector::tls::system_roots().iter().cloned());
    let tls = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|_| AiError::Tls)?
    .with_root_certificates(roots)
    .with_no_client_auth();
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(provider.timeout_seconds))
        .build()
        .map_err(|_| AiError::Client)
}
fn request_error(error: reqwest::Error) -> AiError {
    if error.is_timeout() {
        AiError::Timeout
    } else {
        AiError::Unreachable
    }
}
async fn receive(mut response: reqwest::Response) -> Result<Vec<u8>, AiError> {
    if !response.status().is_success() {
        return Err(AiError::Status(response.status().as_u16()));
    }
    if response
        .content_length()
        .is_some_and(|n| n > RESPONSE_LIMIT as u64)
    {
        return Err(AiError::TooLarge);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(request_error)? {
        if bytes.len() + chunk.len() > RESPONSE_LIMIT {
            return Err(AiError::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// Sends a bounded chat request. Both completion and explanation use this transport.
async fn answer(
    provider: &Provider,
    prepared: &Prepared,
    key: Option<&Secret>,
) -> Result<(String, Option<String>), AiError> {
    let mut request = client(provider)?
        .post(provider.completion_url()?)
        .json(&prepared.body);
    if let Some(key) = key {
        request = request.bearer_auth(key.expose());
    }
    let bytes = receive(request.send().await.map_err(request_error)?).await?;
    let json: Value = serde_json::from_slice(&bytes).map_err(|_| AiError::InvalidJson)?;
    let choice = json
        .get("choices")
        .and_then(|choices| choices.get(0))
        .ok_or(AiError::NoChoice)?;
    let text = choice
        .get("message")
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str)
        .ok_or(AiError::NoText)?;
    let reason = choice.get("finish_reason").and_then(Value::as_str);
    Ok((text.to_owned(), reason.map(str::to_owned)))
}

pub async fn complete(
    provider: &Provider,
    prepared: &Prepared,
    key: Option<&Secret>,
    original: &str,
    cancel: &CancellationToken,
) -> Result<String, AiError> {
    let operation = async {
        let (text, reason) = answer(provider, prepared, key).await?;
        super::replacement(&text, reason.as_deref(), original)
    };
    tokio::select! { result = operation => result, () = cancel.cancelled() => Err(AiError::Cancelled(AiTask::Completion)) }
}

pub async fn test(
    provider: &Provider,
    key: Option<&Secret>,
    cancel: &CancellationToken,
) -> Result<(), AiError> {
    let operation = async {
        let mut request = client(provider)?.get(provider.models_url()?);
        if let Some(key) = key {
            request = request.bearer_auth(key.expose());
        }
        let _ = receive(request.send().await.map_err(request_error)?).await?;
        Ok(())
    };
    tokio::select! { result = operation => result, () = cancel.cancelled() => Err(AiError::Cancelled(AiTask::Test)) }
}

/// Sends one chat question. The caller shows the answer in a window, never in the editor.
pub async fn ask(
    provider: &Provider,
    prepared: &Prepared,
    key: Option<&Secret>,
    cancel: &CancellationToken,
) -> Result<String, AiError> {
    let operation = async {
        let (text, reason) = answer(provider, prepared, key).await?;
        if reason.as_deref() != Some("stop") {
            return Err(AiError::Incomplete);
        }
        if text.trim().is_empty() {
            return Err(AiError::Empty);
        }
        Ok(text)
    };
    tokio::select! { result = operation => result, () = cancel.cancelled() => Err(AiError::Cancelled(AiTask::Explanation)) }
}
