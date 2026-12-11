//! The reasons that an AI call fails. The text of each one never holds an external body.

use std::fmt;

/// The AI call that a cancel stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiTask {
    Completion,
    Test,
    Explanation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AiError {
    Cancelled(AiTask),
    /// The TLS configuration or the HTTP client cannot start.
    Tls,
    Client,
    Timeout,
    Unreachable,
    /// The endpoint answered with a status that is not a success.
    Status(u16),
    TooLarge,
    InvalidJson,
    NoChoice,
    NoText,
    /// The explanation stopped before its end.
    Incomplete,
    Empty,
    OutputLimit,
    Unfinished,
    NoSql,
    Unchanged,
    /// The metadata of the AI exceeds its share of the memory budget.
    Memory,
    /// The selected SQL alone exceeds the context window.
    ContextLimit,
    /// The serialized SQL context exceeds the context window.
    SerializedLimit,
    /// The explanation request exceeds the context window.
    ExplanationLimit,
    /// The catalog holds a partial schema, so the metadata would mislead the model.
    PartialCatalog,
    /// The request cannot be encoded. The text names the part.
    Encode(&'static str),
    /// A setting or a check before the call refused it. The text tells why.
    Setup(String),
}

impl fmt::Display for AiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::Cancelled(AiTask::Completion) => "AI completion cancelled.",
            Self::Cancelled(AiTask::Test) => "AI connection test cancelled.",
            Self::Cancelled(AiTask::Explanation) => "AI explanation cancelled.",
            Self::Tls => "Cannot configure API TLS. Check the system TLS configuration.",
            Self::Client => "Cannot create the API client. Check the system TLS configuration.",
            Self::Timeout => "The AI time limit ended. Try again or increase the timeout.",
            Self::Unreachable => {
                "Cannot contact the AI endpoint. Check the endpoint, network, and TLS certificates."
            }
            Self::Status(401 | 403) => {
                "The API refuses this key. Check the credential and model access."
            }
            Self::Status(402) => {
                "The API balance is insufficient (HTTP 402). Check the provider account balance."
            }
            Self::Status(404) => "The API route is not found (HTTP 404). Check the endpoint.",
            Self::Status(429) => "The API limit is reached. Wait before trying again.",
            Self::Status(300..=399) => {
                "The API redirects this request. Configure the final endpoint explicitly."
            }
            Self::Status(_) => {
                "The API refuses this request. Check the model, endpoint, and context limits."
            }
            Self::TooLarge => "The API response exceeds 1 MiB. Use a smaller output limit.",
            Self::InvalidJson => "The API returns invalid JSON. Check its protocol.",
            Self::NoChoice => "The API returns no choice. Check the model and protocol.",
            Self::NoText => "The API returns no answer text. Choose a chat model.",
            Self::Incomplete => {
                "The AI answer is incomplete. Increase Output tokens or try another model."
            }
            Self::Empty => "The API returns an empty answer. Choose a chat model.",
            Self::OutputLimit => {
                "The model reached the output limit. Increase the output limit or select a smaller interval."
            }
            Self::Unfinished => "The model did not finish the proposal. Try another model.",
            Self::NoSql => "The model returned no SQL. Add SQL context or a comment and try again.",
            Self::Unchanged => "The model returned the original text. No change is necessary.",
            Self::Memory => {
                "AI metadata exceeds the memory budget. Limit the connection schemas or increase the budget."
            }
            Self::ContextLimit => {
                "The selected SQL exceeds the context limit. Select less text or increase the context window."
            }
            Self::SerializedLimit => {
                "The serialized SQL context exceeds the limit. Select less text or increase the context window."
            }
            Self::ExplanationLimit => {
                "The explanation exceeds the context limit. Increase Context tokens in Settings > Autocomplete."
            }
            Self::PartialCatalog => {
                "The catalog is incomplete. Limit the schemas and refresh before using AI."
            }
            Self::Encode(text) => text,
            Self::Setup(text) => text,
        };
        f.write_str(message)
    }
}

impl std::error::Error for AiError {}

impl From<String> for AiError {
    fn from(text: String) -> Self {
        Self::Setup(text)
    }
}

impl From<AiError> for String {
    fn from(error: AiError) -> Self {
        error.to_string()
    }
}
