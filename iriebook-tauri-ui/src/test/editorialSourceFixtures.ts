import type { EditorSourcePlan, EditorSourcePreview, EditorWorkspace } from "../bindings";

export function sourceWorkspace(): EditorWorkspace {
  return { requires_reconnect: false, edition_id: "edition", checkpoint_id: "checkpoint", revision: "reviewed", saved_revision: "saved", dirty: false,
    source_matches_at_last_refresh: false, chapters: ["old-one", "retained"].map(id => ({ id, heading: id, kind: "chapter", source: "Captured source",
      text: `Wording ${id}`, saved_text: `Wording ${id}`, saved: true, accepted: false, edited_since_acceptance: false,
      retained: id === "retained", retired: false, observed_source_differs: true, acceptances: [] })),
    review: { id: "review", source_changed: true, translation_changed: false, saved_state_changed: false,
      observed_revision: "saved", observed_chapters: [], external_source: "## New\nNew source\n", external_translation: "Wording old-oneWording retained" } };
}

export function sourcePreview(): EditorSourcePreview {
  return { review_id: "review", checkpoint_revision: "reviewed", unresolved_previous: ["retained"],
    previous: ["old-one", "retained"].map(id => ({ id, source: `Captured ${id}`, saved: `Wording ${id}`, pending: `Wording ${id}` })),
    sections: [{ index: 0, heading: "New", kind: "chapter", text: "## New\r\nNew source\r\n", matched_previous: "old-one", uncertain: false, new_section: false },
      { index: 1, heading: "Ambiguous", kind: "chapter", text: "## Ambiguous\nSource\n", matched_previous: null, uncertain: true, new_section: true }] };
}

export function sourcePlan(): EditorSourcePlan {
  return { review_id: "review", checkpoint_revision: "reviewed", active: [{ section_index: 0, previous: "old-one" }, { section_index: 1, previous: null }], retained: ["retained"] };
}
