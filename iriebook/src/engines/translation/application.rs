//! Applying one assessment finding as an explicit text edit.
//!
//! A finding's anchor is bound to the translation it assessed: a quoted target plus the context
//! around it. Current text is a different snapshot, so an anchor is not an offset claim. Resolve
//! it against the current text first; only an occurrence that can be identified exactly once is
//! offered as an edit. A unique target keeps resolving when its recorded surroundings moved, but the
//! value reports that drift so a preview can say so. The text is re-checked at apply time, so a
//! preview cannot overwrite text that changed after it was shown. Nothing here mutates a report or records an application: the
//! chapter text remains the one source of truth, and undo belongs to the editor.

use crate::utilities::assessment::{Finding, ResolvedAnchor, context_around};
use anyhow::{Result, ensure};
use std::ops::Range;

/// Where a finding's anchor currently resolves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FindingLocation<'a> {
    ExactlyOnce(LocatedTarget<'a>),
    Ambiguous,
    Absent,
}

impl<'a> FindingLocation<'a> {
    pub fn located(&self) -> Option<&LocatedTarget<'a>> {
        match self {
            Self::ExactlyOnce(located) => Some(located),
            Self::Ambiguous | Self::Absent => None,
        }
    }
}

/// A target that was resolved to one byte range in the current text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocatedTarget<'a> {
    /// The finding this value resolved. Borrowing it makes `preview_application` unable to pair
    /// one finding's location with another finding's correction.
    finding: &'a Finding,
    range: Range<usize>,
    /// Whether the surroundings recorded with the finding still surround this occurrence.
    /// A unique target still resolves when this is false; the flag lets a preview disclose the
    /// drift instead of silently treating the surviving occurrence as the assessed one.
    context_matches: bool,
}

impl LocatedTarget<'_> {
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    pub fn target(&self) -> &str {
        &self.finding.anchor.target
    }

    pub fn context_matches(&self) -> bool {
        self.context_matches
    }
}

/// What an application action may do with one finding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplicationPreview<'a> {
    /// The target resolves exactly once and the finding carries a correction.
    Ready(ApplicableEdit),
    /// The target resolves, but the finding is advice only; it remains navigable but cannot be
    /// applied.
    NoSuggestion(LocatedTarget<'a>),
    /// The target occurs more than once and the recorded context does not identify one.
    Ambiguous,
    /// The target no longer occurs in the current text.
    Absent,
}

/// A checked edit: the target resolved exactly once when this value was produced, and the
/// finding carried a replacement. Its fields are private so a caller cannot assemble an edit
/// from an unchecked range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplicableEdit {
    range: Range<usize>,
    target: String,
    replacement: String,
    context_matches: bool,
}

impl ApplicableEdit {
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    pub fn target(&self) -> &str {
        &self.target
    }

    pub fn replacement(&self) -> &str {
        &self.replacement
    }

    /// Whether the finding's recorded surroundings still matched when the edit was resolved.
    pub fn context_matches(&self) -> bool {
        self.context_matches
    }

    /// A display preview against the current text. Refuses if the range no longer holds the
    /// target, so the preview does not describe one span while apply would replace another.
    pub fn preview(&self, current: &str) -> Result<EditPreview> {
        self.verify(current)?;
        let (before, after) = context_around(current, self.range.start, self.range.end);
        Ok(EditPreview {
            range: self.range.clone(),
            target: self.target.clone(),
            replacement: self.replacement.clone(),
            context_matches: self.context_matches,
            before,
            after,
        })
    }

    /// Replace the checked target in the current text. The caller previews first; this checks
    /// the same range again because the text may have changed while the preview was open.
    pub fn apply(self, current: &str) -> Result<AppliedEdit> {
        self.verify(current)?;
        let start = self.range.start;
        let end = self.range.end;
        let mut text = String::with_capacity(current.len() + self.replacement.len());
        text.push_str(&current[..start]);
        text.push_str(&self.replacement);
        text.push_str(&current[end..]);
        Ok(AppliedEdit {
            range: start..start + self.replacement.len(),
            text,
        })
    }

    fn verify(&self, current: &str) -> Result<()> {
        ensure!(
            current.get(self.range.clone()) == Some(self.target.as_str()),
            "The target no longer matches at the previewed range; resolve the finding again"
        );
        Ok(())
    }
}

/// Display material for an application preview. `before` and `after` are current-text snippets,
/// not the finding's stored context, so a preview never shows stale surroundings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditPreview {
    pub range: Range<usize>,
    pub target: String,
    pub replacement: String,
    /// False means the recorded surroundings moved; the preview shows the current ones.
    pub context_matches: bool,
    pub before: String,
    pub after: String,
}

/// The text after a checked replacement, plus the range the replacement now occupies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedEdit {
    text: String,
    range: Range<usize>,
}

impl AppliedEdit {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn into_text(self) -> String {
        self.text
    }

    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }
}

/// Resolve a finding's anchor against current text for navigation. A unique target resolves
/// directly; a repeated target is disambiguated by the recorded context. Resolution also reports
/// whether the recorded surroundings still match, so a caller can disclose drift without
/// re-deriving it. Uniqueness is the content check; the human preview is the identity check for a
/// unique target whose surroundings changed.
pub fn locate<'a>(finding: &'a Finding, current: &str) -> FindingLocation<'a> {
    match resolve(finding, current) {
        ResolvedSpan::One {
            start,
            context_matches,
        } => FindingLocation::ExactlyOnce(located(finding, start, context_matches)),
        ResolvedSpan::Many => FindingLocation::Ambiguous,
        ResolvedSpan::None => FindingLocation::Absent,
    }
}

/// Offer the checked edit for a target already resolved by [`locate`]. Taking the located value
/// means one search feeds navigation, preview and apply; there is no second resolution that could
/// answer differently after the text moved. `preview_application` is the only producer of
/// [`ApplicableEdit`].
pub fn preview_application(located: LocatedTarget<'_>) -> ApplicationPreview<'_> {
    match &located.finding.suggestion {
        Some(replacement) => ApplicationPreview::Ready(ApplicableEdit {
            range: located.range.clone(),
            target: located.target().to_owned(),
            replacement: replacement.clone(),
            context_matches: located.context_matches,
        }),
        None => ApplicationPreview::NoSuggestion(located),
    }
}

fn located(finding: &Finding, start: usize, context_matches: bool) -> LocatedTarget<'_> {
    let target = finding.anchor.target.as_str();
    let end = start + target.len();
    LocatedTarget {
        finding,
        range: start..end,
        context_matches,
    }
}

enum ResolvedSpan {
    One { start: usize, context_matches: bool },
    Many,
    None,
}

fn resolve(finding: &Finding, current: &str) -> ResolvedSpan {
    let target = finding.anchor.target.as_str();
    let occurrences = occurrences(current, target);
    match occurrences.len() {
        0 => ResolvedSpan::None,
        1 => {
            let start = occurrences[0];
            ResolvedSpan::One {
                start,
                context_matches: context_matches(current, start, target.len(), &finding.anchor),
            }
        }
        _ => {
            let matching: Vec<usize> = occurrences
                .into_iter()
                .filter(|start| context_matches(current, *start, target.len(), &finding.anchor))
                .collect();
            if matching.len() == 1 {
                ResolvedSpan::One {
                    start: matching[0],
                    context_matches: true,
                }
            } else {
                ResolvedSpan::Many
            }
        }
    }
}

/// All starts of `needle`, including overlapping occurrences. Overlap matters: `aa` in `aaa` is
/// two candidates, not one, and treating it as unique would apply a replacement over an
/// occurrence the assessor never identified.
fn occurrences(text: &str, needle: &str) -> Vec<usize> {
    if needle.is_empty() {
        return Vec::new();
    }
    let step = needle.chars().next().map(char::len_utf8).unwrap_or(1);
    let mut starts = Vec::new();
    let mut from = 0;
    while from <= text.len() {
        let Some(offset) = text[from..].find(needle) else {
            break;
        };
        let start = from + offset;
        starts.push(start);
        from = start + step;
    }
    starts
}

fn context_matches(text: &str, start: usize, target_len: usize, anchor: &ResolvedAnchor) -> bool {
    let before = &text[..start];
    let after = &text[start + target_len..];
    (anchor.context_before.is_empty() || before.ends_with(&anchor.context_before))
        && (anchor.context_after.is_empty() || after.starts_with(&anchor.context_after))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utilities::assessment::{FindingCategory, Severity};
    use uuid::Uuid;

    fn finding(
        target: &str,
        context_before: &str,
        context_after: &str,
        suggestion: Option<&str>,
    ) -> Finding {
        Finding {
            id: Uuid::new_v4(),
            batch: 0,
            category: FindingCategory::Meaning,
            severity: Severity::Major,
            anchor: ResolvedAnchor {
                target: target.to_owned(),
                start: 0,
                end: target.len(),
                context_before: context_before.to_owned(),
                context_after: context_after.to_owned(),
            },
            rationale: "The sense shifted.".into(),
            suggestion: suggestion.map(str::to_owned),
        }
    }

    fn preview<'a>(finding: &'a Finding, current: &str) -> ApplicationPreview<'a> {
        match locate(finding, current) {
            FindingLocation::ExactlyOnce(located) => preview_application(located),
            FindingLocation::Ambiguous => ApplicationPreview::Ambiguous,
            FindingLocation::Absent => ApplicationPreview::Absent,
        }
    }

    #[test]
    fn a_unique_target_resolves_exactly_once() {
        let current = "Ana walked home. The village was quiet.";
        let finding = finding("walked home", "Ana ", ". The", None);
        let found = locate(&finding, current);
        let FindingLocation::ExactlyOnce(located) = found else {
            panic!("expected one target");
        };
        assert_eq!(located.range(), 4..15);
        assert_eq!(&current[located.range()], "walked home");
    }

    #[test]
    fn a_target_that_is_gone_is_absent() {
        assert_eq!(
            locate(&finding("ran", "", "", None), "Ana walked home."),
            FindingLocation::Absent
        );
    }

    #[test]
    fn a_repeated_target_is_disambiguated_by_its_recorded_context() {
        let current = "The cat sat. The dog ran.";
        let finding = finding("The", "sat. ", " dog", None);
        let found = locate(&finding, current);
        let FindingLocation::ExactlyOnce(located) = found else {
            panic!("expected the context to identify the second occurrence");
        };
        assert_eq!(located.range().start, 13);
        assert_eq!(&current[located.range()], "The");
    }

    #[test]
    fn a_repeated_target_without_context_is_ambiguous() {
        assert_eq!(
            locate(&finding("The", "", "", None), "The cat. The dog."),
            FindingLocation::Ambiguous
        );
        // Two occurrences share the recorded context, so it identifies neither.
        assert_eq!(
            locate(
                &finding("The", "", " cat", None),
                "The cat. The cat. The dog."
            ),
            FindingLocation::Ambiguous
        );
    }

    #[test]
    fn overlapping_occurrences_are_ambiguous() {
        assert_eq!(
            locate(&finding("aa", "", "", None), "aaa"),
            FindingLocation::Ambiguous
        );
    }

    #[test]
    fn a_unique_target_with_drifted_context_resolves_and_reports_drift() {
        let current = "A new sentence. Ana walked home.";
        let finding = finding("walked home", "Zzzz", ".", Some("went home"));
        let FindingLocation::ExactlyOnce(located) = locate(&finding, current) else {
            panic!("uniqueness is the content check, so the target still resolves");
        };
        assert!(!located.context_matches());
        let ApplicationPreview::Ready(edit) = preview_application(located) else {
            panic!("expected an applicable edit");
        };
        assert_eq!(edit.range(), 20..31);
        assert_eq!(edit.replacement(), "went home");
        assert!(!edit.context_matches());
        assert!(!edit.preview(current).unwrap().context_matches);
    }

    #[test]
    fn a_finding_without_a_suggestion_is_navigable_but_not_applicable() {
        let finding = finding("walked home", "", "", None);
        let preview = preview(&finding, "Ana walked home.");
        let ApplicationPreview::NoSuggestion(located) = preview else {
            panic!("expected a located finding with no suggestion");
        };
        assert_eq!(located.range(), 4..15);
    }

    #[test]
    fn preview_and_apply_replace_only_the_checked_target() {
        let current = "Ana walked home. The village was quiet.";
        let ApplicationPreview::Ready(edit) = preview(
            &finding("walked home", "Ana ", ". The", Some("went home")),
            current,
        ) else {
            panic!("expected an applicable edit");
        };
        let preview = edit.preview(current).unwrap();
        assert_eq!(preview.before, "Ana ");
        assert_eq!(preview.after, ". The village was quiet.");
        assert_eq!(preview.target, "walked home");
        assert_eq!(preview.replacement, "went home");

        let applied = edit.apply(current).unwrap();
        assert_eq!(applied.text(), "Ana went home. The village was quiet.");
        assert_eq!(applied.range(), 4..13);
    }

    #[test]
    fn an_edit_after_the_target_does_not_block_apply() {
        let current = "Ana walked home. The village was quiet.";
        let finding = finding("walked home", "Ana ", ". The", Some("went home"));
        let FindingLocation::ExactlyOnce(located) = locate(&finding, current) else {
            panic!("expected one target");
        };
        let ApplicationPreview::Ready(edit) = preview_application(located) else {
            panic!("expected an applicable edit");
        };
        // The surroundings changed after the target, but the previewed range still holds it.
        let edited = "Ana walked home. The village was silent.";
        assert_eq!(
            edit.apply(edited).unwrap().text(),
            "Ana went home. The village was silent."
        );
    }

    #[test]
    fn apply_refuses_a_preview_overtaken_by_an_edit() {
        let finding = finding("walked home", "Ana ", ".", Some("went home"));
        let ApplicationPreview::Ready(edit) = preview(&finding, "Ana walked home.") else {
            panic!("expected an applicable edit");
        };
        let error = edit.apply("Yesterday, Ana walked home.").unwrap_err();
        assert!(error.to_string().contains("no longer matches"), "{error}");
    }

    #[test]
    fn unicode_targets_keep_byte_ranges_and_whole_character_context() {
        let current = "Și Ana a mers acasă. Satul era liniștit.";
        let target = "a mers acasă";
        let start = current.find(target).unwrap();
        let ApplicationPreview::Ready(edit) = preview(
            &finding(target, "Și Ana ", ". Satul", Some("a plecat acasă")),
            current,
        ) else {
            panic!("expected an applicable edit");
        };
        assert_eq!(edit.range(), start..start + target.len());
        let preview = edit.preview(current).unwrap();
        assert_eq!(preview.before, "Și Ana ");
        assert_eq!(preview.after, ". Satul era liniștit.");
        let applied = edit.apply(current).unwrap();
        assert_eq!(applied.text(), "Și Ana a plecat acasă. Satul era liniștit.");
    }
}
