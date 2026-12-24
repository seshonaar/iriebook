import { StateField, type EditorState } from "@codemirror/state";
import { GutterMarker, gutter } from "@codemirror/view";

function indexParagraphs(state: EditorState) {
  const numbers: (number | null)[] = [];
  const lines = [0];
  let count = 0;
  let lineNumber = 0;
  for (const line of state.doc.iterLines()) {
    lineNumber++;
    if (line.trim()) {
      numbers.push(++count);
      lines.push(lineNumber);
    } else {
      numbers.push(null);
    }
  }
  return { numbers, lines, count };
}

const paragraphIndex = StateField.define({
  create: indexParagraphs,
  update: (index, transaction) => transaction.docChanged ? indexParagraphs(transaction.state) : index,
});

export function markdownParagraphCount(state: EditorState): number {
  return state.field(paragraphIndex, false)?.count ?? 0;
}

/** The 1-based document line of a numbered paragraph, or null when it does not exist. */
export function markdownParagraphLine(state: EditorState, paragraph: number): number | null {
  const index = state.field(paragraphIndex, false);
  if (!index || !Number.isInteger(paragraph) || paragraph < 1 || paragraph > index.count) return null;
  return index.lines[paragraph];
}

class ParagraphNumber extends GutterMarker {
  constructor(readonly number: number) {
    super();
  }

  eq(other: ParagraphNumber) {
    return this.number === other.number;
  }

  toDOM() {
    return document.createTextNode(String(this.number));
  }
}

export const markdownParagraphNumbers = [
  paragraphIndex,
  gutter({
    class: "cm-paragraphNumbers",
    lineMarker(view, line) {
      const index = view.state.doc.lineAt(line.from).number - 1;
      const number = view.state.field(paragraphIndex).numbers[index];
      return number == null ? null : new ParagraphNumber(number);
    },
    lineMarkerChange: update => update.docChanged,
    initialSpacer: view => new ParagraphNumber(view.state.field(paragraphIndex).count),
    updateSpacer: (_spacer, update) => new ParagraphNumber(update.state.field(paragraphIndex).count),
  }),
];
