//! Deterministic translation provider for tests and E2E.
//!
//! Scripted responses let a workflow test fail exactly one batch, and the captured calls
//! let a test prove dispatch order without inspecting prompts.

use async_trait::async_trait;
use iriebook::resource_access::translation_provider::{
    CancellationSignal, FinishReason, MessageRole, ModelDescriptor, ProviderCapabilities,
    ProviderError, ProviderErrorKind, TranslationProvider, TranslationRequest, TranslationResponse,
};
use std::{collections::VecDeque, sync::Mutex};

/// A provider that answers from a script, then echoes.
#[derive(Debug)]
pub struct ScriptedProvider {
    name: &'static str,
    model: String,
    capabilities: ProviderCapabilities,
    models: Vec<ModelDescriptor>,
    script: Mutex<VecDeque<Result<TranslationResponse, ProviderError>>>,
    calls: Mutex<Vec<TranslationRequest>>,
}

impl Default for ScriptedProvider {
    fn default() -> Self {
        Self {
            name: "fake",
            model: "deterministic/echo".into(),
            capabilities: ProviderCapabilities {
                model_discovery: true,
                structured_output: true,
                cancellation: true,
                usage_reporting: true,
            },
            models: vec![ModelDescriptor {
                id: "deterministic/echo".into(),
                context_window: Some(8192),
                supports_structured_output: Some(true),
            }],
            script: Mutex::new(VecDeque::new()),
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl ScriptedProvider {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_name(mut self, name: &'static str) -> Self {
        self.name = name;
        self
    }

    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = model.into();
        self
    }

    pub fn with_capabilities(mut self, capabilities: ProviderCapabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    pub fn with_models(mut self, models: Vec<ModelDescriptor>) -> Self {
        self.models = models;
        self
    }

    /// Queue one outcome for the next call, in order.
    pub fn then(self, outcome: Result<TranslationResponse, ProviderError>) -> Self {
        self.script.lock().unwrap().push_back(outcome);
        self
    }

    pub fn succeed(self, text: impl Into<String>) -> Self {
        self.then(Ok(TranslationResponse {
            text: text.into(),
            usage: None,
            finish: FinishReason::Complete,
        }))
    }

    pub fn calls(&self) -> Vec<TranslationRequest> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl TranslationProvider for ScriptedProvider {
    fn provider_name(&self) -> &'static str {
        self.name
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.capabilities
    }

    async fn list_models(&self) -> Result<Vec<ModelDescriptor>, ProviderError> {
        if !self.capabilities.model_discovery {
            return Err(ProviderError::unsupported(
                "This endpoint does not advertise model discovery",
            ));
        }
        Ok(self.models.clone())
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
        self.calls.lock().unwrap().push(request.clone());
        if let Some(outcome) = self.script.lock().unwrap().pop_front() {
            return outcome;
        }
        let echoed = request
            .messages
            .iter()
            .rev()
            .find(|message| message.role == MessageRole::User)
            .map(|message| message.content.as_str())
            .unwrap_or_default();
        Ok(TranslationResponse {
            text: format!("[fake] {echoed}"),
            usage: Some(iriebook::utilities::chapter_operations::TokenUsage {
                input_tokens: 1,
                output_tokens: 1,
            }),
            finish: FinishReason::Complete,
        })
    }
}
