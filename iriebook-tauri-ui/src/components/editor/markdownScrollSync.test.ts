import { EditorState } from "@codemirror/state";
import { EditorView, type BlockInfo } from "@codemirror/view";
import { afterEach, describe, expect, it } from "vitest";
import { markdownParagraphNumbers } from "./markdownParagraphNumbers";
import {
  firstVisibleMarkdownParagraph,
  scrollMarkdownToParagraph,
  syncMarkdownScroll,
} from "./markdownScrollSync";

const views: EditorView[] = [];

afterEach(() => {
  for (const view of views.splice(0)) view.destroy();
});

interface Layout {
  heights: number[];
  scrollTop?: number;
  clientHeight?: number;
  paddingTop?: number;
  lineHeight?: number;
}

/** JSDOM has no layout engine, so pin explicit line geometry for these checks. */
function makeView(text: string, layout: Layout): EditorView {
  const parent = document.createElement("div");
  document.body.append(parent);
  const view = new EditorView({
    parent,
    state: EditorState.create({ doc: text, extensions: [markdownParagraphNumbers] }),
  });
  views.push(view);
  const doc = view.state.doc;
  const blocks = new Map<number, { from: number; to: number; top: number; bottom: number; height: number }>();
  let top = 0;
  for (let lineNumber = 1; lineNumber <= doc.lines; lineNumber++) {
    const line = doc.line(lineNumber);
    const height = layout.heights[lineNumber - 1] ?? (line.text.trim() ? 40 : 10);
    blocks.set(lineNumber, { from: line.from, to: line.to, top, bottom: top + height, height });
    top += height;
  }
  const padding = layout.paddingTop ?? 16;
  Object.defineProperty(view, "lineBlockAt", {
    configurable: true,
    value: (pos: number) => blocks.get(doc.lineAt(pos).number)! as unknown as BlockInfo,
  });
  Object.defineProperty(view, "documentPadding", {
    configurable: true,
    value: { top: padding, bottom: padding },
  });
  Object.defineProperty(view, "defaultLineHeight", {
    configurable: true,
    value: layout.lineHeight ?? 20,
  });
  Object.defineProperty(view.scrollDOM, "clientHeight", {
    configurable: true,
    value: layout.clientHeight ?? 100,
  });
  Object.defineProperty(view.scrollDOM, "scrollHeight", {
    configurable: true,
    value: top + padding * 2,
  });
  view.scrollDOM.scrollTop = layout.scrollTop ?? 0;
  return view;
}

describe("paragraph-aligned Markdown scroll sync", () => {
  it("finds the first numbered paragraph intersecting the visible viewport", () => {
    const view = makeView("P1\n\n \nP2\n\nP3", {
      heights: [50, 10, 10, 40, 10, 30],
      paddingTop: 16,
      clientHeight: 60,
    });

    view.scrollDOM.scrollTop = 0;
    expect(firstVisibleMarkdownParagraph(view)).toBe(1);

    // The viewport starts inside the blank lines between paragraph 1 and 2.
    view.scrollDOM.scrollTop = 70;
    expect(firstVisibleMarkdownParagraph(view)).toBe(2);

    // Paragraph 2 is visible at the top; paragraph 3 is below the viewport.
    view.scrollDOM.scrollTop = 90;
    expect(firstVisibleMarkdownParagraph(view)).toBe(2);

    view.scrollDOM.scrollTop = 145;
    expect(firstVisibleMarkdownParagraph(view)).toBe(3);

    // Only trailing blank space remains visible.
    view.scrollDOM.scrollTop = 175;
    expect(firstVisibleMarkdownParagraph(view)).toBeNull();
  });

  it("anchors a paragraph about one line below the top edge, ignoring an earlier paragraph's top sliver", () => {
    const view = makeView("P1\n\nP2", {
      heights: [100, 10, 40],
      paddingTop: 16,
      clientHeight: 100,
      lineHeight: 20,
    });
    // Viewport content top is 95: P1 still has a sliver visible, while P2 starts
    // 15px below the top edge (within one line).
    view.scrollDOM.scrollTop = 111;

    expect(firstVisibleMarkdownParagraph(view)).toBe(2);
  });

  it("keeps a one-line paragraph anchored when its top is exactly at the viewport top", () => {
    const view = makeView("P1\n\nP2\n\nP3", {
      heights: [50, 10, 20, 10, 50],
      paddingTop: 16,
      clientHeight: 80,
      lineHeight: 20,
    });
    // P2 sits at the top edge and is exactly one line tall.
    view.scrollDOM.scrollTop = 50 + 16;

    expect(firstVisibleMarkdownParagraph(view)).toBe(2);
  });

  it("returns no paragraph when the pane has no numbered paragraphs", () => {
    const view = makeView("\n \n\t", {
      heights: [10, 10, 10],
      paddingTop: 16,
      clientHeight: 100,
    });

    expect(firstVisibleMarkdownParagraph(view)).toBeNull();
  });

  it("scrolls a pane so a matching paragraph starts at the top of the viewport", () => {
    const view = makeView("S1\n\nS2\n\nS3", {
      heights: [60, 10, 120, 10, 40],
      paddingTop: 16,
      clientHeight: 100,
    });

    expect(scrollMarkdownToParagraph(view, 2)).toBe(true);
    expect(view.scrollDOM.scrollTop).toBe(86);
    expect(firstVisibleMarkdownParagraph(view)).toBe(2);
    expect(scrollMarkdownToParagraph(view, 2)).toBe(false);
  });

  it("clamps missing paragraph indexes to the available document and viewport", () => {
    const view = makeView("S1\n\nS2\n\nS3", {
      heights: [60, 10, 120, 10, 40],
      paddingTop: 16,
      clientHeight: 100,
    });

    expect(scrollMarkdownToParagraph(view, 99)).toBe(true);
    // Content height is 240 plus 16px padding top/bottom; max scroll is 172.
    expect(view.scrollDOM.scrollTop).toBe(172);
    expect(scrollMarkdownToParagraph(view, 0)).toBe(true);
    expect(view.scrollDOM.scrollTop).toBe(16);
  });

  it("returns false for panes without numbered paragraphs", () => {
    const view = makeView("\n \n", { heights: [10, 10], paddingTop: 16, clientHeight: 100 });
    view.scrollDOM.scrollTop = 5;

    expect(scrollMarkdownToParagraph(view, 1)).toBe(false);
    expect(view.scrollDOM.scrollTop).toBe(5);
  });

  it("aligns the other pane with the driver's first visible paragraph and records the mirrored scroll", () => {
    const source = makeView("S1\n\nS2\n\nS3", {
      heights: [60, 10, 120, 10, 40],
      paddingTop: 16,
      clientHeight: 100,
    });
    const translation = makeView("T1\n\nT2\n\nT3", {
      heights: [20, 10, 60, 10, 80],
      paddingTop: 16,
      clientHeight: 100,
      scrollTop: 40,
    });
    const mirrored = new WeakMap<HTMLElement, number>();

    expect(firstVisibleMarkdownParagraph(translation)).toBe(2);
    expect(syncMarkdownScroll(translation.scrollDOM, source.scrollDOM, mirrored)).toBe(true);
    expect(source.scrollDOM.scrollTop).toBe(86);
    expect(firstVisibleMarkdownParagraph(source)).toBe(2);
    expect(mirrored.get(source.scrollDOM)).toBe(86);

    source.scrollDOM.scrollTop = 120;
    expect(syncMarkdownScroll(source.scrollDOM, translation.scrollDOM, mirrored)).toBe(true);
    expect(translation.scrollDOM.scrollTop).toBe(46);
    expect(firstVisibleMarkdownParagraph(translation)).toBe(2);
    expect(mirrored.get(translation.scrollDOM)).toBe(46);
  });

  it("clamps a matching index that the other pane lacks to its last paragraph", () => {
    const source = makeView("S1\n\nS2", {
      heights: [20, 10, 20],
      paddingTop: 16,
      clientHeight: 30,
    });
    const translation = makeView("T1\n\nT2\n\nT3\n\nT4", {
      heights: [30, 10, 30, 10, 30, 10, 30],
      paddingTop: 16,
      clientHeight: 50,
    });
    translation.scrollDOM.scrollTop = 130;
    expect(firstVisibleMarkdownParagraph(translation)).toBe(4);

    const mirrored = new WeakMap<HTMLElement, number>();
    expect(syncMarkdownScroll(translation.scrollDOM, source.scrollDOM, mirrored)).toBe(true);
    expect(source.scrollDOM.scrollTop).toBe(46);
    expect(firstVisibleMarkdownParagraph(source)).toBe(2);
  });

  it("leaves the other pane alone when no numbered paragraph is visible in the driver", () => {
    const source = makeView("S1\n\nS2", { heights: [20, 10, 20], paddingTop: 16, clientHeight: 100 });
    source.scrollDOM.scrollTop = 40;
    const translation = makeView("T1\n\n\n\n", {
      heights: [20, 10, 10, 10],
      paddingTop: 16,
      clientHeight: 40,
      scrollTop: 52,
    });
    expect(firstVisibleMarkdownParagraph(translation)).toBeNull();
    const mirrored = new WeakMap<HTMLElement, number>();

    expect(syncMarkdownScroll(translation.scrollDOM, source.scrollDOM, mirrored)).toBe(false);
    expect(source.scrollDOM.scrollTop).toBe(40);
    expect(mirrored.get(source.scrollDOM)).toBeUndefined();
  });
});
