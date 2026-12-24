import { fireEvent, render, screen } from "@testing-library/react";
import { EditorView, type BlockInfo } from "@codemirror/view";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorWorkspace } from "../../bindings";
import { EditionEditor } from "./EditionEditor";
import { setScrollSync } from "./manuscriptPreferences";

/**
 * Acceptance for the scroll-sync top anchor offset (production 338affc,
 * docs/translation-editor-workflow.md bcd6514). Drives the real EditionEditor
 * and CodeMirror views with pinned geometry including defaultLineHeight, so
 * the top one-line anchor strip is verified end-to-end in both panes.
 */

function workspace(source: string, text: string): EditorWorkspace {
  return {
    requires_reconnect: false,
    edition_id: "edition",
    checkpoint_id: "checkpoint",
    revision: "r1",
    saved_revision: "r1",
    dirty: false,
    review: null,
    source_matches_at_last_refresh: false,
    chapters: [{
      id: "c0", heading: "One", kind: "chapter", source, text, saved_text: text,
      saved: true, accepted: false, edited_since_acceptance: false, retained: false,
      retired: false, observed_source_differs: false, acceptances: [],
    }],
  };
}

interface PinnedLayout {
  readonly maxScroll: number;
  scrollForParagraph(paragraph: number): number;
}

/** Pin line heights, line height, and viewport geometry for an EditorView. */
function installLayout(
  view: EditorView,
  heights: number[],
  options: { clientHeight: number; paddingTop?: number; lineHeight?: number },
): PinnedLayout {
  const doc = view.state.doc;
  const paddingTop = options.paddingTop ?? 16;
  const lineHeight = options.lineHeight ?? 20;
  const blocks = new Map<number, { from: number; to: number; top: number; bottom: number; height: number }>();
  const paragraphTops: number[] = [];
  let bottom = 0;
  for (let lineNumber = 1; lineNumber <= doc.lines; lineNumber++) {
    const line = doc.line(lineNumber);
    const height = heights[lineNumber - 1] ?? (line.text.trim() ? 20 : 10);
    if (line.text.trim()) paragraphTops.push(bottom);
    blocks.set(lineNumber, { from: line.from, to: line.to, top: bottom, bottom: bottom + height, height });
    bottom += height;
  }
  Object.defineProperty(view, "lineBlockAt", {
    configurable: true,
    value: (pos: number) => blocks.get(doc.lineAt(pos).number)! as unknown as BlockInfo,
  });
  Object.defineProperty(view, "documentPadding", {
    configurable: true,
    value: { top: paddingTop, bottom: paddingTop },
  });
  Object.defineProperty(view, "defaultLineHeight", {
    configurable: true,
    value: lineHeight,
  });
  Object.defineProperty(view.scrollDOM, "clientHeight", {
    configurable: true,
    value: options.clientHeight,
  });
  Object.defineProperty(view.scrollDOM, "scrollHeight", {
    configurable: true,
    value: bottom + paddingTop * 2,
  });
  view.scrollDOM.scrollTop = 0;
  const maxScroll = Math.max(0, bottom + paddingTop * 2 - options.clientHeight);
  return {
    maxScroll,
    scrollForParagraph(paragraph: number) {
      const top = paragraphTops[paragraph - 1];
      if (top === undefined) throw new Error(`paragraph ${paragraph} not found`);
      return Math.min(maxScroll, Math.max(0, top + paddingTop));
    },
  };
}

async function openEditor(sourceText: string, translationText: string) {
  vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
    status: "ok",
    data: { type: "opened", workspace: workspace(sourceText, translationText) },
  });
  render(<EditionEditor bookPath="/edition/manuscript.md" active />);
  const source = EditorView.findFromDOM(
    await screen.findByRole("textbox", { name: "editor.source" }),
  )!;
  const translation = EditorView.findFromDOM(
    screen.getByRole("textbox", { name: "editor.translation" }),
  )!;
  return { source, translation };
}

const SOURCE_TEXT = ["S1", "", "S2", "", "S3", "", "S4"].join("\n");
const TRANSLATION_TEXT = ["T1", "", "T2", "", "T3", "", "T4"].join("\n");

describe("scroll-sync top anchor offset acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setScrollSync(true);
  });
  afterEach(() => {
    setScrollSync(true);
    vi.restoreAllMocks();
  });

  it("ignores an earlier paragraph's top sliver and anchors the approaching paragraph in both panes", async () => {
    const { source, translation } = await openEditor(SOURCE_TEXT, TRANSLATION_TEXT);
    const sourceLayout = installLayout(source, [100, 10, 40, 10, 30, 10, 200], {
      clientHeight: 120,
    });
    const translationLayout = installLayout(translation, [60, 10, 25, 10, 40, 10, 180], {
      clientHeight: 120,
    });

    // Viewport top 55: T1 still shows a 5px sliver inside the 20px top strip, but
    // T2 (top 70, bottom 95) approaches the top edge and becomes the anchor.
    translation.scrollDOM.scrollTop = 55 + 16;
    fireEvent.scroll(translation.scrollDOM);
    expect(sourceLayout.scrollForParagraph(2)).toBe(126);
    expect(source.scrollDOM.scrollTop).toBe(126);

    // The mirrored source scroll is not echoed back to translation.
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(71);

    // Reverse: source viewport top 145 shows a 5px sliver of S2 while S3 (top 160)
    // approaches the top edge; translation must align to T3.
    source.scrollDOM.scrollTop = 145 + 16;
    fireEvent.scroll(source.scrollDOM);
    expect(translationLayout.scrollForParagraph(3)).toBe(121);
    expect(translation.scrollDOM.scrollTop).toBe(121);
  });

  it("keeps an exactly one-line paragraph anchored when its top sits at the viewport top", async () => {
    const { source, translation } = await openEditor(SOURCE_TEXT, TRANSLATION_TEXT);
    const sourceLayout = installLayout(source, [100, 10, 40, 10, 30, 10, 200], {
      clientHeight: 120,
    });
    installLayout(translation, [50, 10, 20, 10, 40, 10, 200], {
      clientHeight: 120,
      lineHeight: 20,
    });

    // T2 is exactly one line tall (20px) with its top at the viewport top 60; its
    // bottom sits exactly on the one-line anchor boundary, so it must stay anchored.
    translation.scrollDOM.scrollTop = 60 + 16;
    fireEvent.scroll(translation.scrollDOM);
    expect(sourceLayout.scrollForParagraph(2)).toBe(126);
    expect(source.scrollDOM.scrollTop).toBe(126);
  });

  it("clamps a missing approaching paragraph index to the follower's last paragraph", async () => {
    const { source, translation } = await openEditor(
      ["S1", "", "S2", "", "S3", "", "", "", ""].join("\n"),
      ["T1", "", "T2", "", "T3", "", "T4", "", "T5"].join("\n"),
    );
    const sourceLayout = installLayout(source, [20, 10, 20, 10, 20, 10, 200, 10, 10], {
      clientHeight: 80,
    });
    installLayout(translation, [20, 10, 30, 10, 30, 10, 30, 10, 100], {
      clientHeight: 80,
    });

    // Translation viewport top 135 shows a 5px sliver of T4 and anchors T5.
    translation.scrollDOM.scrollTop = 135 + 16;
    fireEvent.scroll(translation.scrollDOM);
    expect(sourceLayout.scrollForParagraph(3)).toBe(76);
    expect(source.scrollDOM.scrollTop).toBe(76);
  });

  it("clamps an approaching missing index to the follower's scroll limit", async () => {
    const { source, translation } = await openEditor(
      ["S1", "", "S2"].join("\n"),
      ["T1", "", "T2", "", "T3", "", "T4", "", "T5"].join("\n"),
    );
    const sourceLayout = installLayout(source, [20, 10, 20], {
      clientHeight: 60,
    });
    installLayout(translation, [20, 10, 30, 10, 30, 10, 30, 10, 100], {
      clientHeight: 80,
    });

    expect(sourceLayout.maxScroll).toBe(22);
    expect(sourceLayout.scrollForParagraph(2)).toBe(22);
    translation.scrollDOM.scrollTop = 135 + 16;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(22);
    expect(source.scrollDOM.scrollTop).toBe(sourceLayout.maxScroll);
  });

  it("leaves the other pane untouched for a blank-only viewport", async () => {
    const { source, translation } = await openEditor(
      ["S1", "", "S2", "", "S3"].join("\n"),
      ["T1", "", "", "", "", "T2"].join("\n"),
    );
    installLayout(source, [20, 10, 20, 10, 20], { clientHeight: 40 });
    installLayout(translation, [20, 10, 10, 10, 10, 20], { clientHeight: 40 });
    source.scrollDOM.scrollTop = 30;

    // Translation viewport [20, 60) shows only blank lines between T1 (ends 20)
    // and T2 (starts 60); with the offset the candidate T2 is not visible.
    translation.scrollDOM.scrollTop = 20 + 16;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(30);
  });

  it("leaves panes untouched for a document with no numbered paragraphs", async () => {
    const { source, translation } = await openEditor(["S1", "", "S2"].join("\n"), "\n \n\t");
    const sourceLayout = installLayout(source, [20, 10, 20], { clientHeight: 40 });
    installLayout(translation, [10, 10, 10], { clientHeight: 30 });
    source.scrollDOM.scrollTop = sourceLayout.scrollForParagraph(2);
    translation.scrollDOM.scrollTop = 12;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(sourceLayout.scrollForParagraph(2));
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(12);
  });

  it("keeps panes independent when sync scrolling is disabled", async () => {
    setScrollSync(false);
    const { source, translation } = await openEditor(SOURCE_TEXT, TRANSLATION_TEXT);
    installLayout(source, [100, 10, 40, 10, 30, 10, 200], { clientHeight: 120 });
    installLayout(translation, [60, 10, 25, 10, 40, 10, 180], { clientHeight: 120 });

    translation.scrollDOM.scrollTop = 71;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(0);

    source.scrollDOM.scrollTop = 161;
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(71);
  });
});
