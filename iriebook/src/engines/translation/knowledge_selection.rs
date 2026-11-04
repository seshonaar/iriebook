//! Deterministic selection of edition knowledge for one batch.
//!
//! Knowledge is elastic material with a declared cap. Guidance (authorial voice, world facts,
//! edition guidance) is always included first and refuses the plan when it cannot fit;
//! terminology enters only where its source term occurs in the batch and only while it fits.
//! Nothing here rewrites an entry: selection decides *what* is sent, never what it says.

use crate::utilities::translation_knowledge::{
    Guidance, KnowledgeEntry, KnowledgeKind, Terminology,
};
use crate::engines::translation::context_budget::estimate_tokens;

/// Identity of these selection rules. A plan records it and a resume refuses when the build
/// would select differently, exactly as it does for segmentation.
pub const SELECTOR: &str = "knowledge_selection/v1";

/// Share of per-batch input reserved for knowledge. A cap, not a target: the reserve is the
/// smaller of this share and the rendered active knowledge, so a small knowledge file does not
/// reserve space it cannot use.
pub const SHARE_PERCENT: u32 = 20;

/// Why a selection could not be made at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionRefusal {
    pub guidance_tokens: u32,
    pub allowance_tokens: u32,
}

/// What one batch will carry, plus the facts a preview discloses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedKnowledge {
    /// Rendered, labelled block. Empty when nothing was selected.
    pub text: String,
    pub guidance_tokens: u32,
    pub terminology_tokens: u32,
    pub guidance_entries: u32,
    pub terminology_included: u32,
    /// Relevant to this batch but did not fit the allowance.
    pub terminology_omitted: u32,
    /// Active terminology that does not occur in this batch, so it was not considered.
    pub terminology_irrelevant: u32,
}

impl SelectedKnowledge {
    pub fn tokens(&self) -> u32 {
        self.guidance_tokens.saturating_add(self.terminology_tokens)
    }
}

/// The allowance for one batch: a fixed share of available input, capped by what the active
/// knowledge could possibly render to. Passages are not needed, so the plan can reserve before
/// it packs.
pub fn allowance(available_input: u32, active: &[KnowledgeEntry]) -> u32 {
    let share = available_input.saturating_mul(SHARE_PERCENT) / 100;
    share.min(rendered_active_tokens(active))
}

/// Tokens the guidance entries alone need. The plan refuses when this exceeds the allowance:
/// guidance is never silently shortened or dropped.
pub fn guidance_tokens(active: &[KnowledgeEntry]) -> u32 {
    if guidance_text(active).is_empty() {
        0
    } else {
        estimate_tokens(&guidance_text(active))
    }
}

/// Upper bound of any selection: guidance plus every active terminology entry, rendered.
pub fn rendered_active_tokens(active: &[KnowledgeEntry]) -> u32 {
    let text = render_all(active);
    if text.is_empty() {
        0
    } else {
        estimate_tokens(&text)
    }
}

/// Select for one batch. Deterministic: same entries, passages and allowance give the same
/// text and counts, which is what makes a resume safe to recompute.
pub fn select(
    active: &[KnowledgeEntry],
    passages: &[&str],
    allowance_tokens: u32,
) -> Result<SelectedKnowledge, SelectionRefusal> {
    let guidance = guidance_text(active);
    let guidance_tokens = if guidance.is_empty() {
        0
    } else {
        estimate_tokens(&guidance)
    };
    if guidance_tokens > allowance_tokens {
        return Err(SelectionRefusal {
            guidance_tokens,
            allowance_tokens,
        });
    }
    let guidance_entries = active
        .iter()
        .filter(|entry| !matches!(entry.kind, KnowledgeKind::Terminology(_)))
        .count() as u32;
    // Terminology shares the allowance with the guidance it follows; it may only use what is
    // left, never the whole cap again.
    let remaining = allowance_tokens.saturating_sub(guidance_tokens);

    let lower: Vec<String> = passages.iter().map(|passage| passage.to_lowercase()).collect();
    let mut terminology = String::new();
    let mut terminology_tokens = 0u32;
    let mut included = 0u32;
    let mut omitted = 0u32;
    let mut irrelevant = 0u32;
    for entry in active {
        let KnowledgeKind::Terminology(term) = &entry.kind else {
            continue;
        };
        if !lower
            .iter()
            .any(|passage| passage.contains(&term.source.to_lowercase()))
        {
            irrelevant += 1;
            continue;
        }
        let line = terminology_line(term);
        let line_tokens = estimate_tokens(&line);
        if terminology_tokens.saturating_add(line_tokens) > remaining {
            omitted += 1;
            continue;
        }
        terminology_tokens = terminology_tokens.saturating_add(line_tokens);
        terminology.push_str(&line);
        included += 1;
    }

    let mut text = guidance;
    if !terminology.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str("Terminology for this batch:\n");
        text.push_str(&terminology);
    }
    Ok(SelectedKnowledge {
        text,
        guidance_tokens,
        terminology_tokens,
        guidance_entries,
        terminology_included: included,
        terminology_omitted: omitted,
        terminology_irrelevant: irrelevant,
    })
}

fn render_all(active: &[KnowledgeEntry]) -> String {
    let mut text = guidance_text(active);
    let mut terminology = String::new();
    for entry in active {
        if let KnowledgeKind::Terminology(term) = &entry.kind {
            terminology.push_str(&terminology_line(term));
        }
    }
    if !terminology.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str("Terminology:\n");
        text.push_str(&terminology);
    }
    text
}

/// Guidance in a fixed category order, each entry verbatim. The order is a presentation rule,
/// not a priority vote: all of it is binding.
fn guidance_text(active: &[KnowledgeEntry]) -> String {
    let mut text = String::new();
    for (category, label) in [
        (KnowledgeCategoryLabel::Voice, "Authorial voice:"),
        (KnowledgeCategoryLabel::World, "World facts:"),
        (KnowledgeCategoryLabel::Edition, "Edition guidance:"),
    ] {
        let mut any = false;
        for entry in active {
            if category.matches(&entry.kind) {
                if !any {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(label);
                    text.push('\n');
                    any = true;
                }
                text.push_str(&guidance_line(guidance(entry)));
            }
        }
    }
    text
}

enum KnowledgeCategoryLabel {
    Voice,
    World,
    Edition,
}

impl KnowledgeCategoryLabel {
    fn matches(&self, kind: &KnowledgeKind) -> bool {
        matches!(
            (self, kind),
            (Self::Voice, KnowledgeKind::AuthorialVoice(_))
                | (Self::World, KnowledgeKind::WorldFact(_))
                | (Self::Edition, KnowledgeKind::EditionGuidance(_))
        )
    }
}

fn guidance(entry: &KnowledgeEntry) -> &Guidance {
    match &entry.kind {
        KnowledgeKind::AuthorialVoice(guidance)
        | KnowledgeKind::WorldFact(guidance)
        | KnowledgeKind::EditionGuidance(guidance) => guidance,
        KnowledgeKind::Terminology(_) => unreachable!("guidance() is only called for guidance"),
    }
}

fn guidance_line(guidance: &Guidance) -> String {
    format!("- {}\n", guidance.text)
}

fn terminology_line(terminology: &Terminology) -> String {
    format!("- {:?} -> {:?}\n", terminology.source, terminology.preferred)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utilities::translation_knowledge::{Guidance, Terminology};
    use chrono::Utc;

    fn entry(kind: KnowledgeKind) -> KnowledgeEntry {
        KnowledgeEntry::new(kind, "reviewed rationale", Utc::now()).unwrap()
    }

    fn guidance(text: &str) -> KnowledgeKind {
        KnowledgeKind::AuthorialVoice(Guidance { text: text.into() })
    }

    fn term(source: &str, preferred: &str) -> KnowledgeKind {
        KnowledgeKind::Terminology(Terminology {
            source: source.into(),
            preferred: preferred.into(),
        })
    }

    #[test]
    fn guidance_is_complete_and_in_category_order() {
        let active = vec![
            entry(term("hut", "colibă")),
            entry(KnowledgeKind::EditionGuidance(Guidance {
                text: "British spelling.".into(),
            })),
            entry(guidance("Dry wit.")),
            entry(KnowledgeKind::WorldFact(Guidance {
                text: "The village is inland.".into(),
            })),
        ];
        let selected = select(&active, &["A hut."], 10_000).unwrap();
        let voice = selected.text.find("Authorial voice:").unwrap();
        let world = selected.text.find("World facts:").unwrap();
        let edition = selected.text.find("Edition guidance:").unwrap();
        let terminology = selected.text.find("Terminology for this batch:").unwrap();
        assert!(voice < world && world < edition && edition < terminology);
        assert!(selected.text.contains("Dry wit."));
        assert!(selected.text.contains("The village is inland."));
        assert!(selected.text.contains("British spelling."));
        assert_eq!(selected.guidance_entries, 3);
    }

    #[test]
    fn terminology_enters_only_where_its_source_term_occurs() {
        let active = vec![entry(term("Miorița", "Miorița")), entry(term("hut", "colibă"))];
        let selected = select(&active, &["The MIORIȚA ballad."], 10_000).unwrap();
        assert!(selected.text.contains("Miorița")); // case-insensitive relevance
        assert!(!selected.text.contains("colibă"));
        assert_eq!(selected.terminology_included, 1);
        assert_eq!(selected.terminology_irrelevant, 1);
    }

    #[test]
    fn terminology_is_trimmed_before_guidance_is_ever_shortened() {
        let active = vec![entry(guidance("Dry wit.")), entry(term("hut", "colibă"))];
        // Enough for the guidance line, not for the terminology line.
        let guidance_only = select(&active, &["A hut."], 1_000).unwrap().guidance_tokens;
        let selected = select(&active, &["A hut."], guidance_only).unwrap();
        assert!(selected.text.contains("Dry wit."));
        assert!(!selected.text.contains("colibă"));
        assert_eq!(selected.terminology_omitted, 1);
        assert_eq!(selected.terminology_included, 0);
    }

    #[test]
    fn guidance_that_cannot_fit_refuses_instead_of_shrinking() {
        let active = vec![entry(guidance("Dry wit."))];
        let refusal = select(&active, &["A hut."], 0).unwrap_err();
        assert!(refusal.guidance_tokens > 0);
        assert_eq!(refusal.allowance_tokens, 0);
    }

    #[test]
    fn the_allowance_is_a_capped_share_not_a_target() {
        // No knowledge: nothing reserved.
        assert_eq!(allowance(1_000, &[]), 0);
        // A small file reserves only what it could use.
        let small = vec![entry(guidance("Dry wit."))];
        let all = rendered_active_tokens(&small);
        assert_eq!(allowance(1_000, &small), all);
        // A large file is capped at the share.
        let large = vec![entry(guidance(&"x".repeat(3_000)))];
        assert_eq!(allowance(1_000, &large), 200);
    }

    #[test]
    fn selection_is_deterministic() {
        let active = vec![entry(guidance("Dry wit.")), entry(term("hut", "colibă"))];
        let first = select(&active, &["A hut."], 1_000).unwrap();
        let second = select(&active, &["A hut."], 1_000).unwrap();
        assert_eq!(first, second);
    }
}
