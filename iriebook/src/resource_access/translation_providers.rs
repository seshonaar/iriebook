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
use crate::utilities::chapter_operations::ReasoningEffort;
use crate::utilities::chapter_operations::TokenUsage;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OpenRouter,
    /// OpenCode Go: OpenAI-compatible chat completions plus two routing requirements of its
    /// own — a stable session header and a client user agent. Its own kind, because neither is
    /// something a generic compatible endpoint could be told to expect.
    OpenCodeGo,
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
            Self::OpenCodeGo => ProviderCapabilities {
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
        matches!(self, Self::OpenRouter | Self::OpenCodeGo)
    }

    /// The header this vendor carries its session identity in, when it needs one. The NAME is a
    /// static fact about the vendor's API; the VALUE is instance state the adapter mints once.
    pub fn session_header(self) -> Option<&'static str> {
        match self {
            Self::OpenCodeGo => Some("x-opencode-session"),
            _ => None,
        }
    }

    /// Derived, not a second fact: a kind needs an identity exactly when it names a header.
    pub fn requires_session_identity(self) -> bool {
        self.session_header().is_some()
    }

    /// A model this kind usually works with, so a first connection is usable without research.
    /// Declared here because it is the vendor's own vocabulary; a connection may always override.
    pub fn default_model(self) -> Option<&'static str> {
        match self {
            Self::OpenRouter => Some("~deepseek/deepseek-flash-latest"),
            Self::OpenCodeGo => Some("deepseek-v4.1-flash"),
            Self::Deterministic => Some("deterministic/echo"),
            Self::OpenAiCompatible => None,
        }
    }

    /// Where this kind serves its model list, given the connection's base URL. Go publishes it
    /// beside the chat namespace rather than inside it, so the taxonomy answers instead of the
    /// adapter guessing at string shapes.
    pub fn models_url(self, base_url: &str) -> String {
        let base = base_url.trim_end_matches('/');
        match self {
            Self::OpenCodeGo => match base.strip_suffix("/openai/v1") {
                Some(root) => format!("{root}/v1/models"),
                None => format!("{base}/models"),
            },
            _ => format!("{base}/models"),
        }
    }

    /// Default endpoint for the kind, so a user only supplies an alternative when needed.
    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::OpenRouter => "https://openrouter.ai/api/v1",
            Self::OpenCodeGo => "https://opencode.ai/inference/go/openai/v1",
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
    /// The window this machine's connection declares for the model, if it knows one. The
    /// adapter ignores it; planning consumes it so a budget is asked for rather than assumed.
    pub context_window: Option<u32>,
    /// The connection's declared effort. It seeds new plans; a run uses the plan's recorded
    /// value so a resumed attempt stays self-consistent.
    pub reasoning_effort: Option<ReasoningEffort>,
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
            .field("context_window", &self.context_window)
            .field("reasoning_effort", &self.reasoning_effort)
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
/// `reasoning_effort` is sent only when the connection declares one. Leaving it unset means the
/// endpoint's own default, which for a reasoning model can consume the entire output reservation
/// before writing a single translated word.
pub fn chat_request_body(request: &TranslationRequest) -> Value {
    let mut body = serde_json::json!({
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
    });
    if let Some(effort) = request.reasoning_effort {
        body["reasoning_effort"] = Value::String(effort.as_str().into());
    }
    body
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
                .or_else(|| entry.get("limit").and_then(|limit| limit.get("context")))
                .and_then(Value::as_u64)
                .and_then(|value| u32::try_from(value).ok());
            Some(ModelDescriptor {
                id,
                context_window,
                supports_structured_output: entry
                    .get("supports_structured_output")
                    .and_then(Value::as_bool)
                    .or_else(|| {
                        entry
                            .get("capabilities")
                            .and_then(|capabilities| capabilities.get("structured_output"))
                            .and_then(Value::as_bool)
                    }),
            })
        })
        .collect())
}

pub struct HttpProvider {
    config: ProviderConfig,
    client: reqwest::Client,
    /// Headers every request carries regardless of vendor. Kept as data so a test can assert
    /// them without a network.
    headers: reqwest::header::HeaderMap,
    /// This adapter's session identity: the header name the kind declares, and the value minted
    /// exactly once here. One instance is one run, so the pair is never recomputed.
    ///
    /// Today it buys routing and prompt-cache affinity only. If a vendor ever ties
    /// deduplication or billing to it, it stops being instance state and becomes a durable fact
    /// of the attempt, belonging in the operation record beside the dispatch digest — not here.
    session: Option<(reqwest::header::HeaderName, String)>,
}

/// Identify the client rather than the HTTP library, as endpoints that route on traffic shape
/// ask for. Product-wide, so it is a constant rather than something the taxonomy varies.
pub const USER_AGENT: &str = concat!("IrieBook/", env!("CARGO_PKG_VERSION"));

impl HttpProvider {
    pub fn new(config: ProviderConfig) -> Result<Self, ProviderError> {
        if config.kind == ProviderKind::Deterministic {
            return Err(ProviderError::unsupported(
                "The deterministic kind has no HTTP adapter; build it through the provider factory",
            ));
        }
        config.validate()?;
        let session = config.kind.session_header().map(|name| {
            (
                reqwest::header::HeaderName::from_static(name),
                uuid::Uuid::new_v4().to_string(),
            )
        });
        Ok(Self {
            config,
            client: reqwest::Client::new(),
            headers: static_headers(),
            session,
        })
    }

    /// Headers every request carries, independent of vendor.
    pub fn headers(&self) -> &reqwest::header::HeaderMap {
        &self.headers
    }

    /// This run's session identity, if the vendor requires one.
    pub fn session_identity(&self) -> Option<&str> {
        self.session.as_ref().map(|(_, identity)| identity.as_str())
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.config.base_url.trim_end_matches('/'), path)
    }

    fn authorized(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let request = request.headers(self.headers.clone());
        let request = match &self.session {
            Some((name, identity)) => request.header(name.clone(), identity),
            None => request,
        };
        match &self.config.credential {
            Some(credential) => request.bearer_auth(credential),
            None => request,
        }
    }
}

fn static_headers() -> reqwest::header::HeaderMap {
    use reqwest::header::{HeaderMap, HeaderValue, USER_AGENT as USER_AGENT_HEADER};
    let mut headers = HeaderMap::new();
    if let Ok(value) = HeaderValue::from_str(USER_AGENT) {
        headers.insert(USER_AGENT_HEADER, value);
    }
    headers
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
            ProviderKind::OpenCodeGo => "opencode_go",
            ProviderKind::OpenAiCompatible => "openai_compatible",
            ProviderKind::Deterministic => "deterministic",
        }
    }

    fn model(&self) -> &str {
        &self.config.model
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
            .authorized(
                self.client
                    .get(self.config.kind.models_url(&self.config.base_url)),
            )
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
    model: String,
    capabilities: ProviderCapabilities,
    #[cfg(feature = "e2e-mocks")]
    behaviour: DeterministicBehaviour,
    #[cfg(feature = "e2e-mocks")]
    calls: std::sync::atomic::AtomicU32,
}

/// What the offline provider does on a given call.
///
/// `Echo` is the product: an offline translator that answers deterministically. Everything else
/// is a scenario for acceptance, so it is compiled only into the `e2e-mocks` build. A shipped
/// binary can therefore only answer, and its model list cannot advertise fault injection.
#[cfg(feature = "e2e-mocks")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeterministicBehaviour {
    Echo,
    /// Return a provider failure on the Nth call (1-based).
    FailOn(u32),
    /// Return text that cannot be attributed to passages on the Nth call (1-based).
    MalformedOn(u32),
    /// Answer correctly, but slowly enough for a human or a test to stop mid-run.
    Slow,
}

#[cfg(feature = "e2e-mocks")]
impl DeterministicBehaviour {
    fn for_model(model: &str) -> Self {
        if let Some(scenario) = match model {
            "deterministic/fail-batch-2" => Some(Self::FailOn(2)),
            "deterministic/malformed-batch-1" => Some(Self::MalformedOn(1)),
            "deterministic/slow" => Some(Self::Slow),
            _ => None,
        } {
            return scenario;
        }
        let _ = model;
        Self::Echo
    }
}

/// How long one slow call takes. Long enough to act on, short enough that a run finishes.
#[cfg(feature = "e2e-mocks")]
const SLOW_CALL: std::time::Duration = std::time::Duration::from_millis(1_500);

impl Default for DeterministicProvider {
    fn default() -> Self {
        Self::new(ProviderKind::Deterministic.default_capabilities())
    }
}

impl DeterministicProvider {
    pub fn new(capabilities: ProviderCapabilities) -> Self {
        let _ = capabilities;
        Self {
            model: "deterministic/echo".into(),
            capabilities,
            #[cfg(feature = "e2e-mocks")]
            behaviour: DeterministicBehaviour::Echo,
            #[cfg(feature = "e2e-mocks")]
            calls: std::sync::atomic::AtomicU32::new(0),
        }
    }

    pub fn for_model(model: &str, capabilities: ProviderCapabilities) -> Self {
        Self {
            model: model.into(),
            capabilities,
            #[cfg(feature = "e2e-mocks")]
            behaviour: DeterministicBehaviour::for_model(model),
            #[cfg(feature = "e2e-mocks")]
            calls: std::sync::atomic::AtomicU32::new(0),
        }
    }
}

#[async_trait]
impl TranslationProvider for DeterministicProvider {
    fn provider_name(&self) -> &'static str {
        "deterministic"
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.capabilities
    }

    async fn list_models(&self) -> Result<Vec<ModelDescriptor>, ProviderError> {
        // Fault-injection scenarios are advertised only by the build that has them.
        #[cfg(feature = "e2e-mocks")]
        let models: Vec<&str> = vec![
            "deterministic/echo",
            "deterministic/fail-batch-2",
            "deterministic/malformed-batch-1",
            "deterministic/slow",
        ];
        #[cfg(not(feature = "e2e-mocks"))]
        let models: Vec<&str> = vec!["deterministic/echo"];
        Ok(models
            .into_iter()
            .map(|id| ModelDescriptor {
                id: id.into(),
                context_window: Some(8192),
                // Our own provider genuinely does not do structured output.
                supports_structured_output: Some(false),
            })
            .collect())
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
        #[cfg(feature = "e2e-mocks")]
        {
            let call = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            if self.behaviour == DeterministicBehaviour::Slow {
                tokio::time::sleep(SLOW_CALL).await;
                if cancellation.is_cancelled() {
                    return Err(ProviderError::new(
                        ProviderErrorKind::Cancelled,
                        "Cancelled during the call",
                    ));
                }
            }
            match self.behaviour {
                DeterministicBehaviour::FailOn(index) if index == call => {
                    return Err(ProviderError::new(
                        ProviderErrorKind::Transport,
                        "The offline provider was asked to fail this batch",
                    ));
                }
                DeterministicBehaviour::MalformedOn(index) if index == call => {
                    return Ok(TranslationResponse {
                        text: "This answer has no passage frames, so nothing can be attributed."
                            .into(),
                        usage: None,
                        finish: FinishReason::Complete,
                    });
                }
                _ => {}
            }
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
        ProviderKind::Deterministic => Ok(Box::new(DeterministicProvider::for_model(
            &config.model,
            config.capabilities,
        ))),
        ProviderKind::OpenRouter | ProviderKind::OpenCodeGo | ProviderKind::OpenAiCompatible => {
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
            reasoning_effort: None,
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

    #[test]
    fn opencode_go_model_lists_map_limit_context_and_nested_structured_output() {
        let bytes = br#"{"object":"list","data":[{"id":"deepseek-v4.1-flash","capabilities":{"structured_output":true},"limit":{"context":1000000,"output":384000}}]}"#;
        let models = parse_model_list(bytes).unwrap();
        assert_eq!(models[0].id, "deepseek-v4.1-flash");
        assert_eq!(models[0].context_window, Some(1_000_000));
        assert_eq!(models[0].supports_structured_output, Some(true));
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
            context_window: None,
            reasoning_effort: None,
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
            context_window: None,
            reasoning_effort: None,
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
            context_window: None,
            reasoning_effort: None,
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
            context_window: None,
            reasoning_effort: None,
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
            context_window: None,
            reasoning_effort: None,
        };
        assert!(HttpProvider::new(config.clone()).is_ok());
        config.base_url = "localhost:1234".into();
        assert!(HttpProvider::new(config.clone()).is_err());
        config.base_url = "http://localhost:1234/v1".into();
        config.model = "  ".into();
        assert!(HttpProvider::new(config).is_err());
    }
}

#[cfg(all(test, feature = "e2e-mocks"))]
mod deterministic_behaviour_tests {
    use super::*;
    use crate::resource_access::translation_provider::{Message, MessageRole};

    fn config(model: &str) -> ProviderConfig {
        ProviderConfig {
            kind: ProviderKind::Deterministic,
            base_url: String::new(),
            model: model.into(),
            credential: None,
            capabilities: ProviderKind::Deterministic.default_capabilities(),
            context_window: None,
            reasoning_effort: None,
        }
    }

    fn request() -> TranslationRequest {
        TranslationRequest {
            model: "deterministic/echo".into(),
            messages: vec![Message {
                role: MessageRole::User,
                content: "<<<PASSAGE 1>>>\nText\n<<<END PASSAGE 1>>>\n".into(),
            }],
            reserved_output_tokens: 64,
            reasoning_effort: None,
        }
    }

    #[tokio::test]
    async fn the_echo_model_answers_every_call_with_the_prompt_text() {
        let provider = build(config("deterministic/echo")).unwrap();
        for _ in 0..3 {
            let response = provider
                .translate(request(), CancellationSignal::new())
                .await
                .unwrap();
            assert!(response.text.contains("<<<PASSAGE 1>>>"));
        }
    }

    #[tokio::test]
    async fn the_failing_model_fails_exactly_the_named_batch() {
        let provider = build(config("deterministic/fail-batch-2")).unwrap();
        provider
            .translate(request(), CancellationSignal::new())
            .await
            .unwrap();
        let error = provider
            .translate(request(), CancellationSignal::new())
            .await
            .unwrap_err();
        assert_eq!(error.kind, ProviderErrorKind::Transport);
        // The failure is one batch, not a poisoned connection.
        provider
            .translate(request(), CancellationSignal::new())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn the_malformed_model_returns_text_without_frames() {
        let provider = build(config("deterministic/malformed-batch-1")).unwrap();
        let response = provider
            .translate(request(), CancellationSignal::new())
            .await
            .unwrap();
        assert!(!response.text.contains("<<<PASSAGE 1>>>"));
        assert!(response.text.contains("no passage frames"));
    }

    #[tokio::test]
    async fn the_slow_model_still_answers_correctly() {
        let provider = build(config("deterministic/slow")).unwrap();
        let response = provider
            .translate(request(), CancellationSignal::new())
            .await
            .unwrap();
        assert!(response.text.contains("<<<PASSAGE 1>>>"));
    }

    #[tokio::test]
    async fn the_slow_model_stops_when_cancelled_during_the_call() {
        let provider = build(config("deterministic/slow")).unwrap();
        let cancellation = CancellationSignal::new();
        let call = provider.translate(request(), cancellation.clone());
        tokio::pin!(call);
        // Let the call start, then stop it while it is sleeping.
        tokio::select! {
            _ = &mut call => panic!("the call should not finish before cancellation"),
            _ = tokio::time::sleep(std::time::Duration::from_millis(200)) => {}
        }
        cancellation.cancel();
        let error = call.await.unwrap_err();
        assert_eq!(error.kind, ProviderErrorKind::Cancelled);
    }
}

#[cfg(test)]
mod opencode_go_tests {
    use super::*;

    fn config(credential: Option<&str>) -> ProviderConfig {
        ProviderConfig {
            kind: ProviderKind::OpenCodeGo,
            base_url: ProviderKind::OpenCodeGo.default_base_url().into(),
            model: "deepseek-v4.1-flash".into(),
            credential: credential.map(Into::into),
            capabilities: ProviderKind::OpenCodeGo.default_capabilities(),
            context_window: Some(1_000_000),
            reasoning_effort: Some(ReasoningEffort::Low),
        }
    }

    #[test]
    fn the_kind_declares_what_it_needs_instead_of_being_special_cased_later() {
        assert!(ProviderKind::OpenCodeGo.requires_credential());
        assert_eq!(
            ProviderKind::OpenCodeGo.default_base_url(),
            "https://opencode.ai/inference/go/openai/v1"
        );
        assert!(
            ProviderKind::OpenCodeGo
                .default_capabilities()
                .model_discovery
        );
    }

    #[test]
    fn the_adapter_identifies_the_client_rather_than_the_http_library() {
        let provider = HttpProvider::new(config(Some("secret"))).unwrap();
        assert!(
            provider
                .headers()
                .get(reqwest::header::USER_AGENT)
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("IrieBook/")
        );
    }

    #[test]
    fn a_session_identity_is_stable_for_one_instance_and_fresh_for_the_next() {
        let first = HttpProvider::new(config(Some("secret"))).unwrap();
        let second = HttpProvider::new(config(Some("secret"))).unwrap();

        let identity = first.session_identity().unwrap().to_string();
        assert_eq!(first.session_identity(), Some(identity.as_str()));
        assert_ne!(
            first.session_identity(),
            second.session_identity(),
            "one instance is one run, and the next run must not inherit its routing identity"
        );
    }

    #[test]
    fn the_header_name_is_declared_by_the_kind_and_the_value_by_the_instance() {
        assert_eq!(
            ProviderKind::OpenCodeGo.session_header(),
            Some("x-opencode-session")
        );
        assert_eq!(ProviderKind::OpenRouter.session_header(), None);
        assert!(ProviderKind::OpenCodeGo.requires_session_identity());
        assert!(!ProviderKind::OpenRouter.requires_session_identity());
    }

    #[test]
    fn other_kinds_are_not_given_a_session_identity_they_never_asked_for() {
        let provider = HttpProvider::new(ProviderConfig {
            kind: ProviderKind::OpenRouter,
            ..config(Some("secret"))
        })
        .unwrap();
        assert!(!provider.config.kind.requires_session_identity());
        assert!(provider.session_identity().is_none());
    }

    #[test]
    fn the_model_list_lives_beside_the_chat_namespace() {
        assert_eq!(
            ProviderKind::OpenCodeGo.models_url("https://opencode.ai/inference/go/openai/v1"),
            "https://opencode.ai/inference/go/v1/models"
        );
        // A proxy or mirror keeps the ordinary layout rather than being rewritten.
        assert_eq!(
            ProviderKind::OpenCodeGo.models_url("http://localhost:8080/v1"),
            "http://localhost:8080/v1/models"
        );
        assert_eq!(
            ProviderKind::OpenRouter.models_url("https://openrouter.ai/api/v1"),
            "https://openrouter.ai/api/v1/models"
        );
    }

    #[test]
    fn the_factory_routes_the_kind_to_the_http_adapter() {
        let provider = build(config(Some("secret"))).unwrap();
        assert_eq!(provider.provider_name(), "opencode_go");
    }
}

#[cfg(test)]
mod reasoning_effort_wire_tests {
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
            reasoning_effort: None,
        }
    }

    #[test]
    fn the_body_carries_the_planned_effort_and_nothing_when_there_is_none() {
        let mut request = request();
        let body = chat_request_body(&request);
        assert!(
            body.get("reasoning_effort").is_none(),
            "an undeclared effort must not be invented by the adapter"
        );

        request.reasoning_effort = Some(ReasoningEffort::Low);
        let body = chat_request_body(&request);
        assert_eq!(body["reasoning_effort"], "low");
    }
}
