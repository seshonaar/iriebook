//! The single swappable edge between generation policy and any model endpoint.
//!
//! Everything that differs between OpenRouter, a local OpenAI-compatible server, or a
//! deterministic test double lives behind this trait. Generation policy depends on the
//! trait only: no HTTP, no vendor type, and no credentials cross it.

use crate::utilities::chapter_operations::{ReasoningEffort, TokenUsage};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::{
    fmt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// Cooperative cancellation shared with an adapter. Runtime-agnostic on purpose: an
/// adapter may poll it between chunks, and the manager polls it between batches.
#[derive(Debug, Clone, Default)]
pub struct CancellationSignal(Arc<AtomicBool>);

impl CancellationSignal {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// What an endpoint can actually do. Capability differences are declared, never guessed,
/// so unsupported behaviour stays explicit instead of silently degrading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderCapabilities {
    pub model_discovery: bool,
    pub structured_output: bool,
    pub cancellation: bool,
    pub usage_reporting: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageRole {
    System,
    User,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub role: MessageRole,
    pub content: String,
}

/// A transport-neutral request. Prompt assembly is policy and happens above this boundary;
/// adapters only render these messages into their own wire format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranslationRequest {
    /// The model configured on the active connection. Plan-time provenance names what
    /// produced a past output and never selects the model for a new provider call.
    pub model: String,
    pub messages: Vec<Message>,
    pub reserved_output_tokens: u32,
    /// The plan's reasoning allowance, not the connection's current one: a resume must use the
    /// number the plan reserved against.
    pub reasoning_effort: Option<ReasoningEffort>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishReason {
    Complete,
    Truncated,
    Filtered,
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranslationResponse {
    pub text: String,
    pub usage: Option<TokenUsage>,
    pub finish: FinishReason,
}

/// A model an endpoint advertises. `context_window` is what the endpoint claims; the
/// budgeting engine still reserves output and headroom rather than trusting it as capacity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelDescriptor {
    pub id: String,
    pub context_window: Option<u32>,
    /// `None` means the endpoint did not say. The adapter must not assert a capability it
    /// was not told about.
    pub supports_structured_output: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderErrorKind {
    Unauthorized,
    RateLimited,
    Timeout,
    Transport,
    InvalidResponse,
    Cancelled,
    Unsupported,
    Unknown,
}

/// Safe failure detail. Never carries credentials, headers, or raw request bodies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderError {
    pub kind: ProviderErrorKind,
    pub detail: String,
}

impl ProviderError {
    pub fn new(kind: ProviderErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    pub fn unsupported(detail: impl Into<String>) -> Self {
        Self::new(ProviderErrorKind::Unsupported, detail)
    }
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.detail)
    }
}

impl std::error::Error for ProviderError {}

#[async_trait]
pub trait TranslationProvider: Send + Sync {
    /// Stable, safe label recorded as provenance. Never an endpoint URL.
    fn provider_name(&self) -> &'static str;

    /// The model this adapter was configured to call. Dispatch uses this active
    /// connection setting rather than a plan's recorded provenance.
    fn model(&self) -> &str;

    fn capabilities(&self) -> ProviderCapabilities;

    /// Discovery is optional; an endpoint without it must say so rather than return an
    /// empty list that looks like "no models".
    async fn list_models(&self) -> Result<Vec<ModelDescriptor>, ProviderError>;

    async fn translate(
        &self,
        request: TranslationRequest,
        cancellation: CancellationSignal,
    ) -> Result<TranslationResponse, ProviderError>;
}
