//! Portable editorial-state schema. Snapshot references are content-addressed,
//! strictly validated filenames rather than arbitrary paths.

use super::{
    hash::{is_lowercase_sha256, sha256_hex},
    translation::{EditionId, SourceId},
    translation_chapters::{ChapterId, SectionKind},
};
use anyhow::{Result, ensure};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Hash-verified immutable text supplied to pure editorial algorithms.
pub type SnapshotContents = std::collections::HashMap<SnapshotId, String>;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SnapshotId(String);

impl SnapshotId {
    pub fn for_text(text: &str) -> Self {
        Self(sha256_hex(text))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SnapshotId {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self> {
        ensure!(
            is_lowercase_sha256(&value),
            "Snapshot reference must be a lowercase SHA-256 content hash"
        );
        Ok(Self(value))
    }
}

impl From<SnapshotId> for String {
    fn from(value: SnapshotId) -> Self {
        value.0
    }
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub id: SnapshotId,
    pub text: String,
}

impl Snapshot {
    pub fn new(text: String) -> Self {
        Self {
            id: SnapshotId::for_text(&text),
            text,
        }
    }
}

/// One editorial acceptance fact, shared by the workspace and readiness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcceptanceState {
    NotAccepted,
    Current,
    Edited,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChapterAcceptance {
    pub acceptance_id: Uuid,
    pub accepted_at: DateTime<Utc>,
    pub source_manuscript: SnapshotId,
    pub source: SnapshotId,
    pub translation: SnapshotId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditorialChapter {
    pub id: ChapterId,
    pub kind: SectionKind,
    pub heading: Option<String>,
    pub source: SnapshotId,
    /// Absent in original records: use EditorialState::source. New untranslated
    /// chapters capture their own full manuscript without rebasing older wording.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captured_manuscript: Option<SnapshotId>,
    pub working: SnapshotId,
    pub acceptances: Vec<ChapterAcceptance>,
    /// Explicit source-change resolutions. Empty on records written before M5.2.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_resolutions: Vec<super::source_evolution::SourceResolution>,
    /// Publication retirement decision. Only retained chapters are eligible in M5.7.
    /// Retired chapters keep all snapshots and acceptance history but are excluded from
    /// the publication manuscript.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub retired: bool,
}

/// The whole-book text that lives outside the manuscript: title, series,
/// rights, blurb, copyright page and custom cover variables, rendered as one
/// editable chapter. It is deliberately not an `EditorialChapter`: it never
/// contributes to the publication manuscript or source partition, and its
/// acceptance also writes the edition's metadata files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MetadataChapter {
    pub id: ChapterId,
    pub source: SnapshotId,
    pub working: SnapshotId,
    pub acceptances: Vec<ChapterAcceptance>,
    /// The projection currently written to the edition files, used as the conflict
    /// baseline. Seeded with the source projection at creation, kept through an
    /// original-book refresh, and replaced by each acceptance. Absent only on
    /// chapters created before the baseline was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied: Option<SnapshotId>,
}

impl MetadataChapter {
    /// The metadata chapter carries the same acceptance fact as a manuscript
    /// chapter, even though it never joins the publication manuscript.
    pub fn acceptance_state(&self) -> AcceptanceState {
        match self.acceptances.last() {
            None => AcceptanceState::NotAccepted,
            Some(acceptance) if acceptance.translation == self.working => AcceptanceState::Current,
            Some(_) => AcceptanceState::Edited,
        }
    }
}

impl EditorialChapter {
    /// The one publication predicate. `retained` says why the chapter survived a source
    /// reconciliation; `retired` says whether it is published. They are separate facts.
    pub fn is_published(&self) -> bool {
        !self.retired
    }

    /// The source snapshot the accepted translation is current against. This is the
    /// last acceptance's source, or the captured chapter source when no acceptance
    /// exists. Coverage, transition policy, and projections must read this one fact,
    /// not infer it from `source` independently.
    pub fn covered_source(&self) -> &SnapshotId {
        self.acceptances
            .last()
            .map_or(&self.source, |acceptance| &acceptance.source)
    }

    /// One acceptance fact: no acceptance, current accepted wording, or edited since it.
    pub fn acceptance_state(&self) -> AcceptanceState {
        match self.acceptances.last() {
            None => AcceptanceState::NotAccepted,
            Some(acceptance) if acceptance.translation == self.working => AcceptanceState::Current,
            Some(_) => AcceptanceState::Edited,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditorialState {
    pub format_version: u32,
    pub edition_id: EditionId,
    pub source_id: SourceId,
    pub revision: Uuid,
    pub source: SnapshotId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_structure: Option<super::source_structure::AdoptedSourceStructure>,
    pub manuscript: SnapshotId,
    pub chapters: Vec<EditorialChapter>,
    /// Absent on editions created before the metadata chapter existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<MetadataChapter>,
}

impl EditorialState {
    /// Flatten schema references for storage integrity checks. No policy or
    /// correspondence decisions: adapters only read and hash these immutable refs.
    pub fn snapshot_references(&self) -> Vec<&SnapshotId> {
        let mut refs = vec![&self.source, &self.manuscript];
        if let Some(metadata) = &self.metadata {
            refs.extend([&metadata.source, &metadata.working]);
            refs.extend(metadata.applied.iter());
            for accepted in &metadata.acceptances {
                refs.extend([
                    &accepted.source_manuscript,
                    &accepted.source,
                    &accepted.translation,
                ]);
            }
        }
        if let Some(structure) = &self.source_structure {
            refs.push(&structure.source);
            for chapter in structure.chapters.iter().chain(&structure.retained) {
                refs.extend([&chapter.source, &chapter.manuscript]);
            }
        }
        for chapter in &self.chapters {
            refs.extend(chapter.captured_manuscript.iter());
            refs.extend([&chapter.source, &chapter.working]);
            for accepted in &chapter.acceptances {
                refs.extend([
                    &accepted.source_manuscript,
                    &accepted.source,
                    &accepted.translation,
                ]);
            }
            refs.extend(
                chapter
                    .source_resolutions
                    .iter()
                    .map(super::source_evolution::SourceResolution::working),
            );
        }
        refs
    }

    /// The last adopted descriptor for one identity, with whether it is retained. Active
    /// descriptors take precedence; retained descriptors are considered only when no active
    /// descriptor exists. Adoption prevents overlap today, but the precedence is explicit so a
    /// hand-edited or future state cannot silently change the answer. `None` means no explicit
    /// observation exists; consumers decide whether that is unknown or no-change rather than
    /// inferring an observation from the captured source.
    pub fn observed_descriptor(
        &self,
        id: ChapterId,
    ) -> Option<(&super::source_structure::ObservedSourceChapter, bool)> {
        let structure = self.source_structure.as_ref()?;
        if let Some(descriptor) = structure
            .chapters
            .iter()
            .find(|descriptor| descriptor.id == id)
        {
            return Some((descriptor, false));
        }
        structure
            .retained
            .iter()
            .find(|descriptor| descriptor.id == id)
            .map(|descriptor| (descriptor, true))
    }

    /// Data-only view of the last adopted descriptors, or the original capture.
    pub fn source_descriptors(&self) -> Vec<super::source_structure::ObservedSourceChapter> {
        if let Some(structure) = &self.source_structure {
            structure
                .chapters
                .iter()
                .chain(&structure.retained)
                .cloned()
                .collect()
        } else {
            self.chapters
                .iter()
                .map(|chapter| super::source_structure::ObservedSourceChapter {
                    id: chapter.id,
                    kind: chapter.kind,
                    heading: chapter.heading.clone(),
                    source: chapter.source.clone(),
                    manuscript: chapter
                        .captured_manuscript
                        .clone()
                        .unwrap_or_else(|| self.source.clone()),
                })
                .collect()
        }
    }
}

/// Durable transaction intent, published only after all referenced snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingEditorialWrite {
    pub format_version: u32,
    pub previous: Option<EditorialState>,
    pub next: EditorialState,
    /// Only explicit Refresh resolution may replace a captured external revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_manuscript: Option<SnapshotId>,
}

pub struct EditorialChapterText {
    pub id: ChapterId,
    pub source: String,
    pub working: String,
    pub edited_since_acceptance: bool,
    pub retained: bool,
    pub retired: bool,
    /// Compares the last adopted observation, not the live filesystem. Accepting
    /// wording never clears this difference from its captured translation source.
    pub observed_source_differs: bool,
}

pub struct EditorialWorkspace {
    pub state: EditorialState,
    pub chapters: Vec<EditorialChapterText>,
    pub metadata: Option<EditorialChapterText>,
}
