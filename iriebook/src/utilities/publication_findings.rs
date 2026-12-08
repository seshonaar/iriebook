//! Structured findings shared by publication validation and build results.
//!
//! The validator needs a single error to refuse a build, but the results surface needs every
//! issue the same rule found. These types are the neutral vocabulary; the scanning and the
//! policy live in `engines::validation`.

use serde::{Deserialize, Serialize};

/// Which quote family produced the finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationFindingKind {
    UnmatchedDoubleQuote,
    UnmatchedSingleQuote,
}

/// Whether the unmatched mark was acting as an opening or closing quote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationFindingRole {
    Opening,
    Closing,
}

/// One quote mark that the build refused to accept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationFinding {
    pub kind: ValidationFindingKind,
    pub role: ValidationFindingRole,
    /// One-based line number in the validated manuscript.
    pub line: usize,
    /// One-based character column in the validated manuscript.
    pub column: usize,
    /// Trimmed excerpt of the line around the mark.
    pub context: String,
    /// Character offset of the mark inside `context`, so a surface can highlight it.
    pub context_mark_offset: usize,
    pub mark: char,
}
