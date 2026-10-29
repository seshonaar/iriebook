//! Lossless chapter detection and conservative identity alignment.
//!
//! Only unique exact source/body evidence authorizes automatic correspondence.
//! No positional, heading-only, or fuzzy matching: uncertain source edits, splits,
//! merges, and indistinguishable duplicates require explicit reconciliation.

use crate::utilities::translation_chapters::{
    AlignedChapter, ChapterId, ChapterReconciliation, ChapterRecord, DetectedSection, SectionKind,
};
use anyhow::{Result, ensure};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::{collections::HashSet, ops::Range};

/// Top-level CommonMark H2s (ATX or Setext) delimit editorial chapters. Nested
/// headings, code, HTML comments, and YAML metadata are not chapter boundaries.
pub fn detect_sections(text: &str) -> Result<Vec<DetectedSection>> {
    let options = Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let mut depth = 0usize;
    let mut headings = Vec::new();
    let mut active: Option<(Range<usize>, String)> = None;
    let mut literal_ranges = Vec::new();
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if matches!(tag, Tag::CodeBlock(_) | Tag::MetadataBlock(_)) {
                    literal_ranges.push(range.clone());
                }
                if depth == 0
                    && matches!(
                        tag,
                        Tag::Heading {
                            level: HeadingLevel::H2,
                            ..
                        }
                    )
                {
                    active = Some((range, String::new()));
                }
                depth += 1;
            }
            Event::End(tag) => {
                depth = depth.saturating_sub(1);
                if depth == 0
                    && tag == TagEnd::Heading(HeadingLevel::H2)
                    && let Some(heading) = active.take()
                {
                    headings.push(heading);
                }
            }
            Event::Text(value) | Event::Code(value) => {
                if let Some((_, title)) = &mut active {
                    title.push_str(&value);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some((_, title)) = &mut active {
                    title.push(' ');
                }
            }
            Event::Html(_) | Event::InlineHtml(_) => literal_ranges.push(range),
            _ => {}
        }
    }
    reject_conflicts(text, &literal_ranges)?;

    if headings.is_empty() {
        return Ok(vec![DetectedSection {
            kind: SectionKind::WholeManuscript,
            heading: None,
            range: 0..text.len(),
            body_range: 0..text.len(),
        }]);
    }
    let mut sections = Vec::new();
    let first_start = headings[0].0.start;
    let has_opening = !text[..first_start].trim().is_empty();
    if has_opening {
        sections.push(DetectedSection {
            kind: SectionKind::Opening,
            heading: None,
            range: 0..first_start,
            body_range: 0..first_start,
        });
    }
    for (index, (range, title)) in headings.iter().enumerate() {
        let end = headings.get(index + 1).map_or(text.len(), |h| h.0.start);
        sections.push(DetectedSection {
            kind: SectionKind::Chapter,
            heading: Some(title.clone()),
            range: if index == 0 && !has_opening {
                0
            } else {
                range.start
            }..end,
            body_range: range.end..end,
        });
    }
    Ok(sections)
}

fn reject_conflicts(text: &str, literals: &[Range<usize>]) -> Result<()> {
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\r', '\n']);
        let marker = content.starts_with("<<<<<<< ")
            || content == "<<<<<<<"
            || content.starts_with("||||||| ")
            || content == "|||||||"
            // A separator alone is also a valid Setext H1 underline. Conflict
            // opening/base/closing markers are sufficient to reject conflicted text.
            || content.starts_with(">>>>>>> ")
            || content == ">>>>>>>";
        ensure!(
            !marker || literals.iter().any(|r| r.contains(&offset)),
            "Unresolved Markdown conflict marker; resolve externally before opening chapter state"
        );
        offset += line.len();
    }
    Ok(())
}

pub fn reconcile_sections(previous: &[ChapterRecord], text: &str) -> Result<ChapterReconciliation> {
    let mut ids = HashSet::new();
    for chapter in previous {
        ensure!(
            !chapter.id.is_nil() && ids.insert(chapter.id),
            "Previous chapter identities must be non-nil and unique"
        );
        ensure!(
            chapter.source.ends_with(&chapter.body),
            "Previous chapter body must match its source evidence"
        );
    }
    let sections = detect_sections(text)?;
    let mut matched_old = HashSet::new();
    let mut matches = vec![None; sections.len()];
    // Prefer exact source evidence, then exact nonempty body evidence for heading
    // renames. Both ends must be unique among the remaining candidates.
    for body_only in [false, true] {
        let equivalent = |old: &ChapterRecord, section: &DetectedSection| {
            old.kind == section.kind
                && if body_only {
                    !old.body.trim().is_empty() && old.body == text[section.body_range.clone()]
                } else {
                    old.source == text[section.range.clone()]
                }
        };
        let mut confirmed = Vec::new();
        for (index, section) in sections.iter().enumerate() {
            if matches[index].is_some() {
                continue;
            }
            let candidates: Vec<_> = previous
                .iter()
                .enumerate()
                .filter(|(i, old)| !matched_old.contains(i) && equivalent(old, section))
                .collect();
            if candidates.len() == 1 {
                let (old_index, old) = candidates[0];
                let new_count = sections
                    .iter()
                    .enumerate()
                    .filter(|(i, section)| matches[*i].is_none() && equivalent(old, section))
                    .count();
                if new_count == 1 {
                    confirmed.push((index, old_index, old.id));
                }
            }
        }
        for (index, old_index, id) in confirmed {
            matches[index] = Some(id);
            matched_old.insert(old_index);
        }
    }
    let unresolved_previous: Vec<_> = previous
        .iter()
        .enumerate()
        .filter(|(index, _)| !matched_old.contains(index))
        .map(|(_, chapter)| chapter.id)
        .collect();
    let mut chapters = Vec::new();
    let mut unresolved_sections = Vec::new();
    for (section_index, matched) in matches.into_iter().enumerate() {
        match matched {
            Some(id) => chapters.push(AlignedChapter { id, section_index }),
            None if unresolved_previous.is_empty() => chapters.push(AlignedChapter {
                id: ChapterId::new(),
                section_index,
            }),
            None => unresolved_sections.push(section_index),
        }
    }
    Ok(ChapterReconciliation {
        sections,
        chapters,
        unresolved_previous,
        unresolved_sections,
    })
}
