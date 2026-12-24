import { fireEvent, render, screen } from "@testing-library/react";
import { EditorView, type BlockInfo } from "@codemirror/view";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorWorkspace } from "../../bindings";
import { EditionEditor } from "./EditionEditor";
import { setScrollSync } from "./manuscriptPreferences";
import { TranslationAppearanceSettings } from "./TranslationAppearanceSettings";

/**
 * Acceptance for paragraph-aligned bilingual scroll sync (production 855ac98,
 * docs/translation-editor-workflow.md 5c17830). Exercises the real EditionEditor,
 * CodeMirror views + scroll events, and the appearance switch with pinned line
 * geometry because JSDOM has no layout engine.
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
  readonly paddingTop: number;
  readonly clientHeight: number;
  readonly maxScroll: number;
  readonly paragraphCount: number;
  firstVisibleParagraph(): number | null;
}

/** Pin line heights and viewport geometry for an EditorView. */
function installLayout(
  view: EditorView,
  heights: number[],
  options: { clientHeight: number; paddingTop: number },
): PinnedLayout {
  const doc = view.state.doc;
  const blocks = new Map<number, { from: number; to: number; top: number; bottom: number; height: number }>();
  const paragraphLines: number[] = [];
  let bottom = 0;
  for (let lineNumber = 1; lineNumber <= doc.lines; lineNumber++) {
    const line = doc.line(lineNumber);
    const height = heights[lineNumber - 1] ?? (line.text.trim() ? 40 : 10);
    blocks.set(lineNumber, { from: line.from, to: line.to, top: bottom, bottom: bottom + height, height });
    if (line.text.trim()) paragraphLines.push(lineNumber);
    bottom += height;
  }
  const { paddingTop, clientHeight } = options;
  Object.defineProperty(view, "lineBlockAt", {
    configurable: true,
    value: (pos: number) => blocks.get(doc.lineAt(pos).number)! as unknown as BlockInfo,
  });
  Object.defineProperty(view, "documentPadding", {
    configurable: true,
    value: { top: paddingTop, bottom: paddingTop },
  });
  Object.defineProperty(view.scrollDOM, "clientHeight", { configurable: true, value: clientHeight });
  Object.defineProperty(view.scrollDOM, "scrollHeight", {
    configurable: true,
    value: bottom + paddingTop * 2,
  });
  view.scrollDOM.scrollTop = 0;
  const maxScroll = Math.max(0, bottom + paddingTop * 2 - clientHeight);
  const paragraphBlock = (paragraph: number) => blocks.get(paragraphLines[paragraph - 1])!;
  return {
    paddingTop,
    clientHeight,
    maxScroll,
    paragraphCount: paragraphLines.length,
    firstVisibleParagraph() {
      const viewportTop = view.scrollDOM.scrollTop - paddingTop;
      const viewportBottom = viewportTop + clientHeight;
      for (let paragraph = 1; paragraph <= paragraphLines.length; paragraph++) {
        const block = paragraphBlock(paragraph);
        if (block.bottom > viewportTop + 0.5) {
          return block.top < viewportBottom ? paragraph : null;
        }
      }
      return null;
    },
  };
}

function paragraphScrollTop(layout: PinnedLayout, view: EditorView, paragraph: number) {
  const doc = view.state.doc;
  let top = 0;
  let seen = 0;
  for (let lineNumber = 1; lineNumber <= doc.lines; lineNumber++) {
    const line = doc.line(lineNumber);
    if (line.text.trim()) {
      seen++;
      if (seen === paragraph) return Math.max(0, top + layout.paddingTop);
    }
    top += (view.lineBlockAt(line.from) as unknown as { height: number }).height;
  }
  throw new Error(`paragraph ${paragraph} not found`);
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

describe("paragraph-aligned bilingual scroll sync acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setScrollSync(true);
  });
  afterEach(() => {
    setScrollSync(true);
  });

  it("aligns both directions by paragraph index despite differing paragraph heights, not by proportional offset", async () => {
    const sourceText = ["S1", "", "S2", "", "S3", "", "S4", "", "S5"].join("\n");
    const translationText = ["T1", "", "T2", "", "T3", "", "T4", "", "T5"].join("\n");
    const { source, translation } = await openEditor(sourceText, translationText);
    const sourceLayout = installLayout(source, [300, 10, 40, 10, 40, 10, 40, 10, 200], {
      clientHeight: 120,
      paddingTop: 18,
    });
    const translationLayout = installLayout(
      translation,
      [20, 10, 150, 10, 30, 10, 30, 10, 200],
      { clientHeight: 120, paddingTop: 18 },
    );

    // Translation viewport starts in the blank gap after paragraph 1 and shows
    // paragraph 2 at its top. Proportional mapping would stay inside source P1.
    translation.scrollDOM.scrollTop = 42;
    expect(translationLayout.firstVisibleParagraph()).toBe(2);
    const proportional = Math.round(
      (translation.scrollDOM.scrollTop / translationLayout.maxScroll) * sourceLayout.maxScroll,
    );
    expect(proportional).toBeLessThan(100);

    fireEvent.scroll(translation.scrollDOM);

    const expectedSource = paragraphScrollTop(sourceLayout, source, 2);
    expect(expectedSource).toBe(328);
    expect(source.scrollDOM.scrollTop).toBe(expectedSource);
    expect(source.scrollDOM.scrollTop).not.toBe(proportional);
    expect(sourceLayout.firstVisibleParagraph()).toBe(2);
    expect(translationLayout.firstVisibleParagraph()).toBe(2);

    // Reverse direction: source shows paragraph 4 first; translation must jump to
    // paragraph 4 at the top of its own shorter paragraph layout.
    source.scrollDOM.scrollTop = 433;
    expect(sourceLayout.firstVisibleParagraph()).toBe(4);
    fireEvent.scroll(source.scrollDOM);

    const expectedTranslation = paragraphScrollTop(translationLayout, translation, 4);
    expect(expectedTranslation).toBe(248);
    expect(translation.scrollDOM.scrollTop).toBe(expectedTranslation);
    expect(translationLayout.firstVisibleParagraph()).toBe(4);
    expect(sourceLayout.firstVisibleParagraph()).toBe(4);
  });

  it("does not echo a programmatic mirror back to the driving pane in either direction", async () => {
    const sourceText = ["S1", "", "S2", "", "S3", "", "S4", "", "S5"].join("\n");
    const translationText = ["T1", "", "T2", "", "T3", "", "T4", "", "T5"].join("\n");
    const { source, translation } = await openEditor(sourceText, translationText);
    const sourceLayout = installLayout(source, [300, 10, 40, 10, 40, 10, 40, 10, 200], {
      clientHeight: 120,
      paddingTop: 18,
    });
    const translationLayout = installLayout(
      translation,
      [20, 10, 150, 10, 30, 10, 30, 10, 200],
      { clientHeight: 120, paddingTop: 18 },
    );

    translation.scrollDOM.scrollTop = 42;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(328);

    // The browser emits a scroll event after the mirrored source moves. Without the
    // echo guard, source P2 would pull translation to P2's top (48), not leave 42.
    fireEvent.scroll(source.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(328);
    expect(translation.scrollDOM.scrollTop).toBe(42);
    expect(sourceLayout.firstVisibleParagraph()).toBe(2);
    expect(translationLayout.firstVisibleParagraph()).toBe(2);

    source.scrollDOM.scrollTop = 433;
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(248);

    // Without the reverse guard, translation P4 would pull source to 428 (P4 top).
    fireEvent.scroll(translation.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(248);
    expect(source.scrollDOM.scrollTop).toBe(433);
    expect(sourceLayout.firstVisibleParagraph()).toBe(4);
    expect(translationLayout.firstVisibleParagraph()).toBe(4);
  });

  it("clamps a missing paragraph index to the follower's last available paragraph", async () => {
    const { source, translation } = await openEditor(
      ["S1", "", "S2", "", "", "", ""].join("\n"),
      ["T1", "", "T2", "", "T3", "", "T4", "", "T5"].join("\n"),
    );
    const sourceLayout = installLayout(source, [20, 10, 30, 10, 200, 10, 10], {
      clientHeight: 80,
      paddingTop: 16,
    });
    installLayout(translation, [20, 10, 30, 10, 30, 10, 30, 10, 100], {
      clientHeight: 80,
      paddingTop: 16,
    });

    translation.scrollDOM.scrollTop = 136;
    expect(sourceLayout.paragraphCount).toBe(2);
    fireEvent.scroll(translation.scrollDOM);

    // Translation is on paragraph 4; source has only 2, so it lands on paragraph 2.
    expect(source.scrollDOM.scrollTop).toBe(paragraphScrollTop(sourceLayout, source, 2));
    expect(source.scrollDOM.scrollTop).toBe(46);
    expect(sourceLayout.firstVisibleParagraph()).toBe(2);
  });

  it("clamps to the follower's scroll limit when the last paragraph cannot reach the top", async () => {
    const { source, translation } = await openEditor(
      ["S1", "", "S2"].join("\n"),
      ["T1", "", "T2", "", "T3", "", "T4", "", "T5"].join("\n"),
    );
    const sourceLayout = installLayout(source, [20, 10, 20], {
      clientHeight: 60,
      paddingTop: 16,
    });
    installLayout(translation, [20, 10, 30, 10, 30, 10, 30, 10, 100], {
      clientHeight: 80,
      paddingTop: 16,
    });

    translation.scrollDOM.scrollTop = 136;
    fireEvent.scroll(translation.scrollDOM);

    expect(sourceLayout.maxScroll).toBe(22);
    expect(paragraphScrollTop(sourceLayout, source, 2)).toBe(46);
    expect(source.scrollDOM.scrollTop).toBe(22);
    expect(source.scrollDOM.scrollTop).toBe(sourceLayout.maxScroll);
  });

  it("leaves the other pane untouched when the visible viewport shows only blank lines", async () => {
    const { source, translation } = await openEditor(
      ["S1", "", "S2", "", "S3"].join("\n"),
      ["T1", "", "", "", "", "T2"].join("\n"),
    );
    installLayout(source, [20, 10, 20, 10, 20], { clientHeight: 40, paddingTop: 16 });
    const translationLayout = installLayout(translation, [20, 10, 10, 10, 10, 20], {
      clientHeight: 40,
      paddingTop: 16,
    });
    source.scrollDOM.scrollTop = 30;

    // Viewport sits entirely inside the four blank lines between T1 and T2.
    translation.scrollDOM.scrollTop = 36;
    expect(translationLayout.firstVisibleParagraph()).toBeNull();
    fireEvent.scroll(translation.scrollDOM);

    expect(source.scrollDOM.scrollTop).toBe(30);
  });

  it("leaves panes untouched when the scrolled document or follower has no numbered paragraphs", async () => {
    const { source, translation } = await openEditor(
      ["S1", "", "S2"].join("\n"),
      "\n \n\t",
    );
    const sourceLayout = installLayout(source, [20, 10, 20], {
      clientHeight: 40,
      paddingTop: 16,
    });
    installLayout(translation, [10, 10, 10], { clientHeight: 30, paddingTop: 16 });
    source.scrollDOM.scrollTop = 36;
    translation.scrollDOM.scrollTop = 12;
    expect(sourceLayout.firstVisibleParagraph()).toBe(2);

    // Driver has no numbered paragraphs.
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(36);
    expect(translation.scrollDOM.scrollTop).toBe(12);

    // Follower has no numbered paragraphs.
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(12);
    expect(source.scrollDOM.scrollTop).toBe(36);
  });

  it("keeps panes independent when the appearance switch disables sync and resumes when re-enabled", async () => {
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok",
      data: {
        type: "opened",
        workspace: workspace(
          ["S1", "", "S2", "", "S3"].join("\n"),
          ["T1", "", "T2", "", "T3"].join("\n"),
        ),
      },
    });
    render(
      <>
        <EditionEditor bookPath="/edition/manuscript.md" active />
        <TranslationAppearanceSettings />
      </>,
    );
    const source = EditorView.findFromDOM(
      await screen.findByRole("textbox", { name: "editor.source" }),
    )!;
    const translation = EditorView.findFromDOM(
      screen.getByRole("textbox", { name: "editor.translation" }),
    )!;
    const sourceLayout = installLayout(source, [40, 10, 60, 10, 40], {
      clientHeight: 60,
      paddingTop: 16,
    });
    const translationLayout = installLayout(translation, [20, 10, 30, 10, 20], {
      clientHeight: 60,
      paddingTop: 16,
    });
    const syncSwitch = screen.getByRole("switch", { name: "editor.syncScroll" });
    expect(syncSwitch).toBeChecked();

    translation.scrollDOM.scrollTop = 42;
    expect(translationLayout.firstVisibleParagraph()).toBe(2);
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(paragraphScrollTop(sourceLayout, source, 2));
    expect(source.scrollDOM.scrollTop).toBe(66);
    expect(sourceLayout.firstVisibleParagraph()).toBe(2);

    fireEvent.click(syncSwitch);
    expect(syncSwitch).not.toBeChecked();

    // Disabled: translation movement does not touch source.
    translation.scrollDOM.scrollTop = 5;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(66);

    // Disabled: source movement does not touch translation.
    source.scrollDOM.scrollTop = 100;
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(5);

    // Re-enabled: the next source scroll mirrors paragraph 2 onto translation.
    fireEvent.click(syncSwitch);
    expect(syncSwitch).toBeChecked();
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(paragraphScrollTop(translationLayout, translation, 2));
    expect(translation.scrollDOM.scrollTop).toBe(46);
    expect(translationLayout.firstVisibleParagraph()).toBe(2);
  });
});
