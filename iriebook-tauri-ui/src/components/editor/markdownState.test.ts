import { describe, expect, it } from "vitest";
import { EditorState, Transaction, type TransactionSpec } from "@codemirror/state";
import { insertNewline, redo, undo } from "@codemirror/commands";
import { replaceAll, SearchQuery, setSearchQuery } from "@codemirror/search";
import { EditorView } from "@codemirror/view";
import { createMarkdownState } from "./markdownState";

function editor(text: string, readOnly = false) {
  const target = {
    state: createMarkdownState(text, readOnly),
    dispatch(transaction: Transaction | TransactionSpec) {
      target.state = transaction instanceof Transaction ? transaction.state : target.state.update(transaction).state;
    },
  };
  return target;
}

describe("Markdown editor text contract", () => {
  it.each(["", "## One\r\n\r\nCafé 🦇\nLast\r\n", "a\rb\n", "```md\n## Literal\n```\n", "a  \n\t b"])(
    "preserves exact Markdown including mixed line endings: %j", text => {
      const target = editor(text);
      expect(target.state.sliceDoc()).toBe(text);
      target.dispatch(target.state.update({ changes: { from: target.state.doc.length, insert: "é" } }));
      expect(target.state.sliceDoc()).toBe(text + "é");
      expect(undo(target)).toBe(true);
      expect(target.state.sliceDoc()).toBe(text);
      expect(redo(target)).toBe(true);
      expect(target.state.sliceDoc()).toBe(text + "é");
    },
  );

  it("search/replace and undo leave unrelated Markdown bytes untouched", () => {
    const target = new EditorView({ state: createMarkdownState("## Café\r\nOld 🦇\r\nOld\n", false) });
    try {
      target.dispatch(target.state.update({ effects: setSearchQuery.of(new SearchQuery({ search: "Old", replace: "New" })) }));
      expect(replaceAll(target)).toBe(true);
      expect(target.state.sliceDoc()).toBe("## Café\r\nNew 🦇\r\nNew\n");
      expect(undo(target)).toBe(true);
      expect(target.state.sliceDoc()).toBe("## Café\r\nOld 🦇\r\nOld\n");
    } finally { target.destroy(); }
  });

  it("read-only state blocks editing commands but preserves selectable text", () => {
    const target = editor("Source 🦇\r\n", true);
    expect(target.state.facet(EditorState.readOnly)).toBe(true);
    insertNewline(target);
    expect(target.state.sliceDoc()).toBe("Source 🦇\r\n");
  });
});
