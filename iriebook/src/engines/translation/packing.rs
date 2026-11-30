//! Units the context packer consumes.
//!
//! A unit is the smallest thing a batch may split at. Translation supplies single-text units;
//! assessment supplies aligned source/translation pairs. The pair's construction **is** the
//! alignment validation: the payload is private and there is no public literal variant, so the
//! packer cannot be handed a pair that was never checked. This is the chapter-lease distinction
//! applied to a type: a rule is only as good as the absence of a path around it.

use crate::engines::{
    traits::TranslationContextEngine,
    translation::context_budget::{Passage, estimate_tokens, passages},
};

const ASSESSMENT_LINES: &str = "assessment_nonblank_lines/v1";

/// Retain byte-exact slices for report anchors, attaching blank lines to nearby content.
fn assessment_lines(text: &str) -> Vec<Passage<'_>> {
    let mut starts = Vec::new();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if !line.trim().is_empty() {
            starts.push(if starts.is_empty() { 0 } else { offset });
        }
        offset += line.len();
    }
    starts
        .iter()
        .copied()
        .zip(starts.iter().copied().skip(1).chain([text.len()]))
        .enumerate()
        .map(|(index, (start, end))| Passage {
            index: index as u32,
            start,
            end,
            text: &text[start..end],
            estimated_tokens: estimate_tokens(&text[start..end]),
        })
        .collect()
}

/// Reconstruct the segmentation recorded by an assessment, including existing plans.
pub fn assessment_passages<'a>(
    text: &'a str,
    engine: &dyn TranslationContextEngine,
    algorithm: &str,
) -> Option<Vec<Passage<'a>>> {
    if algorithm == ASSESSMENT_LINES {
        Some(assessment_lines(text))
    } else if algorithm == engine.segmenter() {
        Some(engine.segment(text))
    } else {
        None
    }
}

pub struct AssessmentPairing<'a> {
    pub algorithm: &'static str,
    pub source: Vec<Passage<'a>>,
    translation: Vec<Passage<'a>>,
}

impl<'a> AssessmentPairing<'a> {
    pub fn units(&self) -> Vec<PackUnit<'a>> {
        pair_passages(
            self.source.iter().cloned(),
            self.translation.iter().cloned(),
        )
    }

    pub fn finer_pairing(&self, source: &'a str, translation: &'a str) -> Option<Self> {
        if self.algorithm == ASSESSMENT_LINES {
            return None;
        }
        assessment_line_pairing(source, translation)
    }
}

/// Keep the normal block pairing when it fits. For spacing-only discrepancies, fall
/// back to one unit per nonblank manuscript line without changing either snapshot.
pub fn assessment_pairing<'a>(
    source: &'a str,
    translation: &'a str,
    engine: &dyn TranslationContextEngine,
) -> Result<AssessmentPairing<'a>, AlignmentRefusal> {
    let source_blocks = engine.segment(source);
    let translation_blocks = engine.segment(translation);
    if source_blocks.len() == translation_blocks.len() {
        return Ok(AssessmentPairing {
            algorithm: engine.segmenter(),
            source: source_blocks,
            translation: translation_blocks,
        });
    }
    assessment_line_pairing(source, translation).ok_or_else(|| {
        alignment_refusal(
            source,
            translation,
            source_blocks.len(),
            translation_blocks.len(),
        )
    })
}

fn assessment_line_pairing<'a>(
    source: &'a str,
    translation: &'a str,
) -> Option<AssessmentPairing<'a>> {
    let source = assessment_lines(source);
    let translation = assessment_lines(translation);
    (!source.is_empty() && source.len() == translation.len()).then_some(AssessmentPairing {
        algorithm: ASSESSMENT_LINES,
        source,
        translation,
    })
}

/// Why a captured source and its working translation cannot be assessed as one aligned set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlignmentRefusal {
    pub source_passages: u32,
    pub translation_passages: u32,
    /// One-based lines at the first visible layout difference, not a semantic alignment.
    pub source_line: u32,
    pub translation_line: u32,
}

fn numbered_content_lines(text: &str) -> impl Iterator<Item = u32> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, _)| index as u32 + 1)
}

fn alignment_refusal(
    source: &str,
    translation: &str,
    source_passages: usize,
    translation_passages: usize,
) -> AlignmentRefusal {
    let mut source_lines = numbered_content_lines(source);
    let mut translation_lines = numbered_content_lines(translation);
    let (mut source_line, mut translation_line) = (1, 1);
    loop {
        let left = source_lines.next();
        let right = translation_lines.next();
        // If one side runs out, keep its last content line as an orienting landmark.
        source_line = left.unwrap_or(source_line);
        translation_line = right.unwrap_or(translation_line);
        if left != right || left.is_none() {
            break;
        }
    }
    AlignmentRefusal {
        source_passages: source_passages as u32,
        translation_passages: translation_passages as u32,
        source_line,
        translation_line,
    }
}

/// The smallest thing a batch may split at. Its payload is private; the only ways to obtain one
/// are [`PackUnit::single`], [`aligned_units`] and [`AssessmentPairing::units`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackUnit<'a> {
    kind: UnitKind<'a>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum UnitKind<'a> {
    Single(Passage<'a>),
    Paired {
        source: Passage<'a>,
        translation: Passage<'a>,
    },
}

impl<'a> PackUnit<'a> {
    /// One passage of a single text. Infallible: a text cannot misalign with itself, but it is
    /// still a constructor rather than a public field, so there is one rule for every unit.
    pub fn single(passage: Passage<'a>) -> Self {
        Self {
            kind: UnitKind::Single(passage),
        }
    }

    /// The unit's position in the source. Assessment pairs share the source index.
    pub fn index(&self) -> u32 {
        match &self.kind {
            UnitKind::Single(passage) => passage.index,
            UnitKind::Paired { source, .. } => source.index,
        }
    }

    /// Tokens this unit contributes: the source passage, plus the translation passage when the
    /// unit is a pair. Nothing is ever split below a unit.
    pub fn estimated_tokens(&self) -> u32 {
        match &self.kind {
            UnitKind::Single(passage) => passage.estimated_tokens,
            UnitKind::Paired {
                source,
                translation,
            } => source
                .estimated_tokens
                .saturating_add(translation.estimated_tokens),
        }
    }

    /// The source passage, for a single text or the source half of a pair.
    pub fn source(&self) -> &Passage<'a> {
        match &self.kind {
            UnitKind::Single(passage) => passage,
            UnitKind::Paired { source, .. } => source,
        }
    }

    /// The translation passage of a pair; `None` for a single-text unit.
    pub fn translation(&self) -> Option<&Passage<'a>> {
        match &self.kind {
            UnitKind::Single(_) => None,
            UnitKind::Paired { translation, .. } => Some(translation),
        }
    }
}

/// Units for one text. The infallible entry point the translation planner uses.
pub fn single_units(source: &str) -> Vec<PackUnit<'_>> {
    passages(source).into_iter().map(PackUnit::single).collect()
}

/// The only way to build paired units: segment both texts, refuse a divergence, then pair by
/// index. Passage counts, not byte lengths, are the alignment fact: the translator protocol
/// promises preserved paragraph boundaries, and a mismatch is evidence rather than something to
/// guess around.
pub fn aligned_units<'a>(
    source: &'a str,
    translation: &'a str,
) -> Result<Vec<PackUnit<'a>>, AlignmentRefusal> {
    let source_passages = passages(source);
    let translation_passages = passages(translation);
    if source_passages.len() != translation_passages.len() {
        return Err(alignment_refusal(
            source,
            translation,
            source_passages.len(),
            translation_passages.len(),
        ));
    }
    Ok(pair_passages(source_passages, translation_passages))
}

fn pair_passages<'a>(
    source: impl IntoIterator<Item = Passage<'a>>,
    translation: impl IntoIterator<Item = Passage<'a>>,
) -> Vec<PackUnit<'a>> {
    source
        .into_iter()
        .zip(translation)
        .map(|(source, translation)| PackUnit {
            kind: UnitKind::Paired {
                source,
                translation,
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_text_yields_one_unit_per_passage() {
        let units = single_units("One.\n\nTwo.\n\nThree.\n");
        assert_eq!(units.len(), 3);
        assert_eq!(
            units.iter().map(PackUnit::index).collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
        assert!(units.iter().all(|unit| unit.translation().is_none()));
        assert_eq!(units[0].source().text, "One.\n\n");
    }

    #[test]
    fn aligned_units_pair_by_index_and_count_both_halves() {
        let units = aligned_units("Unu.\n\nDoi.\n", "One.\n\nTwo.\n").unwrap();
        assert_eq!(units.len(), 2);
        assert_eq!(units[1].index(), 1);
        assert_eq!(units[1].source().text, "Doi.\n");
        assert_eq!(units[1].translation().unwrap().text, "Two.\n");
        assert_eq!(
            units[1].estimated_tokens(),
            units[1].source().estimated_tokens + units[1].translation().unwrap().estimated_tokens
        );
    }

    #[test]
    fn divergence_refuses_and_reports_both_counts() {
        let refusal = aligned_units("Unu.\n\nDoi.\n\nTrei.\n", "One.\n").unwrap_err();
        assert_eq!(refusal.source_passages, 3);
        assert_eq!(refusal.translation_passages, 1);
    }

    #[test]
    fn pairing_is_deterministic() {
        let first = aligned_units("Unu.\n\nDoi.\n", "One.\n\nTwo.\n").unwrap();
        let second = aligned_units("Unu.\n\nDoi.\n", "One.\n\nTwo.\n").unwrap();
        assert_eq!(first, second);
    }
}
