//! Acceptance for gesture-owned bilingual scroll sync (production 395b680,
//! docs/translation-editor-workflow.md). Exercises the real EditionEditor,
//! CodeMirror views, DOM gestures/scroll events, and gesture settle timers
//! with pinned line/viewport geometry because JSDOM has no layout engine.

import { act, fireEvent, render, screen } from "@testing-library/react";
import { EditorView, type BlockInfo } from "@codemirror/view";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorWorkspace } from "../../bindings";
import { EditionEditor } from "./EditionEditor";
import { setScrollSync } from "./manuscriptPreferences";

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
  readonly paragraphCount: number;
  firstVisibleParagraph(): number | null;
}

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

async function openEditor() {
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
  render(<EditionEditor bookPath="/edition/manuscript.md" active />);
  const source = EditorView.findFromDOM(await screen.findByRole("textbox", { name: "editor.source" }))!;
  const translation = EditorView.findFromDOM(screen.getByRole("textbox", { name: "editor.translation" }))!;
  const sourceLayout = installLayout(source, [120, 10, 80, 10, 140], {
    clientHeight: 120,
    paddingTop: 20,
  });
  const translationLayout = installLayout(translation, [220, 10, 90, 10, 150], {
    clientHeight: 120,
    paddingTop: 20,
  });
  return { source, translation, sourceLayout, translationLayout };
}

describe("gesture-owned bilingual scroll sync acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setScrollSync(true);
  });
  afterEach(() => {
    vi.useRealTimers();
    setScrollSync(true);
  });

  it("keeps the wheel-gesturing pane driving when follower measurements shift in both directions", async () => {
    const { source, translation, sourceLayout, translationLayout } = await openEditor();

    // Translation owns the wheel gesture. It is partway through paragraph 2;
    // its mirror of source paragraph 2 lands source at source paragraph 2 top.
    fireEvent.wheel(translation.scrollDOM, { deltaY: 120 });
    translation.scrollDOM.scrollTop = 280;
    expect(translationLayout.firstVisibleParagraph()).toBe(2);
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(150);
    expect(sourceLayout.firstVisibleParagraph()).toBe(2);

    // A measurement-adjusted follower scroll (still paragraph 2, non-mirrored
    // offset) must be ignored rather than snapping translation back to 250.
    source.scrollDOM.scrollTop = 175;
    expect(sourceLayout.firstVisibleParagraph()).toBe(2);
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(280);
    expect(source.scrollDOM.scrollTop).toBe(175);

    // Next owner scroll advances translation to paragraph 3 and drives source
    // to paragraph 3's top.
    translation.scrollDOM.scrollTop = 365;
    expect(translationLayout.firstVisibleParagraph()).toBe(3);
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(240);
    expect(sourceLayout.firstVisibleParagraph()).toBe(3);

    // Reverse direction: source owns a wheel gesture and maps its paragraph 3
    // onto translation; a measured translation follower shift is ignored
    // instead of pulling source back to translation paragraph 3's top.
    fireEvent.wheel(source.scrollDOM, { deltaY: 120 });
    source.scrollDOM.scrollTop = 240;
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(350);
    expect(translationLayout.firstVisibleParagraph()).toBe(3);

    translation.scrollDOM.scrollTop = 365;
    expect(translationLayout.firstVisibleParagraph()).toBe(3);
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(240);
    expect(translation.scrollDOM.scrollTop).toBe(365);
  });

  it("renews wheel ownership on owner scrolls and releases it after idle for programmatic sync", async () => {
    const { source, translation, sourceLayout, translationLayout } = await openEditor();
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });

    fireEvent.wheel(translation.scrollDOM, { deltaY: 120 });
    translation.scrollDOM.scrollTop = 280;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(150);
    expect(sourceLayout.firstVisibleParagraph()).toBe(2);

    // At t=400ms the wheel idle window would expire 100ms later unless the
    // owner's own scroll event renews it.
    act(() => vi.advanceTimersByTime(400));
    translation.scrollDOM.scrollTop = 365;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(240);
    expect(sourceLayout.firstVisibleParagraph()).toBe(3);

    // At t=899ms (499ms after the renewed owner scroll) the gesture still owns
    // sync; a follower event that would map to paragraph 3 cannot move the driver.
    act(() => vi.advanceTimersByTime(499));
    translation.scrollDOM.scrollTop = 365;
    source.scrollDOM.scrollTop = 260;
    expect(sourceLayout.firstVisibleParagraph()).toBe(3);
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(365);
    expect(translationLayout.firstVisibleParagraph()).toBe(3);

    // One more millisecond closes the idle window. Programmatic/no-gesture sync
    // is active again: the shifted source scroll now drives translation to P3 top.
    act(() => vi.advanceTimersByTime(1));
    translation.scrollDOM.scrollTop = 365;
    source.scrollDOM.scrollTop = 260;
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(350);
    expect(translationLayout.firstVisibleParagraph()).toBe(3);
  });

  it("keeps pointer ownership until pointerup plus settle, then releases it", async () => {
    const { source, translation, sourceLayout, translationLayout } = await openEditor();
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });

    fireEvent.pointerDown(translation.scrollDOM);
    translation.scrollDOM.scrollTop = 280;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(150);
    expect(sourceLayout.firstVisibleParagraph()).toBe(2);

    // Pointer gesture stays owned well past the wheel idle window until up.
    act(() => vi.advanceTimersByTime(2000));
    translation.scrollDOM.scrollTop = 365;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(240);
    source.scrollDOM.scrollTop = 260;
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(365);
    expect(translationLayout.firstVisibleParagraph()).toBe(3);

    // Pointerup starts the 250ms settle window rather than clearing ownership immediately.
    act(() => {
      window.dispatchEvent(new Event("pointerup"));
    });
    act(() => vi.advanceTimersByTime(249));
    source.scrollDOM.scrollTop = 240;
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(365);
    expect(source.scrollDOM.scrollTop).toBe(240);

    act(() => vi.advanceTimersByTime(1));
    source.scrollDOM.scrollTop = 260;
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(350);
    expect(translationLayout.firstVisibleParagraph()).toBe(3);
  });

  it("claims ownership from keyboard and touch gestures and resets stale ownership when sync toggles", async () => {
    const { source, translation, sourceLayout, translationLayout } = await openEditor();
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });

    // Keyboard gesture on translation claims ownership for the 500ms idle window.
    fireEvent.keyDown(translation.scrollDOM, { key: "PageDown" });
    translation.scrollDOM.scrollTop = 280;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(150);
    source.scrollDOM.scrollTop = 175;
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(280);

    // Touch gesture on source claims ownership until touchend plus 250ms settle.
    act(() => vi.advanceTimersByTime(500));
    fireEvent.touchStart(source.scrollDOM);
    source.scrollDOM.scrollTop = 240;
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(350);
    translation.scrollDOM.scrollTop = 365;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(240);
    expect(translation.scrollDOM.scrollTop).toBe(365);
    expect(translationLayout.firstVisibleParagraph()).toBe(3);

    act(() => {
      window.dispatchEvent(new Event("touchend"));
    });
    act(() => vi.advanceTimersByTime(250));
    source.scrollDOM.scrollTop = 260;
    translation.scrollDOM.scrollTop = 365;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(240);
    expect(sourceLayout.firstVisibleParagraph()).toBe(3);

    // Toggling sync off and on clears any pending gesture owner/timer: a
    // translation scroll now drives source even though source owned the wheel.
    fireEvent.wheel(source.scrollDOM, { deltaY: 120 });
    source.scrollDOM.scrollTop = 240;
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(350);
    act(() => setScrollSync(false));
    act(() => setScrollSync(true));
    translation.scrollDOM.scrollTop = 280;
    source.scrollDOM.scrollTop = 240;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(150);
    expect(sourceLayout.firstVisibleParagraph()).toBe(2);
  });
});
