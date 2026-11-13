use super::*;

fn prompt(target: CompanionTarget) -> CompanionPromptIdentity {
    CompanionPromptIdentity {
        policy_version: 1,
        prompt_digest: "digest".into(),
        target,
        source_language: "ro".into(),
        target_language: "en".into(),
        review_language: "en".into(),
    }
}

fn provenance(target: CompanionTarget, source: &str) -> CompanionProvenance {
    CompanionProvenance {
        source_identity: CompanionSourceIdentity::Edition {
            edition_id: EditionId::new(),
        },
        source_language: "ro".into(),
        target_language: "en".into(),
        review_language: "en".into(),
        source: CompanionSourceSnapshot::new(source),
        target_baseline: CompanionTargetBaseline::from_text(target, ""),
        prompt: prompt(target),
        model: CompanionModelIdentity {
            provider: "stub".into(),
            model: "local".into(),
        },
        reserved_output_tokens: 1024,
        reasoning_effort: None,
        created_at: Utc::now(),
    }
}

fn proposal(target: CompanionTarget, source: &str, proposed: &str) -> CompanionProposal {
    let mut provenance = provenance(target, source);
    provenance.target_baseline = CompanionTargetBaseline::from_text(target, source);
    CompanionProposal::new(CompanionProposalId::new(), target, provenance, proposed).unwrap()
}

#[test]
fn structure_only_ignores_translated_prose_but_catches_targets() {
    let source = "# Heading\n\n[link](https://a.example)\n\n![alt](cover.jpg)\n\nFootnote[^1].\n\n[^1]: text\n";
    let translated = "# Titlu\n\n[legătură](https://a.example)\n\n![alt tradus](cover.jpg)\n\nNotă[^1].\n\n[^1]: text tradus\n";
    assert!(ProtectedStructure::preserves(source, translated));

    let changed_link = "# Titlu\n\n[legătură](https://b.example)\n\n![alt](cover.jpg)\n";
    assert!(!ProtectedStructure::preserves(source, changed_link));
    let changed_heading = "## Titlu\n\n[legătură](https://a.example)\n";
    assert!(!ProtectedStructure::preserves(source, changed_heading));
}

#[test]
fn proposal_validation_rejects_structure_violation() {
    let source = "# Heading\n\n[link](https://a.example)\n";
    let provenance = provenance(CompanionTarget::Blurb, source);
    let error = CompanionProposal::new(
        CompanionProposalId::new(),
        CompanionTarget::Blurb,
        provenance,
        "## Heading\n\n[link](https://b.example)\n",
    )
    .unwrap_err();
    assert!(matches!(error, CompanionViolation::StructureViolation));
}

#[test]
fn staleness_is_two_directional_and_applied_uses_applied_baseline() {
    let proposal = proposal(CompanionTarget::Blurb, "source", "translated");
    let baseline_target = CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "source");
    let view = CompanionProposalView::derive(proposal.clone(), "source", &baseline_target, None);
    assert!(!view.staleness.source);
    assert!(!view.staleness.target);
    assert!(!view.target_equals_suggestion);

    let record = CompanionApplicationRecord {
        format_version: COMPANION_APPLICATION_FORMAT_VERSION,
        id: CompanionApplicationId::new(),
        proposal: proposal.id,
        intent: CompanionApplyIntent::Normal,
        pre_apply_target: proposal.provenance.target_baseline.clone(),
        applied_target: proposal.proposed_target(),
        applied_structure: proposal.proposed_structure.clone(),
        owner_edition: EditionId::new(),
        source: proposal.provenance.source.clone(),
        applied_at: Utc::now(),
    };
    let applied_target = CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "translated");
    let applied_view = CompanionProposalView::derive(
        proposal.clone(),
        "source moved",
        &applied_target,
        Some(record),
    );
    assert!(applied_view.staleness.source);
    assert!(!applied_view.staleness.target);
    assert!(applied_view.is_applied());

    let changed_target = CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "edited");
    let stale_target = CompanionProposalView::derive(proposal, "source", &changed_target, None);
    assert!(stale_target.staleness.target);
    assert!(!stale_target.target_equals_suggestion);
}

#[test]
fn application_record_validates_linkage_and_intent() {
    let proposal = proposal(CompanionTarget::Title, "Title", "Titlu");
    let record = CompanionApplicationRecord {
        format_version: COMPANION_APPLICATION_FORMAT_VERSION,
        id: CompanionApplicationId::new(),
        proposal: proposal.id,
        intent: CompanionApplyIntent::Normal,
        pre_apply_target: proposal.provenance.target_baseline.clone(),
        applied_target: proposal.proposed_target(),
        applied_structure: proposal.proposed_structure.clone(),
        owner_edition: EditionId::new(),
        source: proposal.provenance.source.clone(),
        applied_at: Utc::now(),
    };
    record.validate(&proposal).unwrap();
    let mut wrong = record.clone();
    wrong.applied_target = CompanionTargetBaseline::from_text(CompanionTarget::Title, "Other");
    assert!(wrong.validate(&proposal).is_err());
    let mut nil_owner = record;
    nil_owner.owner_edition = EditionId::from_uuid(uuid::Uuid::nil());
    assert!(nil_owner.validate(&proposal).is_err());
}

#[test]
fn empty_blurb_baseline_is_valid_but_title_and_source_are_not() {
    let mut provenance = provenance(CompanionTarget::Blurb, "source");
    provenance.target_baseline = CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "");
    let proposal = CompanionProposal::new(
        CompanionProposalId::new(),
        CompanionTarget::Blurb,
        provenance.clone(),
        "translated",
    )
    .unwrap();
    proposal.validate().unwrap();

    provenance.target_baseline = CompanionTargetBaseline::from_text(CompanionTarget::Title, "");
    let error = CompanionProposal::new(
        CompanionProposalId::new(),
        CompanionTarget::Title,
        provenance,
        "translated",
    )
    .unwrap_err();
    assert!(matches!(error, CompanionViolation::InvalidTargetBaseline));
}

#[test]
fn prompt_identity_and_baselines_round_trip() {
    let prompt = prompt(CompanionTarget::Title);
    let json = serde_json::to_string(&prompt).unwrap();
    let decoded: CompanionPromptIdentity = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, prompt);
    assert_eq!(decoded.review_language, "en");

    let title = CompanionTargetBaseline::from_text(CompanionTarget::Title, "Titlu");
    assert!(matches!(title, CompanionTargetBaseline::Title { .. }));
    let blurb = CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "Titlu");
    assert!(matches!(blurb, CompanionTargetBaseline::Blurb { .. }));
}

#[test]
fn lost_append_view_is_not_applied_and_keeps_target_equality() {
    let proposal = proposal(CompanionTarget::Blurb, "source", "translated");
    let suggestion = proposal.proposed_target();
    let view = CompanionProposalView::derive(proposal, "source moved", &suggestion, None);
    assert!(!view.is_applied());
    assert!(view.staleness.source);
    assert!(view.staleness.target);
    assert!(view.target_equals_suggestion);
}

#[test]
fn structure_catches_changed_image_target_and_footnote_position() {
    let source = "![alt](one.jpg)\n\nA[^a] B[^b]\n\n[^a]: first\n[^b]: second\n";
    let reordered = "![alt](one.jpg)\n\nA[^b] B[^a]\n\n[^a]: first\n[^b]: second\n";
    assert!(!ProtectedStructure::preserves(source, reordered));
    let changed_image = "![alt](two.jpg)\n\nA[^a] B[^b]\n";
    assert!(!ProtectedStructure::preserves(source, changed_image));
}

#[test]
fn overwrite_intent_requires_changed_same_kind_target() {
    let proposal = proposal(CompanionTarget::Title, "Title", "Titlu");
    let mut record = CompanionApplicationRecord {
        format_version: COMPANION_APPLICATION_FORMAT_VERSION,
        id: CompanionApplicationId::new(),
        proposal: proposal.id,
        intent: CompanionApplyIntent::OverwriteTarget,
        pre_apply_target: CompanionTargetBaseline::from_text(CompanionTarget::Title, "Alte"),
        applied_target: proposal.proposed_target(),
        applied_structure: proposal.proposed_structure.clone(),
        owner_edition: EditionId::new(),
        source: proposal.provenance.source.clone(),
        applied_at: Utc::now(),
    };
    record.validate(&proposal).unwrap();

    record.pre_apply_target = proposal.provenance.target_baseline.clone();
    assert!(record.validate(&proposal).is_err());
    record.pre_apply_target = proposal.proposed_target();
    assert!(record.validate(&proposal).is_err());
    record.pre_apply_target = CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "Alte");
    assert!(record.validate(&proposal).is_err());
}
