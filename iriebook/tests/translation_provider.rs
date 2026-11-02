//! The provider boundary: capability honesty, transport neutrality, cancellation.

use iriebook::{
    resource_access::translation_provider::{
        CancellationSignal, FinishReason, Message, MessageRole, ProviderCapabilities,
        ProviderError, ProviderErrorKind, TranslationProvider, TranslationRequest,
        TranslationResponse,
    },
    utilities::translation_operations::TokenUsage,
};
use iriebook_test_support::ScriptedProvider;

fn request(text: &str) -> TranslationRequest {
    TranslationRequest {
        reasoning_effort: None,
        model: "deterministic/echo".into(),
        messages: vec![
            Message {
                role: MessageRole::System,
                content: "Translate faithfully.".into(),
            },
            Message {
                role: MessageRole::User,
                content: text.into(),
            },
        ],
        reserved_output_tokens: 400,
    }
}

#[tokio::test]
async fn capability_gaps_are_declared_rather_than_looking_like_empty_results() {
    let without_discovery = ScriptedProvider::new().with_capabilities(ProviderCapabilities {
        model_discovery: false,
        structured_output: false,
        cancellation: false,
        usage_reporting: false,
    });
    assert!(!without_discovery.capabilities().model_discovery);
    let error = without_discovery.list_models().await.unwrap_err();
    assert_eq!(error.kind, ProviderErrorKind::Unsupported);

    let with_discovery = ScriptedProvider::new();
    let models = with_discovery.list_models().await.unwrap();
    assert_eq!(models[0].id, "deterministic/echo");
    assert_eq!(models[0].context_window, Some(8192));
}

#[tokio::test]
async fn a_request_crosses_the_boundary_unchanged_and_a_response_comes_back() {
    let provider = ScriptedProvider::new().then(Ok(TranslationResponse {
        text: "Tradus.".into(),
        usage: Some(TokenUsage {
            input_tokens: 12,
            output_tokens: 3,
        }),
        finish: FinishReason::Complete,
    }));
    let sent = request("Source.");
    let response = provider
        .translate(sent.clone(), CancellationSignal::new())
        .await
        .unwrap();
    assert_eq!(response.text, "Tradus.");
    assert_eq!(response.finish, FinishReason::Complete);
    assert_eq!(response.usage.unwrap().output_tokens, 3);
    assert_eq!(provider.calls(), vec![sent]);
}

#[tokio::test]
async fn cancellation_is_reported_and_nothing_is_sent() {
    let provider = ScriptedProvider::new();
    let cancellation = CancellationSignal::new();
    cancellation.cancel();
    let error = provider
        .translate(request("Source."), cancellation)
        .await
        .unwrap_err();
    assert_eq!(error.kind, ProviderErrorKind::Cancelled);
    assert!(
        provider.calls().is_empty(),
        "a cancelled request must not be dispatched"
    );
}

#[tokio::test]
async fn an_unscripted_call_echoes_deterministically_and_reports_usage() {
    let provider = ScriptedProvider::new();
    let first = provider
        .translate(request("Hello."), CancellationSignal::new())
        .await
        .unwrap();
    let second = provider
        .translate(request("Hello."), CancellationSignal::new())
        .await
        .unwrap();
    assert_eq!(first.text, "[fake] Hello.");
    assert_eq!(first.text, second.text, "the fake must never be creative");
    assert!(first.usage.is_some());
}

#[tokio::test]
async fn provider_failures_keep_their_kind_and_a_safe_detail() {
    let provider = ScriptedProvider::new().then(Err(ProviderError::new(
        ProviderErrorKind::RateLimited,
        "Rate limited; retry later",
    )));
    let error = provider
        .translate(request("Source."), CancellationSignal::new())
        .await
        .unwrap_err();
    assert_eq!(error.kind, ProviderErrorKind::RateLimited);
    let rendered = error.to_string();
    assert!(rendered.contains("RateLimited"), "{rendered}");
    assert!(!rendered.contains("sk-"), "no credential material may leak");
}

#[tokio::test]
async fn dispatch_order_is_observable_to_the_caller() {
    let provider = ScriptedProvider::new()
        .then(Ok(TranslationResponse {
            text: "one".into(),
            usage: None,
            finish: FinishReason::Complete,
        }))
        .then(Ok(TranslationResponse {
            text: "two".into(),
            usage: None,
            finish: FinishReason::Complete,
        }));
    provider
        .translate(request("first"), CancellationSignal::new())
        .await
        .unwrap();
    provider
        .translate(request("second"), CancellationSignal::new())
        .await
        .unwrap();
    let calls = provider.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].messages[1].content, "first");
    assert_eq!(calls[1].messages[1].content, "second");
    assert!(calls[0].reserved_output_tokens > 0);
}
