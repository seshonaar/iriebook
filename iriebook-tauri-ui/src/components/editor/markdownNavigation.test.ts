import { EditorView } from "@codemirror/view";
import { describe, expect, it } from "vitest";
import { createMarkdownState } from "./markdownState";
import { markdownTarget, navigateMarkdown } from "./markdownNavigation";

describe("Markdown decoration/navigation prototype", () => {
  it("selects and decorates a UTF-16 range in read-only source without changing text", () => {
    const text = "## Source\r\nCafé 🦇\n";
    const view = new EditorView({ state: createMarkdownState(text, true, markdownTarget) });
    try {
      const from = text.indexOf("🦇");
      expect(navigateMarkdown(view, { from, to: from + 2, label: "Expression" })).toBe(true);
      expect(view.state.selection.main.from).toBe(from);
      expect(view.state.selection.main.to).toBe(from + 2);
      expect(view.state.field(markdownTarget).size).toBe(1);
      expect(view.state.sliceDoc()).toBe(text);
      expect(navigateMarkdown(view, { from: -1, to: 999, label: "Stale" })).toBe(false);
      expect(view.state.selection.main.from).toBe(from);
    } finally { view.destroy(); }
  });

  it("clears snapshot-specific decorations on editing without corrupting the text", () => {
    const view = new EditorView({ state: createMarkdownState("Word\r\n", false, markdownTarget) });
    try {
      navigateMarkdown(view, { from: 0, to: 4, label: "Finding" });
      view.dispatch({ changes: { from: 0, insert: "New " } });
      expect(view.state.field(markdownTarget).size).toBe(0);
      expect(view.state.sliceDoc()).toBe("New Word\r\n");
    } finally { view.destroy(); }
  });
});
