use super::*;
use crate::{
    resource_access::translation_store::TranslationStore,
    utilities::{
        companion_proposal::{
            CompanionApplyIntent, CompanionModelIdentity, CompanionPromptIdentity,
            CompanionProvenance, CompanionSourceIdentity, CompanionSourceSnapshot, CompanionTarget,
            CompanionTargetBaseline,
        },
        translation::{EditionId, EditionManifest, SourceId},
    },
};
use chrono::Utc;
use std::fs;
use tempfile::TempDir;
use uuid::Uuid;

fn owner() -> EditionId {
    EditionId::from_uuid(Uuid::from_u128(7))
}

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
        source_identity: CompanionSourceIdentity::Edition {
            edition_id: crate::utilities::translation::EditionId::new(),
        },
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
        reserved_output_tokens: 1024,
        reasoning_effort: None,
        created_at: Utc::now(),
    };
    CompanionProposal::new(CompanionProposalId::new(), target, provenance, proposed).unwrap()
}

fn store(temp: &TempDir) -> LocalCompanionProposalStore {
    let book = temp.path().join("book");
    fs::create_dir_all(&book).unwrap();
    fs::write(book.join("manuscript.md"), "# Book\n").unwrap();
    let mut edition =
        EditionManifest::new(SourceId::from_uuid(Uuid::from_u128(3)), "Book", "ro", "en").unwrap();
    edition.edition_id = owner();
    edition.validate().unwrap();
    TranslationStore::create_edition(&book, &edition).unwrap();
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
        owner_edition: owner(),
        source: proposal.provenance.source.clone(),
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
fn v1_proposal_is_refused_as_unsupported_not_corrupt() {
    let temp = TempDir::new().unwrap();
    let store = store(&temp);
    let proposal = proposal(CompanionTarget::Blurb, "source", "translated");
    let proposals = temp
        .path()
        .join("book/.iriebook/translation/companion/proposals");
    fs::create_dir_all(&proposals).unwrap();
    let path = proposals.join(format!("{}.json", proposal.id));

    // Hand-written v1: it lacks the v2 generation fields, so a typed deserialize would have
    // produced Corrupt. The raw version peek must report the unsupported version instead.
    let mut value = serde_json::to_value(&proposal).unwrap();
    value["format_version"] = serde_json::json!(1);
    value["provenance"]
        .as_object_mut()
        .unwrap()
        .remove("reserved_output_tokens");
    value["provenance"]
        .as_object_mut()
        .unwrap()
        .remove("reasoning_effort");
    let fixture = serde_json::to_string(&value).unwrap();
    fs::write(&path, &fixture).unwrap();

    assert_eq!(
        store.read_proposal(proposal.id).unwrap_err(),
        CompanionStoreError::UnsupportedFormat(1)
    );
    assert_eq!(
        store
            .append_application(&proposal, &record(&proposal))
            .unwrap_err(),
        CompanionStoreError::UnsupportedFormat(1)
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), fixture);
    assert!(
        !temp
            .path()
            .join("book/.iriebook/translation/companion/applications")
            .join(proposal.id.to_string())
            .exists()
    );
}

#[test]
fn listing_is_ordered_and_ignores_non_json_residue() {
    let temp = TempDir::new().unwrap();
    let store = store(&temp);
    assert!(store.list_proposals().unwrap().is_empty());

    let now = Utc::now();
    let mut oldest = proposal(CompanionTarget::Blurb, "source", "oldest");
    oldest.provenance.created_at = now - chrono::Duration::seconds(30);
    let mut middle = proposal(CompanionTarget::Blurb, "source", "middle");
    middle.provenance.created_at = now - chrono::Duration::seconds(10);
    let mut newest = proposal(CompanionTarget::Blurb, "source", "newest");
    newest.provenance.created_at = now;
    for proposal in [&oldest, &middle, &newest] {
        store.publish_proposal(proposal).unwrap();
    }
    let proposals = store.list_proposals().unwrap();
    assert_eq!(proposals.len(), 3);
    assert_eq!(proposals[0].id, newest.id);
    assert_eq!(proposals[2].id, oldest.id);

    let proposals_folder = temp
        .path()
        .join("book/.iriebook/translation/companion/proposals");
    fs::write(proposals_folder.join(".tmp-killed"), "not json").unwrap();
    fs::write(proposals_folder.join("notes.txt"), "not json").unwrap();
    assert_eq!(store.list_proposals().unwrap().len(), 3);
}

#[test]
fn listing_is_all_or_nothing_when_a_record_is_bad() {
    let temp = TempDir::new().unwrap();
    let store = store(&temp);
    let valid = proposal(CompanionTarget::Blurb, "source", "valid");
    store.publish_proposal(&valid).unwrap();
    let proposals_folder = temp
        .path()
        .join("book/.iriebook/translation/companion/proposals");
    fs::write(proposals_folder.join("corrupt.json"), "not json").unwrap();

    assert!(matches!(
        store.list_proposals(),
        Err(CompanionStoreError::Corrupt(_))
    ));

    fs::remove_file(proposals_folder.join("corrupt.json")).unwrap();
    let mut v2 = serde_json::to_value(&valid).unwrap();
    v2["format_version"] = serde_json::json!(2);
    fs::write(
        proposals_folder.join(format!("{}.json", CompanionProposalId::new())),
        serde_json::to_string(&v2).unwrap(),
    )
    .unwrap();
    assert_eq!(
        store.list_proposals().unwrap_err(),
        CompanionStoreError::UnsupportedFormat(2)
    );
}

#[test]
fn v2_proposal_is_refused_as_unsupported_not_corrupt() {
    let temp = TempDir::new().unwrap();
    let store = store(&temp);
    let proposal = proposal(CompanionTarget::Blurb, "source", "translated");
    let proposals = temp
        .path()
        .join("book/.iriebook/translation/companion/proposals");
    fs::create_dir_all(&proposals).unwrap();
    let path = proposals.join(format!("{}.json", proposal.id));
    let mut value = serde_json::to_value(&proposal).unwrap();
    value["format_version"] = serde_json::json!(2);
    let fixture = serde_json::to_string(&value).unwrap();
    fs::write(&path, &fixture).unwrap();

    assert_eq!(
        store.read_proposal(proposal.id).unwrap_err(),
        CompanionStoreError::UnsupportedFormat(2)
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), fixture);
    assert!(
        !temp
            .path()
            .join("book/.iriebook/translation/companion/applications")
            .join(proposal.id.to_string())
            .exists()
    );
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
        if proposals.contains_key(&proposal.id) {
            return Err(CompanionStoreError::Immutable);
        }
        proposals.insert(proposal.id, proposal.clone());
        Ok(())
    }

    fn read_proposal(
        &self,
        id: CompanionProposalId,
    ) -> Result<Option<CompanionProposal>, CompanionStoreError> {
        Ok(self.proposals.lock().unwrap().get(&id).cloned())
    }

    fn list_proposals(&self) -> Result<Vec<CompanionProposal>, CompanionStoreError> {
        let mut proposals: Vec<_> = self.proposals.lock().unwrap().values().cloned().collect();
        proposals.sort_by(|left, right| {
            right
                .provenance
                .created_at
                .cmp(&left.provenance.created_at)
                .then_with(|| left.id.to_string().cmp(&right.id.to_string()))
        });
        Ok(proposals)
    }

    fn append_application(
        &self,
        proposal: &CompanionProposal,
        record: &CompanionApplicationRecord,
    ) -> Result<(), CompanionStoreError> {
        let stored = self
            .proposals
            .lock()
            .unwrap()
            .get(&proposal.id)
            .cloned()
            .ok_or(CompanionStoreError::Missing)?;
        stored.validate()?;
        if stored != *proposal {
            return Err(CompanionStoreError::Corrupt(
                "caller proposal does not match the persisted proposal".into(),
            ));
        }
        record.validate(&stored)?;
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
        if !self.proposals.lock().unwrap().contains_key(&proposal) {
            return Err(CompanionStoreError::Missing);
        }
        Ok(self
            .applications
            .lock()
            .unwrap()
            .get(&proposal)
            .cloned()
            .unwrap_or_default())
    }

    fn owner_edition(&self) -> Result<EditionId, CompanionStoreError> {
        Ok(owner())
    }

    fn acquire_application_guard(
        &self,
    ) -> Result<Box<dyn CompanionApplicationGuard + '_>, CompanionStoreError> {
        Ok(Box::new(MemoryGuard { store: self }))
    }
}

struct MemoryGuard<'a> {
    store: &'a MemoryCompanionStore,
}

impl CompanionApplicationGuard for MemoryGuard<'_> {
    fn read_proposal(
        &self,
        id: CompanionProposalId,
    ) -> Result<Option<CompanionProposal>, CompanionStoreError> {
        self.store.read_proposal(id)
    }

    fn read_applications(
        &self,
        proposal: CompanionProposalId,
    ) -> Result<Vec<CompanionApplicationRecord>, CompanionStoreError> {
        self.store.read_applications(proposal)
    }

    fn append_application(
        &self,
        proposal: &CompanionProposal,
        record: &CompanionApplicationRecord,
    ) -> Result<(), CompanionStoreError> {
        self.store.append_application(proposal, record)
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

#[test]
fn append_refuses_corrupt_or_mismatched_persisted_proposal() {
    let temp = TempDir::new().unwrap();
    let local_store = store(&temp);
    let proposal_two = proposal(CompanionTarget::Blurb, "source", "translated");
    local_store.publish_proposal(&proposal_two).unwrap();
    let path = temp
        .path()
        .join("book/.iriebook/translation/companion/proposals")
        .join(format!("{}.json", proposal_two.id));
    fs::write(&path, "not json").unwrap();
    assert!(matches!(
        local_store
            .append_application(&proposal_two, &record(&proposal_two))
            .unwrap_err(),
        CompanionStoreError::Corrupt(_)
    ));

    let temp = TempDir::new().unwrap();
    let local_store = store(&temp);
    let proposal_two = proposal(CompanionTarget::Blurb, "source", "translated");
    local_store.publish_proposal(&proposal_two).unwrap();
    let mut other = proposal_two.clone();
    other.proposed_text = "other".into();
    other.proposed_structure =
        crate::utilities::companion_proposal::ProtectedStructure::extract("other");
    other.validate().unwrap();
    assert!(matches!(
        local_store
            .append_application(&other, &record(&proposal_two))
            .unwrap_err(),
        CompanionStoreError::Corrupt(_)
    ));
}

#[test]
fn corrupt_application_record_is_typed() {
    let temp = TempDir::new().unwrap();
    let store = store(&temp);
    let proposal = proposal(CompanionTarget::Blurb, "source", "translated");
    store.publish_proposal(&proposal).unwrap();
    let record = record(&proposal);
    store.append_application(&proposal, &record).unwrap();
    let path = temp
        .path()
        .join("book/.iriebook/translation/companion/applications")
        .join(proposal.id.to_string())
        .join(format!("{}.json", record.id));
    fs::write(path, "not json").unwrap();
    assert!(matches!(
        store.read_applications(proposal.id).unwrap_err(),
        CompanionStoreError::Corrupt(_)
    ));
}

#[test]
fn fake_store_duplicate_does_not_replace_and_append_requires_proposal() {
    let store = MemoryCompanionStore::default();
    let first = proposal(CompanionTarget::Title, "Title", "Titlu");
    store.publish_proposal(&first).unwrap();
    let mut other = first.clone();
    other.proposed_text = "Alt titlu".into();
    other.proposed_structure =
        crate::utilities::companion_proposal::ProtectedStructure::extract("Alt titlu");
    other.validate().unwrap();
    assert_eq!(
        store.publish_proposal(&other).unwrap_err(),
        CompanionStoreError::Immutable
    );
    assert_eq!(store.read_proposal(first.id).unwrap(), Some(first.clone()));

    let missing = proposal(CompanionTarget::Title, "Title", "Titlu");
    assert_eq!(
        store
            .append_application(&missing, &record(&missing))
            .unwrap_err(),
        CompanionStoreError::Missing
    );
}

#[test]
fn read_applications_distinguishes_missing_proposal() {
    let temp = TempDir::new().unwrap();
    let store = store(&temp);
    assert_eq!(
        store
            .read_applications(CompanionProposalId::new())
            .unwrap_err(),
        CompanionStoreError::Missing
    );
    let memory = MemoryCompanionStore::default();
    assert_eq!(
        memory
            .read_applications(CompanionProposalId::new())
            .unwrap_err(),
        CompanionStoreError::Missing
    );
}

#[test]
fn foreign_owner_application_is_refused_on_read_and_append() {
    let temp = TempDir::new().unwrap();
    let store = store(&temp);
    let proposal = proposal(CompanionTarget::Blurb, "source", "translated");
    store.publish_proposal(&proposal).unwrap();
    let record = record(&proposal);
    store.append_application(&proposal, &record).unwrap();
    let path = temp
        .path()
        .join("book/.iriebook/translation/companion/applications")
        .join(proposal.id.to_string())
        .join(format!("{}.json", record.id));
    let mut value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    value["owner_edition"] =
        serde_json::to_value(EditionId::from_uuid(Uuid::from_u128(99))).unwrap();
    fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();

    assert_eq!(
        store.read_applications(proposal.id).unwrap_err(),
        CompanionStoreError::OwnerEditionMismatch
    );
    assert_eq!(
        store.append_application(&proposal, &record).unwrap_err(),
        CompanionStoreError::OwnerEditionMismatch
    );
}

#[test]
fn v1_application_is_refused_on_read_and_append() {
    let temp = TempDir::new().unwrap();
    let store = store(&temp);
    let proposal = proposal(CompanionTarget::Blurb, "source", "translated");
    store.publish_proposal(&proposal).unwrap();
    let record = record(&proposal);
    let folder = temp
        .path()
        .join("book/.iriebook/translation/companion/applications")
        .join(proposal.id.to_string());
    fs::create_dir_all(&folder).unwrap();
    let mut value = serde_json::to_value(&record).unwrap();
    value["format_version"] = serde_json::json!(1);
    value.as_object_mut().unwrap().remove("owner_edition");
    let fixture = serde_json::to_vec_pretty(&value).unwrap();
    fs::write(folder.join(format!("{}.json", record.id)), &fixture).unwrap();

    assert_eq!(
        store.read_applications(proposal.id).unwrap_err(),
        CompanionStoreError::UnsupportedFormat(1)
    );
    assert_eq!(
        store.append_application(&proposal, &record).unwrap_err(),
        CompanionStoreError::UnsupportedFormat(1)
    );
}

#[test]
fn stray_non_json_application_entry_does_not_wedge_append() {
    let temp = TempDir::new().unwrap();
    let store = store(&temp);
    let proposal = proposal(CompanionTarget::Blurb, "source", "translated");
    store.publish_proposal(&proposal).unwrap();
    let folder = temp
        .path()
        .join("book/.iriebook/translation/companion/applications")
        .join(proposal.id.to_string());
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(".tmp-killed-write"), "partial").unwrap();

    let record = record(&proposal);
    store.append_application(&proposal, &record).unwrap();
    assert_eq!(store.read_applications(proposal.id).unwrap(), vec![record]);
    assert!(folder.join(".tmp-killed-write").exists());
}
