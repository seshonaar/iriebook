use super::*;
use crate::{
    resource_access::translation_provider::{Message, MessageRole},
    utilities::{
        chapter_operations::ReasoningEffort,
        companion_generation::{CompanionContextFailureCode, CompanionGenerationContext},
        companion_proposal::{
            CompanionModelIdentity, CompanionSourceIdentity, CompanionSourceSnapshot,
            CompanionTarget, CompanionTargetBaseline,
        },
        hash::sha256_hex,
        translation::EditionId,
    },
};
use serde::Serialize;

fn context() -> CompanionGenerationContext {
    CompanionGenerationContext {
        source_identity: CompanionSourceIdentity::Edition {
            edition_id: EditionId::new(),
        },
        target: CompanionTarget::Blurb,
        target_baseline: CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "Old blurb"),
        source: CompanionSourceSnapshot::new("# Source\n\nA [link](https://example.com).\n"),
        source_language: "ro".into(),
        target_language: "en".into(),
        review_language: "en".into(),
        policy_version: COMPANION_PROMPT_POLICY_VERSION,
        model: CompanionModelIdentity {
            provider: "stub".into(),
            model: "local".into(),
        },
        reserved_output_tokens: 1024,
        reasoning_effort: None,
    }
}

#[derive(Serialize)]
struct DigestProbe<'a> {
    policy_version: u32,
    template_digest: &'a str,
    rendered_messages: &'a [Message],
}

#[test]
fn digest_is_over_the_exact_rendered_message_sequence() {
    let context = context();
    let prompt = CompanionPromptPolicy::assemble(&context).unwrap();
    let template_digest = sha256_hex(COMPANION_PROMPT_TEMPLATE);
    let probe = DigestProbe {
        policy_version: COMPANION_PROMPT_POLICY_VERSION,
        template_digest: &template_digest,
        rendered_messages: &prompt.request.messages,
    };
    let expected = crate::utilities::hash::sha256_hex_bytes(&serde_json::to_vec(&probe).unwrap());
    assert_eq!(prompt.identity.prompt_digest, expected);
    assert_eq!(prompt.identity.prompt_digest.len(), 64);
    assert_eq!(prompt.request.messages.len(), 2);
    assert_eq!(prompt.request.messages[0].role, MessageRole::System);
    assert!(
        prompt.request.messages[0]
            .content
            .contains("Preserve these structural elements")
    );
    assert_eq!(prompt.request.messages[1].role, MessageRole::User);
    assert!(
        prompt.request.messages[1]
            .content
            .contains(&context.source.text)
    );
    assert!(prompt.request.messages[1].content.contains("Old blurb"));
}

#[test]
fn one_rendered_parameter_changes_digest_but_not_other_identity_fields() {
    let base = CompanionPromptPolicy::assemble(&context()).unwrap();
    let mut changed_context = context();
    changed_context.source =
        CompanionSourceSnapshot::new("# Source changed\n\nA [link](https://example.com).\n");
    let changed = CompanionPromptPolicy::assemble(&changed_context).unwrap();

    assert_ne!(base.identity.prompt_digest, changed.identity.prompt_digest);
    assert_eq!(
        base.identity.policy_version,
        changed.identity.policy_version
    );
    assert_eq!(base.identity.target, changed.identity.target);
    assert_eq!(
        base.identity.source_language,
        changed.identity.source_language
    );
    assert_eq!(
        base.identity.target_language,
        changed.identity.target_language
    );
    assert_eq!(
        base.identity.review_language,
        changed.identity.review_language
    );
    assert_ne!(base.request.messages, changed.request.messages);
}

#[test]
fn model_and_budget_are_outside_prompt_identity() {
    let base = CompanionPromptPolicy::assemble(&context()).unwrap();
    let mut changed_context = context();
    changed_context.model.model = "other-model".into();
    changed_context.reserved_output_tokens = 4096;
    changed_context.reasoning_effort = Some(ReasoningEffort::High);
    let changed = CompanionPromptPolicy::assemble(&changed_context).unwrap();

    assert_eq!(base.identity, changed.identity);
    assert_eq!(changed.request.model, "other-model");
    assert_eq!(changed.request.reserved_output_tokens, 4096);
    assert_eq!(
        changed.request.reasoning_effort,
        Some(ReasoningEffort::High)
    );
    assert_eq!(base.request.messages, changed.request.messages);
}

#[test]
fn unsupported_policy_and_invalid_context_are_typed() {
    let mut unsupported_policy = context();
    unsupported_policy.policy_version = COMPANION_PROMPT_POLICY_VERSION + 1;
    assert_eq!(
        CompanionPromptPolicy::assemble(&unsupported_policy).unwrap_err(),
        CompanionFailure::InvalidContext {
            code: CompanionContextFailureCode::UnsupportedPolicyVersion,
        }
    );

    let mut zero_budget = context();
    zero_budget.reserved_output_tokens = 0;
    assert_eq!(
        CompanionPromptPolicy::assemble(&zero_budget).unwrap_err(),
        CompanionFailure::InvalidContext {
            code: CompanionContextFailureCode::ZeroOutputBudget,
        }
    );

    let mut unsafe_model = context();
    unsafe_model.model.model = "https://provider.example/model".into();
    assert_eq!(
        CompanionPromptPolicy::assemble(&unsafe_model).unwrap_err(),
        CompanionFailure::InvalidContext {
            code: CompanionContextFailureCode::InvalidModel,
        }
    );
}
