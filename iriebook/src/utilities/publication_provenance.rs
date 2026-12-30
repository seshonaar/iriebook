//! Publication provenance vocabulary and freshness comparison.
//!
//! A build stamp records content identities for the inputs that produced one
//! generated ebook artifact plus the identity of the artifact itself. Freshness
//! is a pure comparison between that stamp and the current inputs; no git state
//! participates. Unknown legacy stamps stay unknown instead of guessing from
//! timestamps.

use crate::utilities::hash::Sha256Digest;
use serde::{Deserialize, Serialize};
use specta::Type;

pub const PUBLICATION_PROVENANCE_SCHEMA: u32 = 1;
pub const PUBLICATION_GENERATOR: &str = concat!("iriebook/", env!("CARGO_PKG_VERSION"));

/// Generated artifact families whose dependency sets differ slightly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PublicationOutputKind {
    Epub,
    Pdf,
    Azw3,
}

/// Content identities for the inputs that affect generated ebooks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicationInputSnapshot {
    pub manuscript: Sha256Digest,
    /// Effective metadata, language selection, and publication identity.
    pub metadata: Sha256Digest,
    pub cover: Option<Sha256Digest>,
    pub embed_cover: bool,
    pub content_images: Sha256Digest,
    /// Effective replacement-pair configuration used by the pipeline.
    pub book_config: Sha256Digest,
    pub copyright: Option<Sha256Digest>,
    pub pdf_profile: Sha256Digest,
    pub generator: String,
}

/// Identity of the generated file itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicationOutputFileFingerprint {
    pub bytes: u64,
    pub sha256: Sha256Digest,
    /// Canonical publication payload of an EPUB archive. Reader applications
    /// may rewrite the archive and add their own reading-position metadata
    /// without changing the generated book, so EPUB freshness compares this
    /// payload when it was recorded. Older stamps without it compare raw bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epub_payload: Option<PublicationOutputPayloadFingerprint>,
}

/// Identity of the publication members inside an EPUB archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicationOutputPayloadFingerprint {
    pub bytes: u64,
    pub sha256: Sha256Digest,
}

/// Durable sidecar recorded after a generated output is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicationBuildStamp {
    pub schema: u32,
    pub built_at: String,
    pub inputs: PublicationInputSnapshot,
    pub output: PublicationOutputFileFingerprint,
}

/// Why an existing generated artifact no longer matches current inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PublicationOutputStaleReason {
    ManuscriptChanged,
    MetadataChanged,
    CoverChanged,
    CoverEmbeddingChanged,
    ContentImagesChanged,
    BookConfigChanged,
    CopyrightChanged,
    PdfProfileChanged,
    GeneratorChanged,
    OutputChanged,
}

/// Freshness state shown for one generated artifact link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PublicationOutputStatus {
    Fresh {
        built_at: String,
    },
    Outdated {
        built_at: String,
        reasons: Vec<PublicationOutputStaleReason>,
    },
    Unknown,
}

/// Compare a recorded input snapshot with current inputs.
///
/// PDF profile edits only affect PDF artifacts. Cover edits are ignored when
/// both the recorded and current build settings leave cover embedding off.
pub fn compare_publication_inputs(
    recorded: &PublicationInputSnapshot,
    current: &PublicationInputSnapshot,
    kind: PublicationOutputKind,
) -> Vec<PublicationOutputStaleReason> {
    let mut reasons = Vec::new();

    if recorded.manuscript != current.manuscript {
        reasons.push(PublicationOutputStaleReason::ManuscriptChanged);
    }
    if recorded.metadata != current.metadata {
        reasons.push(PublicationOutputStaleReason::MetadataChanged);
    }
    if recorded.embed_cover != current.embed_cover {
        reasons.push(PublicationOutputStaleReason::CoverEmbeddingChanged);
    } else if recorded.embed_cover && recorded.cover != current.cover {
        reasons.push(PublicationOutputStaleReason::CoverChanged);
    }
    if recorded.content_images != current.content_images {
        reasons.push(PublicationOutputStaleReason::ContentImagesChanged);
    }
    if recorded.book_config != current.book_config {
        reasons.push(PublicationOutputStaleReason::BookConfigChanged);
    }
    if recorded.copyright != current.copyright {
        reasons.push(PublicationOutputStaleReason::CopyrightChanged);
    }
    if kind == PublicationOutputKind::Pdf && recorded.pdf_profile != current.pdf_profile {
        reasons.push(PublicationOutputStaleReason::PdfProfileChanged);
    }
    if recorded.generator != current.generator {
        reasons.push(PublicationOutputStaleReason::GeneratorChanged);
    }

    reasons
}

fn output_fingerprint_matches(
    recorded: &PublicationOutputFileFingerprint,
    actual: &PublicationOutputFileFingerprint,
    kind: PublicationOutputKind,
) -> bool {
    match (kind, &recorded.epub_payload) {
        (PublicationOutputKind::Epub, Some(recorded_payload)) => {
            actual.epub_payload.as_ref() == Some(recorded_payload)
        }
        _ => recorded.bytes == actual.bytes && recorded.sha256 == actual.sha256,
    }
}

/// Evaluate one recorded stamp against current inputs and the actual file.
/// EPUB stamps with a canonical payload compare that payload; other stamps
/// compare raw output bytes.
pub fn evaluate_publication_output(
    stamp: &PublicationBuildStamp,
    current: &PublicationInputSnapshot,
    kind: PublicationOutputKind,
    actual_output: &PublicationOutputFileFingerprint,
) -> PublicationOutputStatus {
    let mut reasons = compare_publication_inputs(&stamp.inputs, current, kind);
    if !output_fingerprint_matches(&stamp.output, actual_output, kind) {
        reasons.push(PublicationOutputStaleReason::OutputChanged);
    }

    if reasons.is_empty() {
        PublicationOutputStatus::Fresh {
            built_at: stamp.built_at.clone(),
        }
    } else {
        PublicationOutputStatus::Outdated {
            built_at: stamp.built_at.clone(),
            reasons,
        }
    }
}

#[cfg(test)]
#[path = "publication_provenance_tests.rs"]
mod tests;
