import { describe, expect, it } from "vitest";
import { EditorView } from "@codemirror/view";
import type { OverlaySpan } from "../../bindings";
import { createMarkdownState } from "./markdownState";
import { applyOverlays, markdownOverlays, overlaySpanAt } from "./markdownOverlays";

const span: OverlaySpan = {
  id: "finding:finding-1",
  kind: "finding",
  side: "translation",
  start: 4,
  end: 11,
  snapshot_id: "snapshot-current",
  detail: "Dry tone.",
  suggested_text: "lamp",
  finding_id: "finding-1",
  knowledge_id: null,
  category: "voice",
  severity: "major",
  target: "lantern",
  applicability: "ready",
  source_term: null,
  preferred: null,
  change_id: null,
  action: null,
  target_state: null,
};
const labels = { [span.id]: "Assessment finding label" };
const titles = { [span.id]: "Assessment finding label — Dry tone. — Suggestion: lamp" };

function editor(text = "The lantern burned low.") {
  return new EditorView({ state: createMarkdownState(text, false, markdownOverlays) });
}

describe("markdown overlay projection", () => {
  it("consumes Rust UTF-16 ranges once and exposes accessible activation data", () => {
    const view = editor();
    applyOverlays(view, [span], labels, titles);
    const mark = view.dom.querySelector<HTMLElement>("[data-overlay-id='finding:finding-1']");
    expect(mark).not.toBeNull();
    expect(mark).toHaveAttribute("data-overlay-kind", "finding");
    expect(mark).toHaveAttribute("data-finding-id", "finding-1");
    expect(mark).toHaveAttribute("data-snapshot-id", "snapshot-current");
    expect(mark).toHaveAttribute("data-overlay-start", "4");
    expect(mark).toHaveAttribute("data-overlay-end", "11");
    expect(mark).toHaveAttribute("data-overlay-offset-unit", "utf16");
    expect(mark).toHaveAttribute("aria-label", "Assessment finding label");
    expect(mark).toHaveAttribute("title", "Assessment finding label — Dry tone. — Suggestion: lamp");
    expect(overlaySpanAt(mark, [span])).toEqual(span);
    view.destroy();
  });

  it("clears snapshot-specific marks when the document changes", () => {
    const view = editor();
    applyOverlays(view, [span], labels, titles);
    expect(view.state.field(markdownOverlays).size).toBe(1);
    view.dispatch({ changes: { from: 0, insert: "New " } });
    expect(view.state.field(markdownOverlays).size).toBe(0);
    view.destroy();
  });

  it("does not place a range beyond the current document", () => {
    const view = editor("short");
    applyOverlays(view, [span], labels, titles);
    expect(view.state.field(markdownOverlays).size).toBe(0);
    view.destroy();
  });
});
