//! Pure publication-readiness projection and canonical fingerprint.
//!
//! Readiness is advisory. It composes editorial acceptance, source coverage, content shape,
//! and language support; it never publishes, reads files, or decides to block.

use crate::utilities::{
    assessment::Verdict,
    editorial::{AcceptanceState, EditorialState, SnapshotContents},
    hash::sha256_hex,
    publication_context::PublicationContext,
    publication_language::{LanguageSupport, PublicationLanguageSummary},
    source_coverage::{ChapterSourceCoverage, SourceCoverageReport, SourceCoverageStatus},
    translation_chapters::ChapterId,
};
use serde::{Deserialize, Serialize};

pub const READINESS_POLICY_VERSION: &str = "publication_readiness/v1";

/// Stable readiness fact codes. These are not prose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadinessFactCode {
    ChapterNotAccepted,
    EditedSinceAcceptance,
    UnresolvedSourceChange,
    StaleSourceCoverage,
    UnknownSourceCoverage,
    EmptyPublicationContent,
    GenericLanguageProfile,
    RetainedPendingDecision,
    AssessmentInfo,
}

impl ReadinessFactCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ChapterNotAccepted => "chapter_not_accepted",
            Self::EditedSinceAcceptance => "edited_since_acceptance",
            Self::UnresolvedSourceChange => "unresolved_source_change",
            Self::StaleSourceCoverage => "stale_source_coverage",
            Self::UnknownSourceCoverage => "unknown_source_coverage",
            Self::EmptyPublicationContent => "empty_publication_content",
            Self::GenericLanguageProfile => "generic_language_profile",
            Self::RetainedPendingDecision => "retained_pending_decision",
            Self::AssessmentInfo => "assessment_info",
        }
    }
}

/// Named readiness limitations. Constant policy metadata, never fingerprinted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadinessLimitation {
    ReadinessExcludesMarkdownStructure,
}

/// Optional assessment information. Never part of the fingerprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssessmentInfo {
    pub verdict: Option<Verdict>,
    pub stale: bool,
}

/// One chapter in the readiness view. Retired chapters are excluded markers only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterReadiness {
    pub chapter: ChapterId,
    pub published: bool,
    pub excluded: bool,
    pub retained: bool,
    pub acceptance: Option<AcceptanceState>,
    pub source_status: Option<SourceCoverageStatus>,
    pub affected: bool,
    pub unresolved_change_ids: Vec<String>,
    pub facts: Vec<ReadinessFactCode>,
}

/// The advisory readiness projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicationReadiness {
    pub edition_id: String,
    pub source_id: String,
    pub language: PublicationLanguageSummary,
    pub chapters: Vec<ChapterReadiness>,
    pub retained_pending_decision: Vec<ChapterId>,
    pub assessment: Option<AssessmentInfo>,
    pub empty_publication_content: bool,
    pub facts: Vec<ReadinessFactCode>,
    pub limitations: Vec<ReadinessLimitation>,
    pub fingerprint: ReadinessFingerprint,
}

/// Canonical, recomputed readiness fingerprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ReadinessFingerprint(String);

impl ReadinessFingerprint {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Rehydrate a persisted fingerprint. Callers must treat it as an opaque value.
    pub fn from_hex(value: impl Into<String>) -> Self {
        Self(value.into())
    }
}

/// One canonical evidence bundle. Callers must build coverage from the same state/contents.
pub struct ReadinessEvidence<'a> {
    pub state: &'a EditorialState,
    pub contents: &'a SnapshotContents,
    pub coverage: &'a SourceCoverageReport,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ReadinessError {
    #[error("missing publication manuscript snapshot {0}")]
    MissingManuscript(String),
    #[error("missing working snapshot {snapshot} for chapter {chapter}")]
    MissingChapterSnapshot { chapter: String, snapshot: String },
    #[error("coverage report has no entry for chapter {0}")]
    MissingCoverage(String),
    #[error("coverage report has an entry for unknown chapter {0}")]
    ExtraCoverage(String),
    #[error("coverage report has duplicate entries for chapter {0}")]
    DuplicateCoverage(String),
    #[error("readiness context does not match the editorial evidence")]
    ContextMismatch,
    #[error("missing referenced snapshot {0}")]
    MissingSnapshot(String),
    #[error("readiness evidence could not be loaded: {0}")]
    Evidence(String),
}

impl<'a> ReadinessEvidence<'a> {
    pub fn new(
        state: &'a EditorialState,
        contents: &'a SnapshotContents,
        coverage: &'a SourceCoverageReport,
    ) -> Self {
        Self {
            state,
            contents,
            coverage,
        }
    }

    pub fn project(
        &self,
        context: &PublicationContext,
        assessment: Option<AssessmentInfo>,
    ) -> Result<PublicationReadiness, ReadinessError> {
        self.project_inner(context, assessment)
    }

    fn project_inner(
        &self,
        context: &PublicationContext,
        assessment: Option<AssessmentInfo>,
    ) -> Result<PublicationReadiness, ReadinessError> {
        let matches_state = matches!(
            &context.identity,
            crate::utilities::publication_context::PublicationIdentity::Edition {
                edition_id,
                source_id,
                ..
            } if *edition_id == self.state.edition_id && *source_id == self.state.source_id
        );
        if !matches_state {
            return Err(ReadinessError::ContextMismatch);
        }
        let manuscript = self.contents.get(&self.state.manuscript).ok_or_else(|| {
            ReadinessError::MissingManuscript(self.state.manuscript.as_str().into())
        })?;

        for chapter in &self.state.chapters {
            if !self.contents.contains_key(&chapter.working) {
                return Err(ReadinessError::MissingChapterSnapshot {
                    chapter: chapter.id.to_string(),
                    snapshot: chapter.working.as_str().into(),
                });
            }
        }
        for snapshot in self.state.snapshot_references() {
            if !self.contents.contains_key(snapshot) {
                return Err(ReadinessError::MissingSnapshot(snapshot.as_str().into()));
            }
        }
        let mut coverage_by_chapter: std::collections::HashMap<ChapterId, &ChapterSourceCoverage> =
            std::collections::HashMap::new();
        for entry in &self.coverage.chapters {
            if coverage_by_chapter.insert(entry.chapter, entry).is_some() {
                return Err(ReadinessError::DuplicateCoverage(entry.chapter.to_string()));
            }
        }
        for chapter in &self.state.chapters {
            if !coverage_by_chapter.contains_key(&chapter.id) {
                return Err(ReadinessError::MissingCoverage(chapter.id.to_string()));
            }
        }
        for entry in &self.coverage.chapters {
            if !self
                .state
                .chapters
                .iter()
                .any(|chapter| chapter.id == entry.chapter)
            {
                return Err(ReadinessError::ExtraCoverage(entry.chapter.to_string()));
            }
        }

        let mut chapters = self
            .state
            .chapters
            .iter()
            .map(|chapter| {
                let coverage = coverage_by_chapter[&chapter.id];
                chapter_readiness(chapter, coverage)
            })
            .collect::<Vec<_>>();
        chapters.sort_by_key(|chapter| chapter.chapter.to_string());

        let published_count = self
            .state
            .chapters
            .iter()
            .filter(|chapter| chapter.is_published())
            .count();
        let empty_publication_content = published_count == 0 || manuscript.trim().is_empty();

        let retained_pending_decision = self
            .coverage
            .retained()
            .map(|entry| entry.chapter)
            .collect::<Vec<_>>();
        let mut facts = collect_facts(
            &chapters,
            empty_publication_content,
            context.language.support(),
            assessment.as_ref(),
            !retained_pending_decision.is_empty(),
        );
        facts.sort_by_key(|fact| fact.as_str());
        facts.dedup();

        let fingerprint = fingerprint(
            self.state,
            manuscript,
            context,
            &chapters,
            empty_publication_content,
        );

        Ok(PublicationReadiness {
            edition_id: self.state.edition_id.to_string(),
            source_id: self.state.source_id.to_string(),
            language: context.language_summary(),
            chapters,
            retained_pending_decision,
            assessment,
            empty_publication_content,
            facts,
            limitations: vec![ReadinessLimitation::ReadinessExcludesMarkdownStructure],
            fingerprint,
        })
    }
}

fn chapter_readiness(
    chapter: &crate::utilities::editorial::EditorialChapter,
    coverage: &ChapterSourceCoverage,
) -> ChapterReadiness {
    if !chapter.is_published() {
        return ChapterReadiness {
            chapter: chapter.id,
            published: false,
            excluded: true,
            retained: false,
            acceptance: None,
            source_status: None,
            affected: false,
            unresolved_change_ids: Vec::new(),
            facts: Vec::new(),
        };
    }

    let acceptance = chapter.acceptance_state();
    let mut facts = Vec::new();
    match acceptance {
        AcceptanceState::NotAccepted => facts.push(ReadinessFactCode::ChapterNotAccepted),
        AcceptanceState::Edited => facts.push(ReadinessFactCode::EditedSinceAcceptance),
        AcceptanceState::Current => {}
    }
    match coverage.status {
        SourceCoverageStatus::Unknown => facts.push(ReadinessFactCode::UnknownSourceCoverage),
        SourceCoverageStatus::Stale => facts.push(ReadinessFactCode::StaleSourceCoverage),
        SourceCoverageStatus::Current => {}
    }
    let mut unresolved_change_ids = coverage
        .unresolved()
        .map(|change| change.id.as_str().to_owned())
        .collect::<Vec<_>>();
    unresolved_change_ids.sort();
    if !unresolved_change_ids.is_empty() {
        facts.push(ReadinessFactCode::UnresolvedSourceChange);
    }
    facts.sort_by_key(|fact| fact.as_str());
    facts.dedup();

    ChapterReadiness {
        chapter: chapter.id,
        published: true,
        excluded: false,
        retained: coverage.retained,
        acceptance: Some(acceptance),
        source_status: Some(coverage.status),
        affected: coverage.is_affected(),
        unresolved_change_ids,
        facts,
    }
}

fn collect_facts(
    chapters: &[ChapterReadiness],
    empty_publication_content: bool,
    support: LanguageSupport,
    assessment: Option<&AssessmentInfo>,
    retained_pending: bool,
) -> Vec<ReadinessFactCode> {
    let mut facts = Vec::new();
    for chapter in chapters {
        facts.extend(chapter.facts.iter().copied());
    }
    if empty_publication_content {
        facts.push(ReadinessFactCode::EmptyPublicationContent);
    }
    if support == LanguageSupport::Generic {
        facts.push(ReadinessFactCode::GenericLanguageProfile);
    }
    if assessment.is_some() {
        facts.push(ReadinessFactCode::AssessmentInfo);
    }
    if retained_pending {
        facts.push(ReadinessFactCode::RetainedPendingDecision);
    }
    facts
}

#[derive(Serialize)]
struct FingerprintFacts {
    policy_version: &'static str,
    edition_id: String,
    source_id: String,
    language_tag: String,
    language_profile: &'static str,
    language_support: LanguageSupport,
    manuscript_digest: String,
    empty_publication_content: bool,
    unknown_source_coverage: bool,
    chapters: Vec<FingerprintChapter>,
    retired_chapter_ids: Vec<String>,
}

#[derive(Serialize)]
struct FingerprintChapter {
    chapter: String,
    acceptance: AcceptanceState,
    source_status: SourceCoverageStatus,
    retained: bool,
    affected: bool,
    unresolved_change_ids: Vec<String>,
}

fn fingerprint(
    state: &EditorialState,
    manuscript: &str,
    context: &PublicationContext,
    chapters: &[ChapterReadiness],
    empty_publication_content: bool,
) -> ReadinessFingerprint {
    let mut published = chapters
        .iter()
        .filter(|chapter| chapter.published)
        .map(|chapter| FingerprintChapter {
            chapter: chapter.chapter.to_string(),
            acceptance: chapter
                .acceptance
                .expect("published chapter has acceptance state"),
            source_status: chapter
                .source_status
                .expect("published chapter has source status"),
            retained: chapter.retained,
            affected: chapter.affected,
            unresolved_change_ids: chapter.unresolved_change_ids.clone(),
        })
        .collect::<Vec<_>>();
    published.sort_by(|left, right| left.chapter.cmp(&right.chapter));

    let mut retired_chapter_ids = chapters
        .iter()
        .filter(|chapter| chapter.excluded)
        .map(|chapter| chapter.chapter.to_string())
        .collect::<Vec<_>>();
    retired_chapter_ids.sort();

    let unknown_source_coverage = chapters
        .iter()
        .any(|chapter| chapter.source_status == Some(SourceCoverageStatus::Unknown));
    let facts = FingerprintFacts {
        policy_version: READINESS_POLICY_VERSION,
        edition_id: state.edition_id.to_string(),
        source_id: state.source_id.to_string(),
        language_tag: context.publication_language().to_owned(),
        language_profile: context.language.identity(),
        language_support: context.language.support(),
        manuscript_digest: canonical_manuscript_digest(manuscript),
        empty_publication_content,
        unknown_source_coverage,
        chapters: published,
        retired_chapter_ids,
    };
    let canonical = serde_json::to_vec(&facts).expect("fingerprint facts serialize");
    ReadinessFingerprint(sha256_hex(&String::from_utf8_lossy(&canonical)))
}

/// The fingerprint's manuscript authority: CRLF/CR -> LF, UTF-8 by construction, no other
/// normalization. Trailing whitespace remains content.
pub fn canonical_manuscript_digest(text: &str) -> String {
    sha256_hex(&text.replace("\r\n", "\n").replace('\r', "\n"))
}

#[cfg(test)]
#[path = "publication_readiness_tests.rs"]
mod tests;
