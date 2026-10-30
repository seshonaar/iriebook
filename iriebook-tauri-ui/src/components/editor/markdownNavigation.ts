import { StateEffect, StateField } from "@codemirror/state";
import { Decoration, EditorView, type DecorationSet } from "@codemirror/view";

/** Widget offsets are UTF-16, not Rust byte offsets. Callers must convert against
 * the exact displayed snapshot before sending a target; this is not alignment. */
export interface MarkdownTarget {
  from: number;
  to: number;
  label: string;
}

const revealTarget = StateEffect.define<MarkdownTarget>();
export const markdownTarget = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value, transaction) {
    // A changed document invalidates snapshot-specific findings, not just offsets.
    if (transaction.docChanged) return Decoration.none;
    for (const effect of transaction.effects) {
      if (effect.is(revealTarget)) {
        const { from, to, label } = effect.value;
        return from === to ? Decoration.none : Decoration.set([
          Decoration.mark({ class: "cm-editor-target", attributes: { title: label } }).range(from, to),
        ]);
      }
    }
    return value;
  },
  provide: field => EditorView.decorations.from(field),
});

export function navigateMarkdown(view: EditorView, target: MarkdownTarget): boolean {
  const { from, to, label } = target;
  if (!Number.isInteger(from) || !Number.isInteger(to) || from < 0 || to < from || to > view.state.doc.length) return false;
  view.dispatch({
    selection: { anchor: from, head: to },
    effects: [revealTarget.of(target), EditorView.announce.of(label)],
    scrollIntoView: true,
  });
  view.focus();
  return true;
}
