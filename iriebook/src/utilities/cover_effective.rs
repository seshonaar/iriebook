//! Observed ebook cover precedence.
//!
//! EPUB uses the book-root `cover.jpg` when it exists. Per-profile artwork is
//! legacy PDF-profile artwork; it is reported separately and never overrides the
//! book-root cover. This projection is the only precedence decision; callers
//! display the result instead of re-deriving it.

use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum EffectiveEbookCover {
    BookRoot,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LegacyProfileArtwork {
    Present,
    Absent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverPrecedenceFacts {
    pub book_root_cover_exists: bool,
    pub legacy_profile_artwork_exists: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct EffectiveCoverProjection {
    pub effective_cover: EffectiveEbookCover,
    pub legacy_profile_artwork: LegacyProfileArtwork,
}

pub fn project_effective_cover(facts: CoverPrecedenceFacts) -> EffectiveCoverProjection {
    EffectiveCoverProjection {
        effective_cover: if facts.book_root_cover_exists {
            EffectiveEbookCover::BookRoot
        } else {
            EffectiveEbookCover::None
        },
        legacy_profile_artwork: if facts.legacy_profile_artwork_exists {
            LegacyProfileArtwork::Present
        } else {
            LegacyProfileArtwork::Absent
        },
    }
}

#[cfg(test)]
#[path = "cover_effective_tests.rs"]
mod tests;
