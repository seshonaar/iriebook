//! Observed ebook cover precedence.
//!
//! EPUB and generated PDFs use the book-root `cover.jpg` when it exists. PDF
//! profiles own page geometry and typography, never artwork. This projection is
//! the only precedence decision; callers display the result instead of
//! re-deriving it.

use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum EffectiveEbookCover {
    BookRoot,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverPrecedenceFacts {
    pub book_root_cover_exists: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct EffectiveCoverProjection {
    pub effective_cover: EffectiveEbookCover,
}

pub fn project_effective_cover(facts: CoverPrecedenceFacts) -> EffectiveCoverProjection {
    EffectiveCoverProjection {
        effective_cover: if facts.book_root_cover_exists {
            EffectiveEbookCover::BookRoot
        } else {
            EffectiveEbookCover::None
        },
    }
}

#[cfg(test)]
#[path = "cover_effective_tests.rs"]
mod tests;
