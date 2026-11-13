use super::*;
use crate::{
    resource_access::{
        companion_proposal_store::{
            CompanionApplicationGuard, CompanionProposalStore, CompanionStoreError,
            LocalCompanionProposalStore,
        },
        companion_target::{
            CompanionTargetObservation, CompanionTargetResource, LocalBlurbTarget,
            LocalCompanionSourceReader, LocalTitleTarget, blurb_path, metadata_path,
        },
        translation_store::TranslationStore,
    },
    utilities::{
        companion_apply::{
            CompanionApplyRequest, CompanionApplyRequestFailureCode, CompanionSourceFailureCode,
        },
        companion_generation::CompanionStoreFailureKind,
        companion_proposal::{
            CompanionApplicationRecord, CompanionApplyIntent, CompanionModelIdentity,
            CompanionPromptIdentity, CompanionProposal, CompanionProposalId, CompanionProvenance,
            CompanionSourceIdentity, CompanionSourceSnapshot, CompanionTarget,
            CompanionTargetBaseline,
        },
        translation::{EditionId, EditionManifest, SourceId},
    },
};
use chrono::Utc;
use std::{fs, sync::Arc};
use tempfile::TempDir;

fn book(id: EditionId) -> TempDir {
    let temp = TempDir::new().unwrap();
    fs::write(temp.path().join("manuscript.md"), "# Book\n").unwrap();
    let mut edition = EditionManifest::new(SourceId::new(), "Book", "ro", "en").unwrap();
    edition.edition_id = id;
    edition.validate().unwrap();
    TranslationStore::create_edition(temp.path(), &edition).unwrap();
    temp
}

fn proposal(
    source_edition: EditionId,
    target: CompanionTarget,
    source_text: &str,
    target_text: &str,
    proposed: &str,
) -> CompanionProposal {
    proposal_with_identity(
        CompanionSourceIdentity::Edition {
            edition_id: source_edition,
        },
        target,
        source_text,
        target_text,
        proposed,
    )
}

fn proposal_with_identity(
    source_identity: CompanionSourceIdentity,
    target: CompanionTarget,
    source_text: &str,
    target_text: &str,
    proposed: &str,
) -> CompanionProposal {
    let prompt = CompanionPromptIdentity {
        policy_version: 1,
        prompt_digest: "digest".into(),
        target,
        source_language: "ro".into(),
        target_language: "en".into(),
        review_language: "en".into(),
    };
    let provenance = CompanionProvenance {
        source_identity,
        source_language: "ro".into(),
        target_language: "en".into(),
        review_language: "en".into(),
        source: CompanionSourceSnapshot::new(source_text),
        target_baseline: CompanionTargetBaseline::from_text(target, target_text),
        prompt,
        model: CompanionModelIdentity {
            provider: "stub".into(),
            model: "local".into(),
        },
        reserved_output_tokens: 1024,
        reasoning_effort: None,
        created_at: Utc::now(),
    };
    CompanionProposal::new(CompanionProposalId::new(), target, provenance, proposed).unwrap()
}

struct Fixture {
    target: TempDir,
    source: TempDir,
    target_id: EditionId,
    source_id: EditionId,
    store: Arc<LocalCompanionProposalStore>,
    manager: CompanionApplyManager,
}

fn fixture(target_kind: CompanionTarget, target_text: &str, source_text: &str) -> Fixture {
    let target_id = EditionId::new();
    let source_id = EditionId::new();
    let target = book(target_id);
    let source = book(source_id);
    match target_kind {
        CompanionTarget::Title => {
            fs::write(
                metadata_path(source.path()),
                format!("title: {source_text}\n"),
            )
            .unwrap();
            fs::write(
                metadata_path(target.path()),
                format!("title: {target_text}\nother: keep\n"),
            )
            .unwrap();
        }
        CompanionTarget::Blurb => {
            fs::write(blurb_path(source.path()), source_text).unwrap();
            fs::write(blurb_path(target.path()), target_text).unwrap();
        }
    }
    let store = Arc::new(LocalCompanionProposalStore::new(target.path()));
    let manager = CompanionApplyManager::new(
        store.clone(),
        Arc::new(LocalTitleTarget::new(target.path())),
        Arc::new(LocalBlurbTarget::new(target.path())),
        Arc::new(LocalCompanionSourceReader::new(source.path()).unwrap()),
        target_id,
    );
    Fixture {
        target,
        source,
        target_id,
        source_id,
        store,
        manager,
    }
}

fn apply_request(
    proposal: &CompanionProposal,
    intent: CompanionApplyIntent,
) -> CompanionApplyRequest {
    CompanionApplyRequest {
        proposal: proposal.id,
        intent,
        confirmed_pre_apply_target: None,
    }
}

#[test]
fn normal_title_apply_writes_reads_back_and_records_owner() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "New");
    f.store.publish_proposal(&proposal).unwrap();
    let record = f
        .manager
        .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
        .unwrap();
    assert_eq!(record.format_version, 2);
    assert_eq!(record.owner_edition, f.target_id);
    assert_eq!(record.applied_target, proposal.proposed_target());
    assert_eq!(record.intent, CompanionApplyIntent::Normal);
    let metadata = fs::read_to_string(metadata_path(f.target.path())).unwrap();
    assert_eq!(metadata, "title: New\nother: keep\n");
    assert_eq!(f.store.read_applications(proposal.id).unwrap().len(), 1);
}

#[test]
fn first_blurb_create_uses_empty_baseline() {
    let f = fixture(CompanionTarget::Blurb, "", "Source blurb");
    // Remove the target file so apply exercises the create branch.
    fs::remove_file(blurb_path(f.target.path())).unwrap();
    let proposal = proposal(
        f.source_id,
        CompanionTarget::Blurb,
        "Source blurb",
        "",
        "Blurb nou",
    );
    f.store.publish_proposal(&proposal).unwrap();
    let record = f
        .manager
        .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
        .unwrap();
    assert_eq!(
        record.pre_apply_target,
        CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "")
    );
    assert_eq!(fs::read(blurb_path(f.target.path())).unwrap(), b"Blurb nou");
}

#[test]
fn stale_source_and_target_refuse_without_writes_or_records() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "New");
    f.store.publish_proposal(&proposal).unwrap();
    fs::write(metadata_path(f.source.path()), "title: Changed source\n").unwrap();
    assert_eq!(
        f.manager
            .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
            .unwrap_err(),
        CompanionApplyFailure::StaleSource
    );
    assert_eq!(
        fs::read_to_string(metadata_path(f.target.path())).unwrap(),
        "title: Old\nother: keep\n"
    );
    assert!(f.store.read_applications(proposal.id).unwrap().is_empty());
}

#[test]
fn stale_target_and_overwrite_confirmation_split() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "New");
    f.store.publish_proposal(&proposal).unwrap();
    fs::write(
        metadata_path(f.target.path()),
        "title: External\nother: keep\n",
    )
    .unwrap();

    assert_eq!(
        f.manager
            .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
            .unwrap_err(),
        CompanionApplyFailure::StaleTarget
    );
    let mut missing = apply_request(&proposal, CompanionApplyIntent::OverwriteTarget);
    assert_eq!(
        f.manager.apply(missing.clone()).unwrap_err(),
        CompanionApplyFailure::InvalidApplyRequest {
            code: CompanionApplyRequestFailureCode::MissingConfirmation,
        }
    );
    let mut different = missing.clone();
    different.confirmed_pre_apply_target = Some(CompanionTargetBaseline::from_text(
        CompanionTarget::Title,
        "Old",
    ));
    assert_eq!(
        f.manager.apply(different).unwrap_err(),
        CompanionApplyFailure::StaleTarget
    );
    missing.confirmed_pre_apply_target = Some(CompanionTargetBaseline::from_text(
        CompanionTarget::Title,
        "External",
    ));
    let record = f.manager.apply(missing).unwrap();
    assert_eq!(record.intent, CompanionApplyIntent::OverwriteTarget);
    assert_eq!(
        record.pre_apply_target,
        CompanionTargetBaseline::from_text(CompanionTarget::Title, "External")
    );
    assert_eq!(
        fs::read_to_string(metadata_path(f.target.path())).unwrap(),
        "title: New\nother: keep\n"
    );
}

#[test]
fn intent_not_applicable_is_not_target_ineligible() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "Old");
    f.store.publish_proposal(&proposal).unwrap();
    let mut overwrite = apply_request(&proposal, CompanionApplyIntent::OverwriteTarget);
    overwrite.confirmed_pre_apply_target = Some(CompanionTargetBaseline::from_text(
        CompanionTarget::Title,
        "Old",
    ));
    assert_eq!(
        f.manager.apply(overwrite).unwrap_err(),
        CompanionApplyFailure::InvalidApplyRequest {
            code: CompanionApplyRequestFailureCode::IntentNotApplicable,
        }
    );
    assert_eq!(
        f.manager
            .apply(apply_request(
                &proposal,
                CompanionApplyIntent::RecoverLostAppend
            ))
            .unwrap_err(),
        CompanionApplyFailure::InvalidApplyRequest {
            code: CompanionApplyRequestFailureCode::IntentNotApplicable,
        }
    );
}

#[test]
fn lost_append_recovery_appends_only_recovery_record() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "New");
    f.store.publish_proposal(&proposal).unwrap();
    fs::write(metadata_path(f.target.path()), "title: New\nother: keep\n").unwrap();
    let record = f
        .manager
        .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
        .unwrap();
    assert_eq!(record.intent, CompanionApplyIntent::RecoverLostAppend);
    assert_eq!(record.applied_target, proposal.proposed_target());
}

#[test]
fn owner_scope_and_source_identity_mismatches_refuse_before_apply() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "New");
    f.store.publish_proposal(&proposal).unwrap();
    let wrong_owner = CompanionApplyManager::new(
        f.store.clone(),
        Arc::new(LocalTitleTarget::new(f.target.path())),
        Arc::new(LocalBlurbTarget::new(f.target.path())),
        Arc::new(LocalCompanionSourceReader::new(f.source.path()).unwrap()),
        EditionId::new(),
    );
    assert_eq!(
        wrong_owner
            .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
            .unwrap_err(),
        CompanionApplyFailure::InvalidApplyRequest {
            code: CompanionApplyRequestFailureCode::EditionMismatch,
        }
    );
    assert_eq!(
        fs::read_to_string(metadata_path(f.target.path())).unwrap(),
        "title: Old\nother: keep\n"
    );
}

#[test]
fn reject_reads_only_and_leaves_bytes_and_records_untouched() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "New");
    f.store.publish_proposal(&proposal).unwrap();
    let before = fs::read(metadata_path(f.target.path())).unwrap();
    f.manager.reject(proposal.id).unwrap();
    assert_eq!(fs::read(metadata_path(f.target.path())).unwrap(), before);
    assert!(f.store.read_applications(proposal.id).unwrap().is_empty());
}

#[test]
fn blurb_replace_and_already_applied_leave_one_record() {
    let f = fixture(CompanionTarget::Blurb, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Blurb, "Source", "Old", "New");
    f.store.publish_proposal(&proposal).unwrap();
    let first = f
        .manager
        .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
        .unwrap();
    assert_eq!(first.intent, CompanionApplyIntent::Normal);
    assert_eq!(fs::read(blurb_path(f.target.path())).unwrap(), b"New");
    assert_eq!(
        f.manager
            .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
            .unwrap_err(),
        CompanionApplyFailure::AlreadyApplied
    );
    assert_eq!(fs::read(blurb_path(f.target.path())).unwrap(), b"New");
    assert_eq!(f.store.read_applications(proposal.id).unwrap().len(), 1);
}

#[test]
fn source_artifacts_are_named_and_target_specific() {
    let f = fixture(CompanionTarget::Blurb, "Old", "Source");
    let blurb_proposal = proposal(f.source_id, CompanionTarget::Blurb, "Source", "Old", "New");
    f.store.publish_proposal(&blurb_proposal).unwrap();
    fs::write(blurb_path(f.source.path()), " \n\t").unwrap();
    assert_eq!(
        f.manager
            .apply(apply_request(&blurb_proposal, CompanionApplyIntent::Normal))
            .unwrap_err(),
        CompanionApplyFailure::SourceUnavailable {
            code: CompanionSourceFailureCode::SourceBlurbEmpty,
        }
    );
    fs::remove_file(blurb_path(f.source.path())).unwrap();
    assert_eq!(
        f.manager
            .apply(apply_request(&blurb_proposal, CompanionApplyIntent::Normal))
            .unwrap_err(),
        CompanionApplyFailure::SourceUnavailable {
            code: CompanionSourceFailureCode::SourceBlurbMissing,
        }
    );

    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let title_proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "New");
    f.store.publish_proposal(&title_proposal).unwrap();
    fs::write(metadata_path(f.source.path()), "other: no title\n").unwrap();
    assert_eq!(
        f.manager
            .apply(apply_request(&title_proposal, CompanionApplyIntent::Normal))
            .unwrap_err(),
        CompanionApplyFailure::SourceUnavailable {
            code: CompanionSourceFailureCode::SourceTitleMissing,
        }
    );
}

#[test]
fn original_source_can_apply_to_edition_owner() {
    let target_id = EditionId::new();
    let target = book(target_id);
    fs::write(metadata_path(target.path()), "title: Old\nother: keep\n").unwrap();

    let source = TempDir::new().unwrap();
    fs::write(source.path().join("manuscript.md"), "# Source\n").unwrap();
    let project =
        TranslationStore::initialize_source(&source.path().join("manuscript.md")).unwrap();
    fs::write(metadata_path(source.path()), "title: Source title\n").unwrap();

    let proposal = proposal_with_identity(
        CompanionSourceIdentity::Original {
            source_id: project.source_id,
        },
        CompanionTarget::Title,
        "Source title",
        "Old",
        "Titlu",
    );
    let store = Arc::new(LocalCompanionProposalStore::new(target.path()));
    store.publish_proposal(&proposal).unwrap();
    let manager = CompanionApplyManager::new(
        store,
        Arc::new(LocalTitleTarget::new(target.path())),
        Arc::new(LocalBlurbTarget::new(target.path())),
        Arc::new(LocalCompanionSourceReader::new(source.path()).unwrap()),
        target_id,
    );
    let record = manager
        .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
        .unwrap();
    assert_eq!(record.owner_edition, target_id);
    assert_eq!(
        fs::read_to_string(metadata_path(target.path())).unwrap(),
        "title: Titlu\nother: keep\n"
    );
}

#[test]
fn source_reader_identity_mismatch_is_typed_before_target_write() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "New");
    f.store.publish_proposal(&proposal).unwrap();
    let other_source_id = EditionId::new();
    let other_source = book(other_source_id);
    let manager = CompanionApplyManager::new(
        f.store.clone(),
        Arc::new(LocalTitleTarget::new(f.target.path())),
        Arc::new(LocalBlurbTarget::new(f.target.path())),
        Arc::new(LocalCompanionSourceReader::new(other_source.path()).unwrap()),
        f.target_id,
    );
    assert_eq!(
        manager
            .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
            .unwrap_err(),
        CompanionApplyFailure::InvalidApplyRequest {
            code: CompanionApplyRequestFailureCode::SourceIdentityMismatch,
        }
    );
    assert_eq!(
        fs::read_to_string(metadata_path(f.target.path())).unwrap(),
        "title: Old\nother: keep\n"
    );
}

#[derive(Debug)]
struct GuardProbeTarget {
    inner: Arc<dyn CompanionTargetResource>,
    store: Arc<dyn CompanionProposalStore>,
    saw_busy: Arc<std::sync::atomic::AtomicBool>,
}

impl CompanionTargetResource for GuardProbeTarget {
    fn target(&self) -> CompanionTarget {
        self.inner.target()
    }

    fn edition_id(
        &self,
    ) -> Result<EditionId, crate::resource_access::companion_target::CompanionTargetError> {
        self.inner.edition_id()
    }

    fn observe(
        &self,
    ) -> Result<
        CompanionTargetObservation,
        crate::resource_access::companion_target::CompanionTargetError,
    > {
        self.inner.observe()
    }

    fn write(
        &self,
        expected: &CompanionTargetBaseline,
        replacement: &CompanionTargetBaseline,
    ) -> Result<(), crate::resource_access::companion_target::CompanionTargetError> {
        match self.store.acquire_application_guard() {
            Err(CompanionStoreError::Busy) => {
                self.saw_busy
                    .store(true, std::sync::atomic::Ordering::SeqCst);
            }
            Err(error) => panic!("guard probe got a non-busy error: {error:?}"),
            Ok(_) => panic!("guard was not held during target write"),
        }
        self.inner.write(expected, replacement)
    }
}

#[test]
fn store_guard_is_held_across_target_write_and_read_back() {
    use crate::resource_access::companion_proposal_store::CompanionProposalStore;

    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "New");
    f.store.publish_proposal(&proposal).unwrap();
    let saw_busy = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let probe = Arc::new(GuardProbeTarget {
        inner: Arc::new(LocalTitleTarget::new(f.target.path())),
        store: f.store.clone(),
        saw_busy: saw_busy.clone(),
    });
    let manager = CompanionApplyManager::new(
        f.store.clone(),
        probe,
        Arc::new(LocalBlurbTarget::new(f.target.path())),
        Arc::new(LocalCompanionSourceReader::new(f.source.path()).unwrap()),
        f.target_id,
    );
    manager
        .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
        .unwrap();
    assert!(saw_busy.load(std::sync::atomic::Ordering::SeqCst));
}

#[test]
fn two_proposals_leave_one_record_and_the_loser_is_stale() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let first = proposal(
        f.source_id,
        CompanionTarget::Title,
        "Source",
        "Old",
        "First",
    );
    let second = proposal(
        f.source_id,
        CompanionTarget::Title,
        "Source",
        "Old",
        "Second",
    );
    f.store.publish_proposal(&first).unwrap();
    f.store.publish_proposal(&second).unwrap();
    f.manager
        .apply(apply_request(&first, CompanionApplyIntent::Normal))
        .unwrap();
    assert_eq!(f.store.read_applications(first.id).unwrap().len(), 1);
    assert_eq!(
        f.manager
            .apply(apply_request(&second, CompanionApplyIntent::Normal))
            .unwrap_err(),
        CompanionApplyFailure::StaleTarget
    );
    assert!(f.store.read_applications(second.id).unwrap().is_empty());
    assert_eq!(
        fs::read_to_string(metadata_path(f.target.path())).unwrap(),
        "title: First\nother: keep\n"
    );
}

#[test]
fn normal_with_baseline_equal_suggestion_writes_and_records_normal() {
    let f = fixture(CompanionTarget::Title, "Same", "Source");
    let proposal = proposal(
        f.source_id,
        CompanionTarget::Title,
        "Source",
        "Same",
        "Same",
    );
    f.store.publish_proposal(&proposal).unwrap();
    let record = f
        .manager
        .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
        .unwrap();
    assert_eq!(record.intent, CompanionApplyIntent::Normal);
    assert_eq!(
        fs::read_to_string(metadata_path(f.target.path())).unwrap(),
        "title: Same\nother: keep\n"
    );
}

#[test]
fn missing_title_metadata_is_target_ineligible_not_io() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "New");
    f.store.publish_proposal(&proposal).unwrap();
    fs::remove_file(metadata_path(f.target.path())).unwrap();
    assert_eq!(
        f.manager
            .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
            .unwrap_err(),
        CompanionApplyFailure::TargetIneligible {
            code: crate::utilities::companion_apply::CompanionTargetIneligibleCode::MetadataFileMissing,
        }
    );
    assert!(f.store.read_applications(proposal.id).unwrap().is_empty());
}

#[derive(Debug)]
struct CreateRaceTarget {
    inner: LocalBlurbTarget,
    path: std::path::PathBuf,
}

impl CompanionTargetResource for CreateRaceTarget {
    fn target(&self) -> CompanionTarget {
        CompanionTarget::Blurb
    }

    fn edition_id(
        &self,
    ) -> Result<EditionId, crate::resource_access::companion_target::CompanionTargetError> {
        self.inner.edition_id()
    }

    fn observe(
        &self,
    ) -> Result<
        CompanionTargetObservation,
        crate::resource_access::companion_target::CompanionTargetError,
    > {
        self.inner.observe()
    }

    fn write(
        &self,
        expected: &CompanionTargetBaseline,
        replacement: &CompanionTargetBaseline,
    ) -> Result<(), crate::resource_access::companion_target::CompanionTargetError> {
        fs::write(&self.path, "external").unwrap();
        self.inner.write(expected, replacement)
    }
}

#[test]
fn first_blurb_create_race_is_stale_and_leaves_external_bytes() {
    let f = fixture(CompanionTarget::Blurb, "", "Source blurb");
    fs::remove_file(blurb_path(f.target.path())).unwrap();
    let proposal = proposal(
        f.source_id,
        CompanionTarget::Blurb,
        "Source blurb",
        "",
        "New",
    );
    f.store.publish_proposal(&proposal).unwrap();
    let racing = Arc::new(CreateRaceTarget {
        inner: LocalBlurbTarget::new(f.target.path()),
        path: blurb_path(f.target.path()),
    });
    let manager = CompanionApplyManager::new(
        f.store.clone(),
        Arc::new(LocalTitleTarget::new(f.target.path())),
        racing,
        Arc::new(LocalCompanionSourceReader::new(f.source.path()).unwrap()),
        f.target_id,
    );
    assert_eq!(
        manager
            .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
            .unwrap_err(),
        CompanionApplyFailure::StaleTarget
    );
    assert_eq!(fs::read(blurb_path(f.target.path())).unwrap(), b"external");
    assert!(f.store.read_applications(proposal.id).unwrap().is_empty());
}

#[test]
fn store_and_target_owner_split_is_refused_before_read() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "New");
    f.store.publish_proposal(&proposal).unwrap();
    let other_id = EditionId::new();
    let other_book = book(other_id);
    let other_store = Arc::new(LocalCompanionProposalStore::new(other_book.path()));
    let manager = CompanionApplyManager::new(
        other_store,
        Arc::new(LocalTitleTarget::new(f.target.path())),
        Arc::new(LocalBlurbTarget::new(f.target.path())),
        Arc::new(LocalCompanionSourceReader::new(f.source.path()).unwrap()),
        f.target_id,
    );
    assert_eq!(
        manager
            .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
            .unwrap_err(),
        CompanionApplyFailure::InvalidApplyRequest {
            code: CompanionApplyRequestFailureCode::EditionMismatch,
        }
    );
    assert_eq!(
        fs::read_to_string(metadata_path(f.target.path())).unwrap(),
        "title: Old\nother: keep\n"
    );
}

#[derive(Debug)]
struct FailingAppendStore {
    inner: Arc<LocalCompanionProposalStore>,
}

impl CompanionProposalStore for FailingAppendStore {
    fn publish_proposal(&self, proposal: &CompanionProposal) -> Result<(), CompanionStoreError> {
        self.inner.publish_proposal(proposal)
    }

    fn read_proposal(
        &self,
        id: CompanionProposalId,
    ) -> Result<Option<CompanionProposal>, CompanionStoreError> {
        self.inner.read_proposal(id)
    }

    fn list_proposals(&self) -> Result<Vec<CompanionProposal>, CompanionStoreError> {
        self.inner.list_proposals()
    }

    fn append_application(
        &self,
        _proposal: &CompanionProposal,
        _record: &CompanionApplicationRecord,
    ) -> Result<(), CompanionStoreError> {
        Err(CompanionStoreError::Io("append failed".into()))
    }

    fn read_applications(
        &self,
        proposal: CompanionProposalId,
    ) -> Result<Vec<CompanionApplicationRecord>, CompanionStoreError> {
        self.inner.read_applications(proposal)
    }

    fn owner_edition(&self) -> Result<EditionId, CompanionStoreError> {
        self.inner.owner_edition()
    }

    fn acquire_application_guard(
        &self,
    ) -> Result<Box<dyn CompanionApplicationGuard + '_>, CompanionStoreError> {
        let inner = self.inner.acquire_application_guard()?;
        Ok(Box::new(FailingAppendGuard { inner }))
    }
}

struct FailingAppendGuard<'a> {
    inner: Box<dyn CompanionApplicationGuard + 'a>,
}

impl CompanionApplicationGuard for FailingAppendGuard<'_> {
    fn read_proposal(
        &self,
        id: CompanionProposalId,
    ) -> Result<Option<CompanionProposal>, CompanionStoreError> {
        self.inner.read_proposal(id)
    }

    fn read_applications(
        &self,
        proposal: CompanionProposalId,
    ) -> Result<Vec<CompanionApplicationRecord>, CompanionStoreError> {
        self.inner.read_applications(proposal)
    }

    fn append_application(
        &self,
        _proposal: &CompanionProposal,
        _record: &CompanionApplicationRecord,
    ) -> Result<(), CompanionStoreError> {
        Err(CompanionStoreError::Io("append failed".into()))
    }
}

#[test]
fn append_failure_after_write_reports_store_and_leaves_no_record() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "New");
    f.store.publish_proposal(&proposal).unwrap();
    let store = Arc::new(FailingAppendStore {
        inner: f.store.clone(),
    });
    let manager = CompanionApplyManager::new(
        store,
        Arc::new(LocalTitleTarget::new(f.target.path())),
        Arc::new(LocalBlurbTarget::new(f.target.path())),
        Arc::new(LocalCompanionSourceReader::new(f.source.path()).unwrap()),
        f.target_id,
    );
    assert_eq!(
        manager
            .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
            .unwrap_err(),
        CompanionApplyFailure::Store {
            kind: CompanionStoreFailureKind::Io,
        }
    );
    assert_eq!(
        fs::read_to_string(metadata_path(f.target.path())).unwrap(),
        "title: New\nother: keep\n"
    );
    assert!(f.store.read_applications(proposal.id).unwrap().is_empty());
}

#[test]
fn foreign_owner_application_is_refused_by_manager() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "New");
    f.store.publish_proposal(&proposal).unwrap();
    f.manager
        .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
        .unwrap();
    let path = f
        .target
        .path()
        .join(".iriebook/translation/companion/applications")
        .join(proposal.id.to_string());
    let entry = fs::read_dir(&path).unwrap().next().unwrap().unwrap().path();
    let mut value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&entry).unwrap()).unwrap();
    value["owner_edition"] = serde_json::to_value(EditionId::new()).unwrap();
    fs::write(&entry, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    assert_eq!(
        f.manager
            .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
            .unwrap_err(),
        CompanionApplyFailure::InvalidApplyRequest {
            code: CompanionApplyRequestFailureCode::EditionMismatch,
        }
    );
}

#[test]
fn reject_missing_proposal_is_store_missing_and_writes_nothing() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let before = fs::read(metadata_path(f.target.path())).unwrap();
    assert_eq!(
        f.manager.reject(CompanionProposalId::new()).unwrap_err(),
        CompanionApplyFailure::Store {
            kind: CompanionStoreFailureKind::Missing,
        }
    );
    assert_eq!(fs::read(metadata_path(f.target.path())).unwrap(), before);
}

#[test]
fn stray_killed_temp_file_does_not_wedge_crash_recovery() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "New");
    f.store.publish_proposal(&proposal).unwrap();
    let folder = f
        .target
        .path()
        .join(".iriebook/translation/companion/applications")
        .join(proposal.id.to_string());
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(".tmp-killed-write"), "partial").unwrap();

    let record = f
        .manager
        .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
        .unwrap();
    assert_eq!(record.applied_target, proposal.proposed_target());
    assert_eq!(f.store.read_applications(proposal.id).unwrap().len(), 1);
    assert_eq!(
        fs::read_to_string(metadata_path(f.target.path())).unwrap(),
        "title: New\nother: keep\n"
    );
    assert_eq!(
        f.manager
            .apply(apply_request(&proposal, CompanionApplyIntent::Normal))
            .unwrap_err(),
        CompanionApplyFailure::AlreadyApplied
    );
}

#[test]
fn reject_uses_owner_scope_and_wrong_owner_refuses() {
    let f = fixture(CompanionTarget::Title, "Old", "Source");
    let proposal = proposal(f.source_id, CompanionTarget::Title, "Source", "Old", "New");
    f.store.publish_proposal(&proposal).unwrap();
    let wrong_owner = CompanionApplyManager::new(
        f.store.clone(),
        Arc::new(LocalTitleTarget::new(f.target.path())),
        Arc::new(LocalBlurbTarget::new(f.target.path())),
        Arc::new(LocalCompanionSourceReader::new(f.source.path()).unwrap()),
        EditionId::new(),
    );
    let before = fs::read(metadata_path(f.target.path())).unwrap();
    assert_eq!(
        wrong_owner.reject(proposal.id).unwrap_err(),
        CompanionApplyFailure::InvalidApplyRequest {
            code: CompanionApplyRequestFailureCode::EditionMismatch,
        }
    );
    assert_eq!(fs::read(metadata_path(f.target.path())).unwrap(), before);
}
