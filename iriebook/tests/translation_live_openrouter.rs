//! Explicitly invoked live check against a real endpoint.
//!
//! Never part of the default suite: this test is `#[ignore]`, makes exactly one paid request,
//! and caps the reserved output at 256 tokens. It reads the credential from the file named by
//! `OPENROUTER_KEY_FILE` and never prints it.
//!
//! Run it deliberately:
//!
//! ```text
//! OPENROUTER_KEY_FILE=/path/to/key OPENROUTER_MODEL='~deepseek/deepseek-flash-latest' \
//!   LIVE_KIND=open_code_go OPENROUTER_BASE_URL=https://opencode.ai/inference/go/openai/v1 \
//!   cargo test -p iriebook --test translation_live_openrouter -- --ignored --nocapture
//! ```
//!
//! What this proves and what it does not: it proves the wire mapping, authentication, response
//! parsing and structural framing against the real service for one small batch. It says nothing
//! about semantic fidelity, and it is not acceptance evidence for any milestone.

use iriebook::{
    engines::traits::TranslationPromptEngine,
    engines::translation::{
        generation_validation::{ValidationRequest, validate},
        prompt_assembly::{BatchPrompt, PromptAssembler},
    },
    resource_access::{
        translation_provider::{CancellationSignal, TranslationRequest},
        translation_providers::{ProviderConfig, ProviderKind, build},
    },
};
use std::time::Duration;

fn credential() -> String {
    let path = std::env::var("OPENROUTER_KEY_FILE")
        .expect("Set OPENROUTER_KEY_FILE to the file holding the key");
    std::fs::read_to_string(path)
        .expect("The key file must be readable")
        .trim()
        .to_string()
}

#[tokio::test]
#[ignore = "live network call with a real credential; invoke explicitly"]
async fn one_small_batch_reaches_the_real_endpoint_and_survives_validation() {
    let kind = match std::env::var("LIVE_KIND").as_deref() {
        Ok("open_code_go") => ProviderKind::OpenCodeGo,
        _ => ProviderKind::OpenRouter,
    };
    let model = std::env::var("OPENROUTER_MODEL").unwrap_or_else(|_| match kind {
        ProviderKind::OpenCodeGo => "deepseek-v4.1-flash".into(),
        _ => "~deepseek/deepseek-flash-latest".into(),
    });
    let base_url =
        std::env::var("OPENROUTER_BASE_URL").unwrap_or_else(|_| kind.default_base_url().into());
    let config = ProviderConfig {
        kind,
        base_url,
        model: model.clone(),
        credential: Some(credential()),
        capabilities: kind.default_capabilities(),
        context_window: None,
        reasoning_effort: std::env::var("LIVE_REASONING_EFFORT")
            .ok()
            .and_then(|value| value.parse().ok()),
    };
    let provider = build(config).expect("The adapter must build from a complete configuration");

    // A small paragraph by default. Set LIVE_SOURCE_FILE to exercise a realistic batch: the
    // file is split on blank lines, because that is the smallest unit the planner may split at.
    let source = std::env::var("LIVE_SOURCE_FILE")
        .ok()
        .map(|path| std::fs::read_to_string(path).expect("LIVE_SOURCE_FILE must be readable"))
        .unwrap_or_else(|| {
            "## Salut\n\nBună dimineața, călătorule. Drumul e lung și ceaiul e cald.\n".into()
        });
    let owned: Vec<String> = source
        .split("\n\n")
        .map(|passage| format!("{}\n", passage.trim()))
        .filter(|passage| passage.trim().len() > 40)
        .collect();
    let passages: Vec<&str> = owned.iter().map(String::as_str).collect();
    println!("passages: {} ({} chars)", passages.len(), source.len());
    let source_language = std::env::var("LIVE_SOURCE_LANG").unwrap_or_else(|_| "ro".into());
    let target_language = std::env::var("LIVE_TARGET_LANG").unwrap_or_else(|_| "en".into());
    let messages = PromptAssembler.messages(&BatchPrompt {
        instructions: "",
        knowledge: "",
        source_language: &source_language,
        target_language: &target_language,
        previous_accepted: None,
        neighbours: &[],
        passages: &passages,
    });
    // The cost ceiling for this check. Reasoning models spend part of it before writing, and at
    // 256 the answer was cut mid-sentence: a real endpoint's reminder that the reservation is
    // also the truncation point, and that a truncated frame is rejected rather than repaired.
    let reserved_output_tokens: u32 = std::env::var("LIVE_RESERVED_OUTPUT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1_024);
    let request = TranslationRequest {
        model,
        messages,
        reserved_output_tokens,
        reasoning_effort: std::env::var("LIVE_REASONING_EFFORT")
            .ok()
            .and_then(|value| value.parse().ok()),
    };

    // Long batches take minutes: a realistic 13k-token batch ran ~90s on the Go endpoint.
    let timeout = std::env::var("LIVE_TIMEOUT_SECONDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(90u64);
    let response = tokio::time::timeout(
        Duration::from_secs(timeout),
        provider.translate(request, CancellationSignal::new()),
    )
    .await
    .expect("The endpoint must answer within the bounded window")
    .expect("One bounded request must succeed");

    let numbered: Vec<(u32, &str)> = passages
        .iter()
        .enumerate()
        .map(|(index, passage)| (index as u32 + 1, *passage))
        .collect();
    let report = validate(&ValidationRequest {
        passages: &numbered,
        response: &response.text,
    });
    println!("finish: {:?}", response.finish);
    println!("usage: {:?}", response.usage);
    println!("structural verdict: {:?}", report.verdict);
    if let Ok(path) = std::env::var("LIVE_OUTPUT_FILE") {
        std::fs::write(&path, &response.text).expect("LIVE_OUTPUT_FILE must be writable");
        println!("response written to {path} ({} chars)", response.text.len());
    } else {
        println!("--- response ---\n{}\n--- end ---", response.text);
    }
    assert!(
        report.accepted(),
        "The real endpoint's response did not satisfy the frame contract: {:?}",
        report.findings()
    );
}

#[tokio::test]
#[ignore = "live model-list request with a real credential; invoke explicitly"]
async fn the_real_endpoint_lists_models_for_the_connection_editor() {
    let kind = match std::env::var("LIVE_KIND").as_deref() {
        Ok("open_code_go") => ProviderKind::OpenCodeGo,
        _ => ProviderKind::OpenRouter,
    };
    let model = std::env::var("OPENROUTER_MODEL").unwrap_or_else(|_| match kind {
        ProviderKind::OpenCodeGo => "deepseek-v4.1-flash".into(),
        _ => "~deepseek/deepseek-flash-latest".into(),
    });
    let base_url =
        std::env::var("OPENROUTER_BASE_URL").unwrap_or_else(|_| kind.default_base_url().into());
    let config = ProviderConfig {
        kind,
        base_url,
        model,
        credential: Some(credential()),
        capabilities: kind.default_capabilities(),
        context_window: None,
        reasoning_effort: None,
    };
    let provider = build(config).expect("The adapter must build from a complete configuration");

    let models = provider
        .list_models()
        .await
        .expect("The real endpoint must list models");
    assert!(!models.is_empty(), "The endpoint returned no models");
    println!(
        "discovered {} models; first={} context={:?}",
        models.len(),
        models[0].id,
        models[0].context_window
    );
}
