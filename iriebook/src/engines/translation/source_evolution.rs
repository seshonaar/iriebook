//! Deterministic paragraph-level source evolution.
//!
//! The diff compares immutable snapshots and returns exact byte ranges. It never reads
//! the live filesystem and never repairs source text. Paragraph boundaries are atomic
//! because a half sentence is not a translatable unit.

use crate::utilities::source_evolution::{
    SOURCE_CHANGE_ALGORITHM, SourceChange, SourceChangeId, SourceChangeKind, SourceChangeSet,
    SourceSpan,
};
use anyhow::Result;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

/// Derive ordered changes from the covered source to the observed source.
pub fn diff_sources(covered: &str, observed: &str) -> Result<SourceChangeSet> {
    let old_paragraphs = paragraphs(covered);
    let new_paragraphs = paragraphs(observed);
    let old_texts: Vec<&str> = old_paragraphs
        .iter()
        .map(|paragraph| paragraph.text)
        .collect();
    let new_texts: Vec<&str> = new_paragraphs
        .iter()
        .map(|paragraph| paragraph.text)
        .collect();
    let ops = similar::capture_diff_slices(similar::Algorithm::Myers, &old_texts, &new_texts);

    let mut changes = Vec::new();
    let mut region: Option<(usize, usize, usize, usize)> = None;
    let mut occurrences: HashMap<String, usize> = HashMap::new();

    for op in ops {
        if op.tag() == similar::DiffTag::Equal {
            flush_region(
                covered,
                observed,
                &old_paragraphs,
                &new_paragraphs,
                &mut region,
                &mut occurrences,
                &mut changes,
            )?;
            continue;
        }
        let old = op.old_range();
        let new = op.new_range();
        region = Some(match region {
            None => (old.start, old.end, new.start, new.end),
            Some((old_start, old_end, new_start, new_end)) => (
                old_start.min(old.start),
                old_end.max(old.end),
                new_start.min(new.start),
                new_end.max(new.end),
            ),
        });
    }
    flush_region(
        covered,
        observed,
        &old_paragraphs,
        &new_paragraphs,
        &mut region,
        &mut occurrences,
        &mut changes,
    )?;

    let digest_material = changes
        .iter()
        .map(|change| {
            format!(
                "{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
                change.id,
                change.kind.as_str(),
                change.old.start,
                change.old.end,
                change.new.start,
                change.new.end,
                change.new.text.len()
            )
        })
        .collect::<Vec<_>>()
        .join("\u{1e}");
    let digest = hex_digest(&format!("{SOURCE_CHANGE_ALGORITHM}\u{1e}{digest_material}"));
    let set = SourceChangeSet {
        algorithm: SOURCE_CHANGE_ALGORITHM.to_owned(),
        digest,
        changes,
    };
    set.validate()?;
    Ok(set)
}

fn flush_region(
    covered: &str,
    observed: &str,
    old_paragraphs: &[Paragraph<'_>],
    new_paragraphs: &[Paragraph<'_>],
    region: &mut Option<(usize, usize, usize, usize)>,
    occurrences: &mut HashMap<String, usize>,
    changes: &mut Vec<SourceChange>,
) -> Result<()> {
    let Some((old_start, old_end, new_start, new_end)) = region.take() else {
        return Ok(());
    };
    let old_span_start = paragraph_start(old_paragraphs, old_start, covered.len());
    let old_span_end = paragraph_end(old_paragraphs, old_start, old_end, covered.len());
    let new_span_start = paragraph_start(new_paragraphs, new_start, observed.len());
    let new_span_end = paragraph_end(new_paragraphs, new_start, new_end, observed.len());
    let old_text = covered[old_span_start..old_span_end].to_owned();
    let new_text = observed[new_span_start..new_span_end].to_owned();
    let kind = match (old_text.is_empty(), new_text.is_empty()) {
        (true, false) => SourceChangeKind::Insert,
        (false, false) => SourceChangeKind::Replace,
        (false, true) => SourceChangeKind::Delete,
        (true, true) => return Ok(()),
    };
    let before = old_start
        .checked_sub(1)
        .and_then(|index| old_paragraphs.get(index))
        .map(|paragraph| paragraph.text)
        .unwrap_or("");
    let after = old_paragraphs
        .get(old_end)
        .map(|paragraph| paragraph.text)
        .unwrap_or("");
    let material = format!(
        "{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
        kind.as_str(),
        old_text,
        new_text,
        before,
        after
    );
    let base = hex_digest(&material);
    let occurrence = occurrences.entry(base.clone()).or_insert(0);
    let id = if *occurrence == 0 {
        base
    } else {
        hex_digest(&format!("{base}#{occurrence}"))
    };
    *occurrence += 1;

    let old_span = SourceSpan {
        start: old_span_start,
        end: old_span_end,
        text: old_text,
    };
    let new_span = SourceSpan {
        start: new_span_start,
        end: new_span_end,
        text: new_text,
    };
    let change = SourceChange {
        id: SourceChangeId::try_from(id)?,
        kind,
        old: old_span,
        new: new_span,
    };
    change.validate()?;
    changes.push(change);
    Ok(())
}

fn paragraph_start(paragraphs: &[Paragraph<'_>], index: usize, source_len: usize) -> usize {
    paragraphs
        .get(index)
        .map_or(source_len, |paragraph| paragraph.start)
}

fn paragraph_end(
    paragraphs: &[Paragraph<'_>],
    start: usize,
    end: usize,
    source_len: usize,
) -> usize {
    if end > start {
        paragraphs[end - 1].end
    } else {
        paragraph_start(paragraphs, start, source_len)
    }
}

fn hex_digest(value: &str) -> String {
    Sha256::digest(value.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[derive(Debug, Clone, Copy)]
struct Paragraph<'a> {
    start: usize,
    end: usize,
    text: &'a str,
}

/// Paragraphs are separated by blank lines. A paragraph's text excludes its
/// terminating line ending and the blank separator, so deleting the final paragraph
/// or changing blank-line formatting cannot masquerade as a prose change. Internal
/// line endings remain part of the paragraph.
fn paragraphs(source: &str) -> Vec<Paragraph<'_>> {
    let mut result = Vec::new();
    let bytes = source.as_bytes();
    let mut position = 0usize;
    while position < bytes.len() {
        while position < bytes.len() && matches!(bytes[position], b'\n' | b'\r') {
            position += 1;
        }
        if position >= bytes.len() {
            break;
        }
        let start = position;
        let mut end = bytes.len();
        let mut cursor = position;
        while cursor < bytes.len() {
            if bytes[cursor] == b'\n' {
                let mut lookahead = cursor + 1;
                if lookahead < bytes.len() && bytes[lookahead] == b'\r' {
                    lookahead += 1;
                }
                if lookahead < bytes.len() && bytes[lookahead] == b'\n' {
                    end = cursor;
                    break;
                }
            }
            cursor += 1;
        }
        while end > start && matches!(bytes[end - 1], b'\n' | b'\r') {
            end -= 1;
        }
        if start < end {
            result.push(Paragraph {
                start,
                end,
                text: &source[start..end],
            });
        }
        position = end;
    }
    result
}
