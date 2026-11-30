//! Assemble a completed generation attempt into editable chapter Markdown.
//!
//! The provider answers in passage frames so validation can attribute every paragraph. The
//! persisted batch snapshots are the durable evidence; this engine only turns those validated
//! responses back into the chapter shape the editor stores. It never invents text, repairs a
//! missing passage, or claims semantic fidelity.

use super::{context_budget::Passage, protocol};
use anyhow::{Context, Result, ensure};

/// Rebuild the chapter from translated paragraph lines using its captured source layout.
pub fn assemble_batches<'a>(
    batches: impl IntoIterator<Item = (u32, &'a [Passage<'a>], &'a str)>,
) -> Result<String> {
    let mut ordered: Vec<_> = batches.into_iter().collect();
    ordered.sort_by_key(|(index, _, _)| *index);

    let mut text = String::new();
    for (batch, source, response) in ordered {
        let mut frames = protocol::parse_frames(response);
        frames.sort_by_key(|(index, _)| *index);
        ensure!(
            !frames.is_empty(),
            "Batch {batch} contains no passage frames"
        );
        ensure!(
            frames.len() == source.len(),
            "Batch {batch} has the wrong number of passage frames"
        );
        for ((expected, passage), (number, translation)) in (1..).zip(source).zip(frames) {
            ensure!(
                expected == number,
                "Batch {batch} is missing passage {expected}"
            );
            let restored = restore_layout(passage.text, translation).with_context(|| {
                format!("Batch {batch}, passage {number}: translated paragraph count differs from the source")
            })?;
            text.push_str(&restored);
        }
    }

    ensure!(
        !text.trim().is_empty(),
        "Generated output contains no usable text"
    );
    Ok(text)
}

pub(super) fn content_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|line| !line.trim().is_empty())
}

fn restore_layout(source: &str, translation: &str) -> Option<String> {
    let mut translated_lines = content_lines(translation);
    let mut restored = String::with_capacity(translation.len());
    for line in source.split_inclusive('\n') {
        if line.trim().is_empty() {
            restored.push_str(line);
        } else {
            restored.push_str(translated_lines.next()?);
            if line.ends_with("\r\n") {
                restored.push_str("\r\n");
            } else if line.ends_with('\n') {
                restored.push('\n');
            }
        }
    }
    translated_lines.next().is_none().then_some(restored)
}

#[cfg(test)]
#[path = "generation_assembly_tests.rs"]
mod tests;
