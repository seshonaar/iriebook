//! Composition of frozen manual guidance.
//!
//! Two levels exist: guidance shared by every edition of a book, and guidance that specialises
//! it for one edition. Composition **labels both and never chooses between them**. Passing both
//! verbatim is what makes "surface contradictions; do not silently choose" structurally true
//! here rather than a promise in a comment: this function has no rule that could prefer one.

/// The book-level instructions are shared by every edition and cannot be overridden silently.
pub const BOOK_LABEL: &str = "Book guidance (shared by every edition of this book):";

/// Edition-level instructions specialise the book guidance; they do not replace it.
pub const EDITION_LABEL: &str = "Edition guidance (specialises the book guidance):";

/// What composition produced, with the facts a surface needs to explain it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedGuidance {
    pub text: String,
    pub has_book: bool,
    pub has_edition: bool,
}

/// Compose both levels. Empty or whitespace-only text counts as absent for the purpose of
/// labelling, but non-empty text is copied verbatim: no trimming, no normalisation, no rewrite.
pub fn compose(book: Option<&str>, edition: Option<&str>) -> ComposedGuidance {
    let book = book.filter(|text| !text.trim().is_empty());
    let edition = edition.filter(|text| !text.trim().is_empty());
    let mut text = String::new();
    if let Some(book) = book {
        push_part(&mut text, BOOK_LABEL, book);
    }
    if let Some(edition) = edition {
        push_part(&mut text, EDITION_LABEL, edition);
    }
    ComposedGuidance {
        text,
        has_book: book.is_some(),
        has_edition: edition.is_some(),
    }
}

fn push_part(out: &mut String, label: &str, body: &str) {
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(label);
    out.push('\n');
    out.push_str(body);
    if !body.ends_with('\n') {
        out.push('\n');
    }
}
