import { StateField, type EditorState } from "@codemirror/state";
import { GutterMarker, gutter } from "@codemirror/view";

function indexParagraphs(state: EditorState) {
  const numbers: (number | null)[] = [];
  let count = 0;
  for (const line of state.doc.iterLines()) {
    numbers.push(line.trim() ? ++count : null);
  }
  return { numbers, count };
}

const paragraphIndex = StateField.define({
  create: indexParagraphs,
  update: (index, transaction) => transaction.docChanged ? indexParagraphs(transaction.state) : index,
});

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
