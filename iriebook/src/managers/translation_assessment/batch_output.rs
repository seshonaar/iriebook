//! Store provider attempts together under the original planned batch. A retry does not
//! change its durable scope or the meaning of existing report anchors.

use crate::{
    resource_access::translation_provider::{FinishReason, TranslationResponse},
    utilities::{
        assessment::{BatchOutcome, ModelResponse, Violation, resolve_batch, resolve_findings},
        chapter_operations::TokenUsage,
    },
};
use serde::{Deserialize, Serialize};
use std::ops::Range;

const HEADER: &str = "iriebook assessment batch attempts/v1\n";

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BatchOutput {
    attempts: Vec<Attempt>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Attempt {
    passages: Range<usize>,
    response: TranslationResponse,
}

impl BatchOutput {
    pub(super) fn record(&mut self, passages: Range<usize>, response: TranslationResponse) {
        self.attempts.push(Attempt { passages, response });
    }

    pub(super) fn snapshot(&self) -> serde_json::Result<String> {
        Ok(format!("{HEADER}{}", serde_json::to_string(self)?))
    }

    pub(super) fn usage(&self) -> Option<TokenUsage> {
        self.attempts.iter().try_fold(
            TokenUsage {
                input_tokens: 0,
                output_tokens: 0,
            },
            |total, attempt| {
                let usage = attempt.response.usage.as_ref()?;
                Some(TokenUsage {
                    input_tokens: total.input_tokens.saturating_add(usage.input_tokens),
                    output_tokens: total.output_tokens.saturating_add(usage.output_tokens),
                })
            },
        )
    }
}

pub(super) fn resolve(batch: u32, passages: &[&str], snapshot: &str) -> BatchOutcome {
    let Some(data) = snapshot.strip_prefix(HEADER) else {
        return resolve_batch(batch, &passages.concat(), snapshot);
    };
    let stored: BatchOutput = match serde_json::from_str(data) {
        Ok(stored) => stored,
        Err(error) => return BatchOutcome::Invalid(Violation::Malformed(error.to_string())),
    };
    if stored.attempts.last().is_some_and(|attempt| {
        attempt.response.finish == FinishReason::Truncated && attempt.passages.len() == 1
    }) {
        return BatchOutcome::Invalid(Violation::OutputLimit);
    }
    let mut findings = Vec::new();
    let mut covered = 0;
    for attempt in stored.attempts {
        match attempt.response.finish {
            FinishReason::Truncated if attempt.passages.len() > 1 => continue,
            FinishReason::Complete => {}
            _ => return malformed("Provider did not finish the assessment response"),
        }
        let Some(slice) = passages.get(attempt.passages.clone()) else {
            return malformed("Assessment retry falls outside the batch");
        };
        if slice.is_empty() || attempt.passages.start != covered {
            return malformed("Assessment retries do not cover consecutive passages");
        }
        covered = attempt.passages.end;
        let parsed: ModelResponse = match serde_json::from_str(&attempt.response.text) {
            Ok(parsed) => parsed,
            Err(error) => return BatchOutcome::Invalid(Violation::Malformed(error.to_string())),
        };
        let slice = slice.concat();
        for finding in parsed.findings {
            findings.push(
                if !finding.target.trim().is_empty() && !slice.contains(&finding.target) {
                    Err(Violation::TargetAbsent {
                        index: findings.len(),
                    })
                } else {
                    Ok(finding)
                },
            );
        }
    }
    if covered != passages.len() {
        return malformed("Assessment retries did not cover the full batch");
    }
    resolve_findings(batch, &passages.concat(), findings)
}

fn malformed(message: &str) -> BatchOutcome {
    BatchOutcome::Invalid(Violation::Malformed(message.into()))
}
