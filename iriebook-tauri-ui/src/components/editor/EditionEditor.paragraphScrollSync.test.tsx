import { act, fireEvent, render, screen } from "@testing-library/react";
import { EditorView, type BlockInfo } from "@codemirror/view";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorWorkspace } from "../../bindings";
import { setScrollSync } from "./manuscriptPreferences";
import { EditionEditor } from "./EditionEditor";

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

function installLayout(view: EditorView, heights: number[], clientHeight: number, paddingTop = 16) {
  const doc = view.state.doc;
  const blocks = new Map<number, { from: number; to: number; top: number; bottom: number; height: number }>();
  let top = 0;
  for (let lineNumber = 1; lineNumber <= doc.lines; lineNumber++) {
    const line = doc.line(lineNumber);
    const height = heights[lineNumber - 1] ?? (line.text.trim() ? 40 : 10);
    blocks.set(lineNumber, { from: line.from, to: line.to, top, bottom: top + height, height });
    top += height;
  }
  Object.defineProperty(view, "lineBlockAt", {
    configurable: true,
    value: (pos: number) => blocks.get(doc.lineAt(pos).number)! as unknown as BlockInfo,
  });
  Object.defineProperty(view, "documentPadding", {
    configurable: true,
    value: { top: paddingTop, bottom: paddingTop },
  });
  Object.defineProperty(view.scrollDOM, "clientHeight", { configurable: true, value: clientHeight });
  Object.defineProperty(view.scrollDOM, "scrollHeight", { configurable: true, value: top + paddingTop * 2 });
  view.scrollDOM.scrollTop = 0;
}

describe("bilingual editor paragraph scroll sync", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok",
      data: {
        type: "opened",
        workspace: workspace(
          "First source paragraph.\n\nSecond source paragraph.\n\nThird source paragraph.",
          "First translation paragraph.\n\nSecond translation paragraph.\n\nThird translation paragraph.",
        ),
      },
    });
  });
  afterEach(() => { act(() => setScrollSync(true)); });

  it("aligns panes by the first visible paragraph index in both directions only when enabled", async () => {
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    const source = EditorView.findFromDOM(await screen.findByRole("textbox", { name: "editor.source" }))!;
    const translation = EditorView.findFromDOM(screen.getByRole("textbox", { name: "editor.translation" }))!;
    installLayout(source, [60, 10, 120, 10, 40], 120);
    installLayout(translation, [20, 10, 60, 10, 80], 120);

    act(() => setScrollSync(false));
    translation.scrollDOM.scrollTop = 40;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(0);

    act(() => setScrollSync(true));
    translation.scrollDOM.scrollTop = 40;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(86);

    // The scroll emitted by the mirrored pane must not echo back to the driver.
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(40);

    source.scrollDOM.scrollTop = 120;
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(46);

    act(() => setScrollSync(false));
    translation.scrollDOM.scrollTop = 80;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(120);
  });

  it("keeps the gesturing pane driving when a measured follower offset shifts", async () => {
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    const source = EditorView.findFromDOM(await screen.findByRole("textbox", { name: "editor.source" }))!;
    const translation = EditorView.findFromDOM(screen.getByRole("textbox", { name: "editor.translation" }))!;
    installLayout(source, [100, 10, 100, 10, 100], 120);
    installLayout(translation, [250, 10, 100, 10, 250], 120);

    fireEvent.wheel(translation.scrollDOM, { deltaY: 120 });
    translation.scrollDOM.scrollTop = 300;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(126);

    // CodeMirror may adjust the mirrored offset while measuring wrapped lines.
    // That follower scroll event must not flip scroll ownership back to the source.
    source.scrollDOM.scrollTop = 142;
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(300);
    expect(source.scrollDOM.scrollTop).toBe(142);

    // The next user gesture on the translation still drives the source.
    translation.scrollDOM.scrollTop = 320;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(126);
    expect(translation.scrollDOM.scrollTop).toBe(320);

    // The same ownership holds in the reverse direction.
    fireEvent.wheel(source.scrollDOM, { deltaY: 120 });
    source.scrollDOM.scrollTop = 300;
    fireEvent.scroll(source.scrollDOM);
    expect(translation.scrollDOM.scrollTop).toBe(386);

    translation.scrollDOM.scrollTop = 402;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(300);
    expect(translation.scrollDOM.scrollTop).toBe(402);
  });

  it("leaves the other pane alone when the scrolled viewport shows no numbered paragraph", async () => {
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok",
      data: {
        type: "opened",
        workspace: workspace("First source paragraph.\n\nSecond source paragraph.", "Only translation.\n\n\n\n"),
      },
    });
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    const source = EditorView.findFromDOM(await screen.findByRole("textbox", { name: "editor.source" }))!;
    const translation = EditorView.findFromDOM(screen.getByRole("textbox", { name: "editor.translation" }))!;
    installLayout(source, [20, 10, 20], 120);
    installLayout(translation, [20, 10, 10, 10], 40);
    source.scrollDOM.scrollTop = 40;

    translation.scrollDOM.scrollTop = 52;
    fireEvent.scroll(translation.scrollDOM);
    expect(source.scrollDOM.scrollTop).toBe(40);
  });
});
