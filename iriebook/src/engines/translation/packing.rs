//! Units the context packer consumes.
//!
//! A unit is the smallest thing a batch may split at. Translation supplies single-text units;
//! assessment supplies aligned source/translation pairs. The pair's construction **is** the
//! alignment validation: the payload is private and there is no public literal variant, so the
//! packer cannot be handed a pair that was never checked. This is the chapter-lease distinction
//! applied to a type: a rule is only as good as the absence of a path around it.

use crate::engines::translation::context_budget::{Passage, passages};

/// Why a captured source and its working translation cannot be assessed as one aligned set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlignmentRefusal {
    pub source_passages: u32,
    pub translation_passages: u32,
}

/// The smallest thing a batch may split at. Its payload is private; the only ways to obtain one
/// are [`PackUnit::single`] and [`aligned_units`].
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
        return Err(AlignmentRefusal {
            source_passages: source_passages.len() as u32,
            translation_passages: translation_passages.len() as u32,
        });
    }
    Ok(source_passages
        .into_iter()
        .zip(translation_passages)
        .map(|(source, translation)| PackUnit {
            kind: UnitKind::Paired {
                source,
                translation,
            },
        })
        .collect())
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
