//! HTTP adapters behind the provider boundary.
//!
//! An adapter **receives** its configuration; it never reads the connection store, the
//! keyring, or any file. Capabilities are declared in that configuration rather than
//! discovered by expensive failure, so an endpoint that cannot do something says so before a
//! billable request is made.

use crate::resource_access::translation_provider::{
    CancellationSignal, FinishReason, ModelDescriptor, ProviderCapabilities, ProviderError,
    ProviderErrorKind, TranslationProvider, TranslationRequest, TranslationResponse,
};
use crate::utilities::translation_operations::TokenUsage;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OpenRouter,
    OpenAiCompatible,
    /// Offline, deterministic, no network: used to exercise the pipeline without cost.
    Deterministic,
}

impl ProviderKind {
    /// Declared defaults. A connection record may override them, because compatible servers
    /// genuinely differ; what must not happen is probing by making a failing request.
    pub fn default_capabilities(self) -> ProviderCapabilities {
        match self {
            Self::OpenRouter => ProviderCapabilities {
                model_discovery: true,
                structured_output: true,
                cancellation: true,
                usage_reporting: true,
            },
            Self::OpenAiCompatible => ProviderCapabilities {
                model_discovery: true,
                structured_output: false,
                cancellation: true,
                usage_reporting: true,
            },
            Self::Deterministic => ProviderCapabilities {
                model_discovery: true,
                structured_output: false,
                cancellation: true,
                usage_reporting: false,
            },
        }
    }

    /// Whether this kind cannot work without a stored secret. Kept in the taxonomy so the
    /// facade carries no vendor special-casing when a second authenticated kind appears.
    pub fn requires_credential(self) -> bool {
        matches!(self, Self::OpenRouter)
    }

    /// Default endpoint for the kind, so a user only supplies an alternative when needed.
    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::OpenRouter => "https://openrouter.ai/api/v1",
            Self::OpenAiCompatible => "http://localhost:1234/v1",
            Self::Deterministic => "",
        }
    }
}

/// Everything an adapter needs, resolved by the connection facade above it.
#[derive(Clone, PartialEq, Eq)]
pub struct ProviderConfig {
    pub kind: ProviderKind,
    pub base_url: String,
    pub model: String,
    /// Present only for endpoints that require it; never logged or persisted by the adapter.
    pub credential: Option<String>,
    pub capabilities: ProviderCapabilities,
}

impl std::fmt::Debug for ProviderConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // A raw credential must never appear in a log line, a panic message or a trace.
        f.debug_struct("ProviderConfig")
            .field("kind", &self.kind)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field(
                "credential",
                &self.credential.as_ref().map(|_| "<redacted>"),
            )
            .field("capabilities", &self.capabilities)
            .finish()
    }
}

impl ProviderConfig {
    pub fn validate(&self) -> Result<(), ProviderError> {
        if self.model.trim().is_empty() {
            return Err(ProviderError::new(
                ProviderErrorKind::Unsupported,
                "A connection needs a model",
            ));
        }
        if self.kind != ProviderKind::Deterministic
            && !(self.base_url.starts_with("http://") || self.base_url.starts_with("https://"))
        {
            return Err(ProviderError::new(
                ProviderErrorKind::Unsupported,
                "A connection endpoint must be an http(s) URL",
            ));
        }
        Ok(())
    }
}

/// OpenAI-compatible chat payload. Shared by both remote kinds, because the wire shape is what
/// "compatible" means.
pub fn chat_request_body(request: &TranslationRequest) -> Value {
    serde_json::json!({
        "model": request.model,
        "messages": request.messages.iter().map(|message| serde_json::json!({
            "role": match message.role {
                crate::resource_access::translation_provider::MessageRole::System => "system",
                crate::resource_access::translation_provider::MessageRole::User => "user",
            },
            "content": message.content,
        })).collect::<Vec<_>>(),
        "max_tokens": request.reserved_output_tokens,
        "temperature": 0,
    })
}

pub fn parse_chat_response(bytes: &[u8]) -> Result<TranslationResponse, ProviderError> {
    let value: Value = serde_json::from_slice(bytes).map_err(|error| {
        ProviderError::new(
            ProviderErrorKind::InvalidResponse,
            format!("Response was not JSON: {error}"),
        )
    })?;
    let choice = value
        .get("choices")
        .and_then(|choices| choices.get(0))
        .ok_or_else(|| {
            ProviderError::new(
                ProviderErrorKind::InvalidResponse,
                "Response contained no choices",
            )
        })?;
    let text = choice
        .get("message")
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str)
        .ok_or_else(|| {
            ProviderError::new(
                ProviderErrorKind::InvalidResponse,
                "Response contained no message content",
            )
        })?;
    let finish = match choice.get("finish_reason").and_then(Value::as_str) {
        Some("stop") | None => FinishReason::Complete,
        Some("length") => FinishReason::Truncated,
        Some("content_filter") => FinishReason::Filtered,
        Some(other) => FinishReason::Unknown(other.to_string()),
    };
    let usage = value.get("usage").map(|usage| TokenUsage {
        input_tokens: usage
            .get("prompt_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32,
        output_tokens: usage
            .get("completion_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32,
    });
    Ok(TranslationResponse {
        text: text.to_string(),
        usage,
        finish,
    })
}

pub fn parse_model_list(bytes: &[u8]) -> Result<Vec<ModelDescriptor>, ProviderError> {
    let value: Value = serde_json::from_slice(bytes).map_err(|error| {
        ProviderError::new(
            ProviderErrorKind::InvalidResponse,
            format!("Model list was not JSON: {error}"),
        )
    })?;
    let Some(entries) = value.get("data").and_then(Value::as_array) else {
        return Err(ProviderError::new(
            ProviderErrorKind::InvalidResponse,
            "Model list contained no data array",
        ));
    };
    Ok(entries
        .iter()
        .filter_map(|entry| {
            let id = entry.get("id").and_then(Value::as_str)?.to_string();
            let context_window = entry
                .get("context_length")
                .or_else(|| entry.get("context_window"))
                .and_then(Value::as_u64)
                .and_then(|value| u32::try_from(value).ok());
            Some(ModelDescriptor {
                id,
                context_window,
                supports_structured_output: entry
                    .get("supports_structured_output")
                    .and_then(Value::as_bool),
            })
        })
        .collect())
}

pub struct HttpProvider {
    config: ProviderConfig,
    client: reqwest::Client,
}

impl HttpProvider {
    pub fn new(config: ProviderConfig) -> Result<Self, ProviderError> {
        if config.kind == ProviderKind::Deterministic {
            return Err(ProviderError::unsupported(
                "The deterministic kind has no HTTP adapter; build it through the provider factory",
            ));
        }
        config.validate()?;
        Ok(Self {
            config,
            client: reqwest::Client::new(),
        })
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.config.base_url.trim_end_matches('/'), path)
    }

    fn authorized(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.config.credential {
            Some(credential) => request.bearer_auth(credential),
            None => request,
        }
    }
}

/// Diagnosis without foreign text: this detail is written into a durable operation record,
/// which is committed, so the endpoint's response body must not enter a book's history.
fn map_status(status: reqwest::StatusCode) -> ProviderError {
    let kind = match status.as_u16() {
        401 | 403 => ProviderErrorKind::Unauthorized,
        429 => ProviderErrorKind::RateLimited,
        408 | 504 => ProviderErrorKind::Timeout,
        _ => ProviderErrorKind::Transport,
    };
    ProviderError::new(kind, format!("Endpoint returned HTTP {}", status.as_u16()))
}

fn map_transport(error: reqwest::Error) -> ProviderError {
    if error.is_timeout() {
        ProviderError::new(ProviderErrorKind::Timeout, error.to_string())
    } else {
        ProviderError::new(ProviderErrorKind::Transport, error.to_string())
    }
}

/// Cooperative cancellation: the request is raced against a poll of the shared signal, so a
/// cancelled adapter stops waiting even if the endpoint ignores disconnection.
async fn cancelled(signal: &CancellationSignal) -> ProviderError {
    loop {
        if signal.is_cancelled() {
            return ProviderError::new(ProviderErrorKind::Cancelled, "Cancelled by request");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[async_trait]
impl TranslationProvider for HttpProvider {
    fn provider_name(&self) -> &'static str {
        match self.config.kind {
            ProviderKind::OpenRouter => "openrouter",
            ProviderKind::OpenAiCompatible => "openai_compatible",
            ProviderKind::Deterministic => "deterministic",
        }
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.config.capabilities
    }

    async fn list_models(&self) -> Result<Vec<ModelDescriptor>, ProviderError> {
        if !self.config.capabilities.model_discovery {
            return Err(ProviderError::unsupported(
                "This connection declares no model discovery",
            ));
        }
        let response = self
            .authorized(self.client.get(self.url("/models")))
            .send()
            .await
            .map_err(map_transport)?;
        let status = response.status();
        let bytes = response.bytes().await.map_err(map_transport)?;
        if !status.is_success() {
            return Err(map_status(status));
        }
        parse_model_list(&bytes)
    }

    async fn translate(
        &self,
        request: TranslationRequest,
        cancellation: CancellationSignal,
    ) -> Result<TranslationResponse, ProviderError> {
        if cancellation.is_cancelled() {
            return Err(ProviderError::new(
                ProviderErrorKind::Cancelled,
                "Cancelled before dispatch",
            ));
        }
        let body = chat_request_body(&request);
        let send = self
            .authorized(self.client.post(self.url("/chat/completions")))
            .json(&body)
            .send();
        let response = if self.config.capabilities.cancellation {
            tokio::select! {
                response = send => response.map_err(map_transport)?,
                error = cancelled(&cancellation) => return Err(error),
            }
        } else {
            send.await.map_err(map_transport)?
        };
        let status = response.status();
        let bytes = response.bytes().await.map_err(map_transport)?;
        if !status.is_success() {
            return Err(map_status(status));
        }
        parse_chat_response(&bytes)
    }
}

/// Offline provider: deterministic echo, no network, no cost. It exists so the whole pipeline
/// can be exercised without credentials, and it is clearly not a translator.
pub struct DeterministicProvider {
    capabilities: ProviderCapabilities,
}

impl Default for DeterministicProvider {
    fn default() -> Self {
        Self {
            capabilities: ProviderKind::Deterministic.default_capabilities(),
        }
    }
}

impl DeterministicProvider {
    pub fn new(capabilities: ProviderCapabilities) -> Self {
        Self { capabilities }
    }
}

#[async_trait]
impl TranslationProvider for DeterministicProvider {
    fn provider_name(&self) -> &'static str {
        "deterministic"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.capabilities
    }

    async fn list_models(&self) -> Result<Vec<ModelDescriptor>, ProviderError> {
        Ok(vec![ModelDescriptor {
            id: "deterministic/echo".into(),
            context_window: Some(8192),
            // Our own provider genuinely does not do structured output.
            supports_structured_output: Some(false),
        }])
    }

    async fn translate(
        &self,
        request: TranslationRequest,
        cancellation: CancellationSignal,
    ) -> Result<TranslationResponse, ProviderError> {
        if cancellation.is_cancelled() {
            return Err(ProviderError::new(
                ProviderErrorKind::Cancelled,
                "Cancelled before dispatch",
            ));
        }
        let echoed = request
            .messages
            .iter()
            .rev()
            .find(|message| {
                message.role == crate::resource_access::translation_provider::MessageRole::User
            })
            .map(|message| message.content.clone())
            .unwrap_or_default();
        Ok(TranslationResponse {
            text: echoed,
            usage: None,
            finish: FinishReason::Complete,
        })
    }
}

/// The single home for choosing an adapter. Without this, the choice would appear as a
/// `match kind` in ui-common, putting provider volatility above the boundary.
pub fn build(config: ProviderConfig) -> Result<Box<dyn TranslationProvider>, ProviderError> {
    match config.kind {
        ProviderKind::Deterministic => {
            Ok(Box::new(DeterministicProvider::new(config.capabilities)))
        }
        ProviderKind::OpenRouter | ProviderKind::OpenAiCompatible => {
            Ok(Box::new(HttpProvider::new(config)?))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource_access::translation_provider::{Message, MessageRole};

    fn request() -> TranslationRequest {
        TranslationRequest {
            model: "example/model".into(),
            messages: vec![Message {
                role: MessageRole::User,
                content: "<<<PASSAGE 1>>>\nText\n<<<END PASSAGE 1>>>\n".into(),
            }],
            reserved_output_tokens: 400,
        }
    }

    #[test]
    fn capabilities_come_from_the_declaration_not_from_probing() {
        assert!(
            ProviderKind::OpenRouter
                .default_capabilities()
                .model_discovery
        );
        assert!(
            !ProviderKind::OpenAiCompatible
                .default_capabilities()
                .structured_output
        );
        assert!(
            !ProviderKind::Deterministic
                .default_capabilities()
                .usage_reporting
        );
    }

    #[test]
    fn the_chat_payload_is_openai_compatible() {
        let body = chat_request_body(&request());
        assert_eq!(body["model"], "example/model");
        assert_eq!(body["max_tokens"], 400);
        assert_eq!(body["temperature"], 0);
        assert_eq!(body["messages"][0]["role"], "user");
        assert!(
            body["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("PASSAGE 1")
        );
    }

    #[test]
    fn a_response_becomes_text_usage_and_finish_reason() {
        let bytes = br#"{"choices":[{"message":{"content":"Tradus."},"finish_reason":"length"}],
                        "usage":{"prompt_tokens":12,"completion_tokens":3}}"#;
        let response = parse_chat_response(bytes).unwrap();
        assert_eq!(response.text, "Tradus.");
        assert_eq!(response.finish, FinishReason::Truncated);
        assert_eq!(response.usage.unwrap().output_tokens, 3);
    }

    #[test]
    fn an_unusable_response_is_an_invalid_response_not_empty_text() {
        let error = parse_chat_response(br#"{"nope":true}"#).unwrap_err();
        assert_eq!(error.kind, ProviderErrorKind::InvalidResponse);
        let error = parse_chat_response(b"not json").unwrap_err();
        assert_eq!(error.kind, ProviderErrorKind::InvalidResponse);
    }

    #[test]
    fn model_lists_carry_context_windows_when_the_endpoint_reports_them() {
        let bytes = br#"{"data":[{"id":"a","context_length":128000},{"id":"b"}]}"#;
        let models = parse_model_list(bytes).unwrap();
        assert_eq!(models[0].context_window, Some(128000));
        assert_eq!(models[1].context_window, None);
    }

    #[tokio::test]
    async fn a_declared_capability_gap_fails_before_any_request_is_made() {
        let config = ProviderConfig {
            kind: ProviderKind::OpenAiCompatible,
            base_url: "http://127.0.0.1:1/v1".into(),
            model: "local".into(),
            credential: None,
            capabilities: ProviderCapabilities {
                model_discovery: false,
                structured_output: false,
                cancellation: false,
                usage_reporting: false,
            },
        };
        let provider = HttpProvider::new(config).unwrap();
        // Port 1 is never listening: this proves the capability check precedes any request.
        let error = provider.list_models().await.unwrap_err();
        assert_eq!(error.kind, ProviderErrorKind::Unsupported);
    }

    #[test]
    fn the_factory_is_the_only_place_that_chooses_an_adapter() {
        let deterministic = ProviderConfig {
            kind: ProviderKind::Deterministic,
            base_url: String::new(),
            model: "deterministic/echo".into(),
            credential: None,
            capabilities: ProviderKind::Deterministic.default_capabilities(),
        };
        let provider = build(deterministic.clone()).unwrap();
        assert_eq!(provider.provider_name(), "deterministic");
        // The HTTP adapter refuses the deterministic kind rather than silently accepting it.
        assert!(HttpProvider::new(deterministic).is_err());

        let remote = ProviderConfig {
            kind: ProviderKind::OpenRouter,
            base_url: "https://openrouter.ai/api/v1".into(),
            model: "example/model".into(),
            credential: Some("secret".into()),
            capabilities: ProviderKind::OpenRouter.default_capabilities(),
        };
        let provider = build(remote).unwrap();
        assert_eq!(provider.provider_name(), "openrouter");
    }

    #[test]
    fn a_redacted_debug_never_prints_the_credential() {
        let config = ProviderConfig {
            kind: ProviderKind::OpenRouter,
            base_url: "https://openrouter.ai/api/v1".into(),
            model: "example/model".into(),
            credential: Some("sk-live-secret".into()),
            capabilities: ProviderKind::OpenRouter.default_capabilities(),
        };
        let rendered = format!("{config:?}");
        assert!(!rendered.contains("sk-live-secret"), "{rendered}");
        assert!(rendered.contains("redacted"), "{rendered}");
    }

    #[test]
    fn an_unreported_structured_output_capability_stays_unknown() {
        let bytes = br#"{"data":[{"id":"a"}]}"#;
        let models = parse_model_list(bytes).unwrap();
        assert_eq!(models[0].supports_structured_output, None);
    }

    #[test]
    fn a_configuration_without_a_model_or_endpoint_is_rejected_before_any_request() {
        let mut config = ProviderConfig {
            kind: ProviderKind::OpenAiCompatible,
            base_url: "http://localhost:1234/v1".into(),
            model: "local".into(),
            credential: None,
            capabilities: ProviderKind::OpenAiCompatible.default_capabilities(),
        };
        assert!(HttpProvider::new(config.clone()).is_ok());
        config.base_url = "localhost:1234".into();
        assert!(HttpProvider::new(config.clone()).is_err());
        config.base_url = "http://localhost:1234/v1".into();
        config.model = "  ".into();
        assert!(HttpProvider::new(config).is_err());
    }
}
