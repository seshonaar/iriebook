import { Compartment, EditorState, type Extension } from "@codemirror/state";
import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { markdown } from "@codemirror/lang-markdown";
import { defaultHighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { search, searchKeymap } from "@codemirror/search";
import { drawSelection, EditorView, keymap } from "@codemirror/view";
import { styleTags, tags } from "@lezer/highlight";

/** Widget configuration only. No canonical state, persistence, or chapter policy. */
export function markdownLock(readOnly: boolean): Extension {
  return [
    EditorState.readOnly.of(readOnly),
    EditorView.editable.of(!readOnly),
    // Drawing the caret lets the editor set its width independently of the webview.
    ...(readOnly ? [] : [drawSelection()]),
  ];
}

export function createMarkdownState(text: string, readOnly: boolean, extensions: Extension = [], lock = new Compartment()) {
  return EditorState.create({
    doc: text,
    extensions: [
      // Default CodeMirror parsing normalizes CRLF. Splitting ONLY on LF keeps
      // existing CR bytes, mixed endings, trailing spaces, and blank lines intact.
      // Newly typed line breaks use LF; existing breaks are never rewritten.
      EditorState.lineSeparator.of("\n"),
      lock.of(markdownLock(readOnly)),
      // The facet alone doesn't block every dispatched command/transaction.
      EditorState.changeFilter.of(transaction => !transaction.startState.readOnly),
      EditorView.lineWrapping,
      history(),
      markdown({ extensions: [{ props: [
        styleTags({ "EmphasisMark ListMark": tags.punctuation }),
      ] }] }),
      syntaxHighlighting(defaultHighlightStyle),
      search(),
      keymap.of([...defaultKeymap, ...historyKeymap, ...searchKeymap]),
      extensions,
    ],
  });
}
