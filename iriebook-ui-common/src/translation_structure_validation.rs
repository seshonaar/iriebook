//! Book-level structure validation for a translation edition.
//!
//! The first provider is the shared quote diagnostic that publication also uses. The
//! surface supplies the saved chapter texts in publication order; this module joins them,
//! maps every issue back to its chapter and returns display-safe UTF-16 ranges.
//!
//! Later providers (images, generated front matter, ...) can be added here without teaching
//! the editor a second range or validation model.

use crate::editorial_commands::{
    self, EditorChapterInput, EditorWorkspace, EditorWriteIntent, EditorWriteRequest,
};
use crate::editorial_sessions::EditorialSessions;
use iriebook::engines::validation::quote_diagnostics::{
    QuoteIssue, QuoteIssueFamily, QuoteIssueRole, diagnose,
};
use iriebook::utilities::editorial_drafts::EditorialToken;
use iriebook::utilities::publication_language::{
    PublicationLanguageProfile, QuoteConversion, QuoteValidationPolicy,
};
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct StructureValidationChapter {
    pub id: String,
    /// Saved chapter text. Pending editor input is deliberately not accepted here.
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct StructureValidationIssueView {
    pub chapter: String,
    /// `single_opening | single_closing | double_opening | double_closing`
    pub kind: String,
    pub mark: String,
    /// One-based line and character column within the chapter.
    pub line: u32,
    pub column: u32,
    /// UTF-16 offsets into the saved chapter text.
    pub start: u32,
    pub end: u32,
    pub context: String,
    /// A bounded insertion at the paragraph edge when the missing mark is unambiguous.
    pub correction: Option<StructureValidationCorrectionView>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct StructureValidationCorrectionView {
    /// `insert_opening | insert_closing`
    pub kind: String,
    /// UTF-16 insertion range. `start == end` because a missing quote is inserted.
    pub start: u32,
    pub end: u32,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct StructureValidationView {
    /// Presently quote issues only.
    pub provider: String,
    pub issues: Vec<StructureValidationIssueView>,
}

impl StructureValidationView {
    fn quotes(issues: Vec<StructureValidationIssueView>) -> Self {
        Self {
            provider: "quote".into(),
            issues,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct StructureValidationCorrectionRequest {
    pub edition_id: String,
    pub expected_revision: String,
    pub chapter: String,
    /// The saved chapter text the validator inspected. Applying against different text is stale.
    pub expected_text: String,
    /// UTF-16 insertion/replacement range in the saved chapter.
    pub start: u32,
    pub end: u32,
    pub text: String,
}

#[derive(Debug, Serialize, Type)]
pub struct StructureValidationCorrectionApplyView {
    /// `applied | stale | refused`
    pub state: String,
    pub message: Option<String>,
    pub workspace: Option<EditorWorkspace>,
}

/// Apply one validator-owned insertion through the ordinary shared editor save path.
pub fn apply_correction(
    sessions: &EditorialSessions,
    book_path: &str,
    request: StructureValidationCorrectionRequest,
) -> anyhow::Result<StructureValidationCorrectionApplyView> {
    let workspace = editorial_commands::open(sessions, book_path)?;
    let expected_revision = EditorialToken::parse_str(&request.expected_revision)
        .map_err(|_| anyhow::anyhow!("Invalid expected editor revision"))?;
    if workspace.edition_id.to_string() != request.edition_id
        || workspace.revision != expected_revision
    {
        return Ok(StructureValidationCorrectionApplyView {
            state: "stale".into(),
            message: Some("The saved edition changed; validate it again".into()),
            workspace: None,
        });
    }

    let Some(chapter) = workspace
        .chapters
        .iter()
        .find(|chapter| chapter.id.to_string() == request.chapter)
    else {
        return Ok(StructureValidationCorrectionApplyView {
            state: "stale".into(),
            message: Some("The validated chapter is no longer present".into()),
            workspace: None,
        });
    };
    if chapter.retired {
        return Ok(StructureValidationCorrectionApplyView {
            state: "refused".into(),
            message: Some("A retired chapter cannot be corrected".into()),
            workspace: None,
        });
    }
    if chapter.text != request.expected_text || chapter.saved_text != request.expected_text {
        return Ok(StructureValidationCorrectionApplyView {
            state: "stale".into(),
            message: Some("The chapter text changed; validate it again".into()),
            workspace: None,
        });
    }

    let Some((start, end)) = byte_range(&chapter.text, request.start, request.end) else {
        return Ok(StructureValidationCorrectionApplyView {
            state: "refused".into(),
            message: Some("The correction range is not valid UTF-16 text".into()),
            workspace: None,
        });
    };
    let mut text = String::with_capacity(chapter.text.len() + request.text.len());
    text.push_str(&chapter.text[..start]);
    text.push_str(&request.text);
    text.push_str(&chapter.text[end..]);

    let chapter_id = chapter.id;
    let edition_id = workspace.edition_id;
    let write = EditorWriteRequest {
        edition_id,
        expected_revision,
        edit: Some(EditorChapterInput {
            id: chapter_id,
            text,
        }),
        intent: EditorWriteIntent::Save,
    };
    let result = editorial_commands::settle(sessions, write)?;
    Ok(StructureValidationCorrectionApplyView {
        state: if result.operation_error.is_some() {
            "refused".into()
        } else {
            "applied".into()
        },
        message: result.operation_error,
        workspace: Some(result.workspace),
    })
}

fn byte_range(text: &str, start: u32, end: u32) -> Option<(usize, usize)> {
    if start > end {
        return None;
    }
    let target_start = start as usize;
    let target_end = end as usize;
    let mut utf16 = 0usize;
    let mut start_byte = (target_start == 0).then_some(0);
    let mut end_byte = (target_end == 0).then_some(0);
    for (byte, character) in text.char_indices() {
        if utf16 == target_start {
            start_byte = Some(byte);
        }
        if utf16 == target_end {
            end_byte = Some(byte);
        }
        utf16 += character.len_utf16();
    }
    if utf16 == target_start {
        start_byte = Some(text.len());
    }
    if utf16 == target_end {
        end_byte = Some(text.len());
    }
    Some((start_byte?, end_byte?))
}

struct Segment<'a> {
    chapter: &'a StructureValidationChapter,
    start: usize,
    end: usize,
}

/// Validate the supplied saved chapters with the shared publication quote rules.
pub fn validate(
    chapters: &[StructureValidationChapter],
    target_language: Option<&str>,
) -> StructureValidationView {
    let conversion = PublicationLanguageProfile::resolve(target_language, None)
        .profile
        .quote_conversion();
    let policy = conversion.validation_policy();

    let mut combined = String::new();
    let mut segments = Vec::with_capacity(chapters.len());
    for (index, chapter) in chapters.iter().enumerate() {
        if index > 0 {
            combined.push_str("\n\n");
        }
        let start = combined.len();
        combined.push_str(&chapter.text);
        segments.push(Segment {
            chapter,
            start,
            end: combined.len(),
        });
    }

    let issues = diagnose(&combined)
        .into_iter()
        .filter(|issue| {
            issue.family == QuoteIssueFamily::Double
                || policy == QuoteValidationPolicy::BalanceSingleDialogue
        })
        .filter_map(|issue| project_issue(&issue, &segments, conversion))
        .collect();

    StructureValidationView::quotes(issues)
}

fn project_issue(
    issue: &QuoteIssue,
    segments: &[Segment<'_>],
    conversion: QuoteConversion,
) -> Option<StructureValidationIssueView> {
    let segment = segments
        .iter()
        .find(|segment| issue.start >= segment.start && issue.start < segment.end)?;
    let text = &segment.chapter.text;
    let local = issue.start - segment.start;
    let (line, column) = line_column(text, local);
    let start = utf16_offset(text, local);
    let end = start + issue.mark.len_utf16() as u32;
    Some(StructureValidationIssueView {
        chapter: segment.chapter.id.clone(),
        kind: kind(issue.family, issue.role).into(),
        mark: issue.mark.to_string(),
        line: line as u32,
        column: column as u32,
        start,
        end,
        context: issue.context.clone(),
        correction: correction(issue, text, local, conversion),
    })
}

fn correction(
    issue: &QuoteIssue,
    text: &str,
    local: usize,
    conversion: QuoteConversion,
) -> Option<StructureValidationCorrectionView> {
    let mark = correction_mark(issue, conversion)?;
    let (kind, insertion) = match issue.role {
        QuoteIssueRole::Closing => {
            let paragraph_start = text[..local]
                .rfind("\n\n")
                .map_or(0, |position| position + 2);
            let start = paragraph_start
                + text[paragraph_start..]
                    .len()
                    .saturating_sub(text[paragraph_start..].trim_start().len());
            ("insert_opening", start)
        }
        QuoteIssueRole::Opening => {
            let paragraph_end = text[local..]
                .find("\n\n")
                .map_or(text.len(), |position| local + position);
            let paragraph = &text[..paragraph_end];
            let trimmed_end = paragraph.trim_end().len();
            ("insert_closing", trimmed_end)
        }
    };
    Some(StructureValidationCorrectionView {
        kind: kind.into(),
        start: utf16_offset(text, insertion),
        end: utf16_offset(text, insertion),
        text: mark.to_string(),
    })
}

fn correction_mark(issue: &QuoteIssue, conversion: QuoteConversion) -> Option<char> {
    let style = match conversion {
        QuoteConversion::LanguageSpecific(style) => Some(style),
        QuoteConversion::Preserve => None,
    };
    match (issue.family, issue.role, issue.mark) {
        (QuoteIssueFamily::Double, QuoteIssueRole::Closing, '"') => Some('"'),
        (QuoteIssueFamily::Double, QuoteIssueRole::Closing, '”') => {
            Some(style.map_or('“', |style| style.opening))
        }
        (QuoteIssueFamily::Double, QuoteIssueRole::Closing, '»') => Some('«'),
        (QuoteIssueFamily::Double, QuoteIssueRole::Opening, '"') => Some('"'),
        (QuoteIssueFamily::Double, QuoteIssueRole::Opening, '“') => {
            Some(style.map_or('”', |style| style.closing))
        }
        (QuoteIssueFamily::Double, QuoteIssueRole::Opening, '„') => {
            Some(style.map_or('“', |style| style.closing))
        }
        (QuoteIssueFamily::Double, QuoteIssueRole::Opening, '«') => Some('»'),
        (QuoteIssueFamily::Single, QuoteIssueRole::Closing, '\'') => Some('\''),
        (QuoteIssueFamily::Single, QuoteIssueRole::Opening, '\'') => Some('\''),
        _ => None,
    }
}

fn kind(family: QuoteIssueFamily, role: QuoteIssueRole) -> &'static str {
    match (family, role) {
        (QuoteIssueFamily::Single, QuoteIssueRole::Opening) => "single_opening",
        (QuoteIssueFamily::Single, QuoteIssueRole::Closing) => "single_closing",
        (QuoteIssueFamily::Double, QuoteIssueRole::Opening) => "double_opening",
        (QuoteIssueFamily::Double, QuoteIssueRole::Closing) => "double_closing",
    }
}

fn line_column(text: &str, byte: usize) -> (usize, usize) {
    let mut line = 1;
    let mut column = 1;
    for character in text[..byte.min(text.len())].chars() {
        if character == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line, column)
}

fn utf16_offset(text: &str, byte: usize) -> u32 {
    text[..byte.min(text.len())].encode_utf16().count() as u32
}

#[cfg(test)]
#[path = "translation_structure_validation_tests.rs"]
mod tests;
