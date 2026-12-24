import { EditorView } from "@codemirror/view";
import { markdownParagraphCount, markdownParagraphLine } from "./markdownParagraphNumbers";

// Ignore sub-pixel overlaps at line boundaries when deciding visibility.
const VISIBILITY_EPSILON = 0.5;
// Let a paragraph become the anchor once it is within about one line of the top
// edge, instead of requiring its top edge to touch the viewport top exactly.
const TOP_ANCHOR_OFFSET_LINES = 1;

function paragraphBlock(view: EditorView, paragraph: number) {
  const lineNumber = markdownParagraphLine(view.state, paragraph);
  if (lineNumber === null) return null;
  return view.lineBlockAt(view.state.doc.line(lineNumber).from);
}

/** First numbered paragraph whose line block intersects the visible viewport. */
export function firstVisibleMarkdownParagraph(view: EditorView): number | null {
  const count = markdownParagraphCount(view.state);
  if (count === 0) return null;
  const scroller = view.scrollDOM;
  const viewportTop = scroller.scrollTop - view.documentPadding.top;
  const top = viewportTop + view.defaultLineHeight * TOP_ANCHOR_OFFSET_LINES;
  const bottom = viewportTop + scroller.clientHeight;
  let low = 1;
  let high = count;
  let first: number | null = null;
  while (low <= high) {
    const middle = (low + high) >> 1;
    const block = paragraphBlock(view, middle);
    if (!block) break;
    if (block.bottom >= top - VISIBILITY_EPSILON) {
      first = middle;
      high = middle - 1;
    } else {
      low = middle + 1;
    }
  }
  if (first === null) return null;
  const block = paragraphBlock(view, first);
  return block && block.top < bottom ? first : null;
}

/** Scroll a pane so the given paragraph starts at the top of its viewport. */
export function scrollMarkdownToParagraph(view: EditorView, paragraph: number): boolean {
  const count = markdownParagraphCount(view.state);
  if (count === 0 || !Number.isFinite(paragraph)) return false;
  const target = Math.min(count, Math.max(1, Math.trunc(paragraph)));
  const block = paragraphBlock(view, target);
  if (!block) return false;
  const scroller = view.scrollDOM;
  const maxTop = Math.max(0, scroller.scrollHeight - scroller.clientHeight);
  const desired = Math.min(maxTop, Math.max(0, block.top + view.documentPadding.top));
  if (Math.abs(scroller.scrollTop - desired) < VISIBILITY_EPSILON) return false;
  scroller.scrollTop = desired;
  return true;
}

/** Mirror the scrolled pane's first visible paragraph index onto the other pane. */
export function syncMarkdownScroll(
  scrolled: HTMLElement,
  other: HTMLElement,
  mirrored: WeakMap<HTMLElement, number>,
): boolean {
  const driver = EditorView.findFromDOM(scrolled);
  const follower = EditorView.findFromDOM(other);
  if (!driver || !follower) return false;
  const paragraph = firstVisibleMarkdownParagraph(driver);
  if (paragraph === null) return false;
  const changed = scrollMarkdownToParagraph(follower, paragraph);
  if (changed) mirrored.set(other, other.scrollTop);
  return changed;
}
