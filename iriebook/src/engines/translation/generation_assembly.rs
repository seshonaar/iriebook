//! Assemble a completed generation attempt into editable chapter Markdown.
//!
//! The provider answers in passage frames so validation can attribute every paragraph. The
//! persisted batch snapshots are the durable evidence; this engine only turns those validated
//! responses back into the chapter shape the editor stores. It never invents text, repairs a
//! missing passage, or claims semantic fidelity.

use crate::engines::translation::protocol;
use anyhow::{Result, ensure};

/// Join validated batch responses in batch and passage order.
///
/// Each frame body is trimmed only of surrounding newlines. Markdown hard-break spaces,
/// indentation and inline structure stay untouched. Paragraphs are separated by one blank line,
/// matching the source segmenter's `blank_line_paragraphs/v1` boundary rule.
pub fn assemble_batches<'a>(batches: impl IntoIterator<Item = (u32, &'a str)>) -> Result<String> {
    let mut ordered: Vec<(u32, &str)> = batches.into_iter().collect();
    ordered.sort_by_key(|(index, _)| *index);

    let mut passages = Vec::new();
    for (batch_index, response) in ordered {
        let mut frames = protocol::parse_frames(response);
        frames.sort_by_key(|(index, _)| *index);
        for (passage_index, body) in frames {
            passages.push((batch_index, passage_index, body));
        }
    }

    ensure!(
        !passages.is_empty(),
        "Generated output contains no passage frames"
    );
    let text = passages
        .into_iter()
        .map(|(_, _, body)| body.trim_matches(|character| character == '\r' || character == '\n'))
        .filter(|body| !body.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    ensure!(
        !text.trim().is_empty(),
        "Generated output contains no usable text"
    );
    Ok(format!("{text}\n"))
}

#[cfg(test)]
#[path = "generation_assembly_tests.rs"]
mod tests;
