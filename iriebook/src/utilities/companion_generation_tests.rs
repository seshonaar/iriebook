use super::*;
use crate::utilities::{
    companion_proposal::{CompanionSourceIdentity, CompanionTargetBaseline},
    translation::{EditionId, SourceId},
};
use uuid::Uuid;

fn context() -> CompanionGenerationContext {
    CompanionGenerationContext {
        source_identity: CompanionSourceIdentity::Edition {
            edition_id: EditionId::new(),
        },
        target: CompanionTarget::Title,
        target_baseline: CompanionTargetBaseline::from_text(CompanionTarget::Title, "Old title"),
        source: CompanionSourceSnapshot::new("Source title"),
        source_language: "ro".into(),
        target_language: "en".into(),
        review_language: "en".into(),
        policy_version: 1,
        model: CompanionModelIdentity {
            provider: "stub".into(),
            model: "local".into(),
        },
        reserved_output_tokens: 32,
        reasoning_effort: None,
    }
}

#[test]
fn valid_context_passes() {
    context().validate().unwrap();
}

#[test]
fn invalid_contexts_are_distinct() {
    let mut invalid = context();
    invalid.source_identity = CompanionSourceIdentity::Original {
        source_id: SourceId::from_uuid(Uuid::nil()),
    };
    assert_eq!(
        invalid.validate(),
        Err(CompanionContextFailureCode::InvalidSourceIdentity)
    );

    let mut invalid = context();
    invalid.source = CompanionSourceSnapshot::new("  ");
    assert_eq!(
        invalid.validate(),
        Err(CompanionContextFailureCode::EmptySource)
    );

    let mut invalid = context();
    invalid.target_baseline = CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "Wrong");
    assert_eq!(
        invalid.validate(),
        Err(CompanionContextFailureCode::InvalidTargetBaseline)
    );

    let mut invalid = context();
    invalid.reserved_output_tokens = 0;
    assert_eq!(
        invalid.validate(),
        Err(CompanionContextFailureCode::ZeroOutputBudget)
    );

    let mut invalid = context();
    invalid.model.model = "https://provider.example/model".into();
    assert_eq!(
        invalid.validate(),
        Err(CompanionContextFailureCode::InvalidModel)
    );
}

#[test]
fn empty_blurb_baseline_is_valid_source_context() {
    let mut context = context();
    context.target = crate::utilities::companion_proposal::CompanionTarget::Blurb;
    context.target_baseline = CompanionTargetBaseline::from_text(
        crate::utilities::companion_proposal::CompanionTarget::Blurb,
        "",
    );
    context.validate().unwrap();
}
