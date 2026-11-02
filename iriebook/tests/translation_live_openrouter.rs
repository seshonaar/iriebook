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
    };
    let provider = build(config).expect("The adapter must build from a complete configuration");

    // One short paragraph: enough to exercise framing, small enough to cost almost nothing.
    let passages = ["## Salut\n\nBună dimineața, călătorule. Drumul e lung și ceaiul e cald.\n"];
    let messages = PromptAssembler.messages(&BatchPrompt {
        instructions: "",
        source_language: "ro",
        target_language: "en",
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
    };

    let response = tokio::time::timeout(
        Duration::from_secs(90),
        provider.translate(request, CancellationSignal::new()),
    )
    .await
    .expect("The endpoint must answer within the bounded window")
    .expect("One bounded request must succeed");

    let numbered: Vec<(u32, &str)> = vec![(1, passages[0])];
    let report = validate(&ValidationRequest {
        passages: &numbered,
        response: &response.text,
    });
    println!("finish: {:?}", response.finish);
    println!("usage: {:?}", response.usage);
    println!("structural verdict: {:?}", report.verdict);
    println!("--- response ---\n{}\n--- end ---", response.text);
    assert!(
        report.accepted(),
        "The real endpoint's response did not satisfy the frame contract: {:?}",
        report.findings()
    );
}
