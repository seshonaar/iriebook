use super::*;
use crate::utilities::companion_proposal::{
    CompanionApplyIntent, CompanionModelIdentity, CompanionPromptIdentity, CompanionProvenance,
    CompanionSourceSnapshot, CompanionTarget, CompanionTargetBaseline,
};
use chrono::Utc;
use std::fs;
use tempfile::TempDir;

fn proposal(target: CompanionTarget, source: &str, proposed: &str) -> CompanionProposal {
    let prompt = CompanionPromptIdentity {
        policy_version: 1,
        prompt_digest: "digest".into(),
        target,
        source_language: "ro".into(),
        target_language: "en".into(),
        review_language: "en".into(),
    };
    let provenance = CompanionProvenance {
        source_edition: crate::utilities::translation::EditionId::new(),
        source_language: "ro".into(),
        target_language: "en".into(),
        review_language: "en".into(),
        source: CompanionSourceSnapshot::new(source),
        target_baseline: CompanionTargetBaseline::from_text(target, source),
        prompt,
        model: CompanionModelIdentity {
            provider: "stub".into(),
            model: "local".into(),
        },
        created_at: Utc::now(),
    };
    CompanionProposal::new(CompanionProposalId::new(), target, provenance, proposed).unwrap()
}

fn store(temp: &TempDir) -> LocalCompanionProposalStore {
    let book = temp.path().join("book");
    fs::create_dir_all(&book).unwrap();
    LocalCompanionProposalStore::new(book)
}

fn record(proposal: &CompanionProposal) -> CompanionApplicationRecord {
    CompanionApplicationRecord {
        format_version: crate::utilities::companion_proposal::COMPANION_APPLICATION_FORMAT_VERSION,
        id: crate::utilities::companion_proposal::CompanionApplicationId::new(),
        proposal: proposal.id,
        intent: CompanionApplyIntent::Normal,
        pre_apply_target: proposal.provenance.target_baseline.clone(),
        applied_target: proposal.proposed_target(),
        applied_structure: proposal.proposed_structure.clone(),
        source_sha256: proposal.provenance.source.sha256.clone(),
        applied_at: Utc::now(),
    }
}

#[test]
fn proposal_round_trip_and_immutability() {
    let temp = TempDir::new().unwrap();
    let store = store(&temp);
    let proposal = proposal(CompanionTarget::Blurb, "source", "translated");
    store.publish_proposal(&proposal).unwrap();
    assert_eq!(
        store.read_proposal(proposal.id).unwrap(),
        Some(proposal.clone())
    );
    assert_eq!(
        store.publish_proposal(&proposal).unwrap_err(),
        CompanionStoreError::Immutable
    );
}

#[test]
fn missing_and_corrupt_proposals_are_typed() {
    let temp = TempDir::new().unwrap();
    let store = store(&temp);
    let missing = CompanionProposalId::new();
    assert!(store.read_proposal(missing).unwrap().is_none());

    let proposal = proposal(CompanionTarget::Title, "Title", "Titlu");
    store.publish_proposal(&proposal).unwrap();
    let path = temp
        .path()
        .join("book/.iriebook/translation/companion/proposals")
        .join(format!("{}.json", proposal.id));
    fs::write(&path, "not json").unwrap();
    assert!(matches!(
        store.read_proposal(proposal.id).unwrap_err(),
        CompanionStoreError::Corrupt(_)
    ));
}

#[test]
fn application_is_append_only_and_unique() {
    let temp = TempDir::new().unwrap();
    let store = store(&temp);
    let proposal = proposal(CompanionTarget::Blurb, "source", "translated");
    store.publish_proposal(&proposal).unwrap();
    let record = record(&proposal);
    store.append_application(&proposal, &record).unwrap();
    assert_eq!(
        store.read_applications(proposal.id).unwrap(),
        vec![record.clone()]
    );
    assert_eq!(
        store.append_application(&proposal, &record).unwrap_err(),
        CompanionStoreError::AlreadyApplied
    );
}

#[derive(Debug, Default)]
struct MemoryCompanionStore {
    proposals: std::sync::Mutex<std::collections::HashMap<CompanionProposalId, CompanionProposal>>,
    applications: std::sync::Mutex<
        std::collections::HashMap<CompanionProposalId, Vec<CompanionApplicationRecord>>,
    >,
}

impl CompanionProposalStore for MemoryCompanionStore {
    fn publish_proposal(&self, proposal: &CompanionProposal) -> Result<(), CompanionStoreError> {
        proposal.validate()?;
        let mut proposals = self.proposals.lock().unwrap();
        if proposals.insert(proposal.id, proposal.clone()).is_some() {
            return Err(CompanionStoreError::Immutable);
        }
        Ok(())
    }

    fn read_proposal(
        &self,
        id: CompanionProposalId,
    ) -> Result<Option<CompanionProposal>, CompanionStoreError> {
        Ok(self.proposals.lock().unwrap().get(&id).cloned())
    }

    fn append_application(
        &self,
        proposal: &CompanionProposal,
        record: &CompanionApplicationRecord,
    ) -> Result<(), CompanionStoreError> {
        record.validate(proposal)?;
        let mut applications = self.applications.lock().unwrap();
        let records = applications.entry(proposal.id).or_default();
        if !records.is_empty() {
            return Err(CompanionStoreError::AlreadyApplied);
        }
        records.push(record.clone());
        Ok(())
    }

    fn read_applications(
        &self,
        proposal: CompanionProposalId,
    ) -> Result<Vec<CompanionApplicationRecord>, CompanionStoreError> {
        Ok(self
            .applications
            .lock()
            .unwrap()
            .get(&proposal)
            .cloned()
            .unwrap_or_default())
    }
}

#[test]
fn in_memory_adapter_matches_the_store_contract() {
    let store = MemoryCompanionStore::default();
    let proposal = proposal(CompanionTarget::Title, "Title", "Titlu");
    store.publish_proposal(&proposal).unwrap();
    assert_eq!(
        store.read_proposal(proposal.id).unwrap(),
        Some(proposal.clone())
    );
    assert_eq!(
        store.publish_proposal(&proposal).unwrap_err(),
        CompanionStoreError::Immutable
    );
    let record = record(&proposal);
    store.append_application(&proposal, &record).unwrap();
    assert_eq!(store.read_applications(proposal.id).unwrap(), vec![record]);
}
