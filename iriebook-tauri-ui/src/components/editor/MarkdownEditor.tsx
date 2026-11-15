import { useLayoutEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { Compartment, EditorState } from "@codemirror/state";
import { redo, undo } from "@codemirror/commands";
import { openSearchPanel } from "@codemirror/search";
import { EditorView, placeholder as markdownPlaceholder, type Command } from "@codemirror/view";
import type { OverlaySpan } from "../../bindings";
import { createMarkdownState, markdownLock } from "./markdownState";
import { applyOverlays, markdownOverlays, overlaySpanAt } from "./markdownOverlays";
import { overlayLabel, overlayTitle } from "./overlayText";
import { markdownTarget, navigateMarkdown, type MarkdownTarget } from "./markdownNavigation";

interface MarkdownEditorProps {
  /** Change ONLY when explicitly loading a different chapter/review revision.
   * Same-key acknowledgments never replace input, selection, or undo history. */
  documentKey: string;
  initialText: string;
  label: string;
  readOnly?: boolean;
  placeholder?: string;
  onChange?: (text: string) => void;
  target?: MarkdownTarget;
  /** A checked external edit (for example an applied finding) to load as one undoable
   * transaction. Same-key saves leave this undefined. */
  externalText?: string;
  /** Ranges and labels from the shared Rust overlay projection. Never recomputed here. */
  overlays?: OverlaySpan[];
  overlaySide?: "source" | "translation";
  onOverlayActivate?: (span: OverlaySpan) => void;
}

/** Replaceable Markdown widget. Persistence and chapter workflows stay in Rust. */
export function MarkdownEditor({ documentKey, initialText, label, readOnly = false, placeholder, onChange, target, externalText, overlays = [], overlaySide, onOverlayActivate }: MarkdownEditorProps) {
  const { t } = useTranslation();
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const lock = useRef(new Compartment());
  const attributes = useRef(new Compartment());
  const phrases = useRef(new Compartment());
  const current = useRef({ initialText, label, readOnly, placeholder, onChange, overlays, onOverlayActivate });
  const externalEdit = useRef(false);
  const appliedExternal = useRef<string | undefined>(externalText);

  useLayoutEffect(() => {
    current.current = { initialText, label, readOnly, placeholder, onChange, overlays, onOverlayActivate };
  });

  useLayoutEffect(() => {
    const props = current.current;
    const editor = new EditorView({
      parent: host.current!,
      state: createMarkdownState(props.initialText, props.readOnly, [
        attributes.current.of(EditorView.contentAttributes.of({ "aria-label": props.label, "aria-readonly": String(props.readOnly), tabindex: "0" })),
        phrases.current.of([]),
        ...(props.placeholder ? [markdownPlaceholder(props.placeholder)] : []),
        markdownTarget,
        markdownOverlays,
        EditorView.updateListener.of(update => {
          if (update.docChanged && !externalEdit.current) current.current.onChange?.(update.state.sliceDoc());
        }),
        EditorView.theme({
          "&": { height: "100%", minHeight: "16rem", backgroundColor: "transparent" },
          ".cm-scroller": { overflow: "auto", fontFamily: "inherit" },
          ".cm-content": { padding: "1rem", whiteSpace: "pre-wrap", overflowWrap: "anywhere" },
          "&.cm-focused": { outline: "2px solid currentColor", outlineOffset: "-2px" },
          ".cm-editor-target": { textDecoration: "underline", textDecorationStyle: "double", backgroundColor: "Highlight", color: "HighlightText" },
          ".cm-overlay": { cursor: "pointer", borderRadius: "2px" },
          ".cm-overlay:focus-visible": { outline: "2px solid currentColor", outlineOffset: "1px" },
          ".cm-overlay-terminology": { textDecorationLine: "underline", textDecorationStyle: "dotted", textUnderlineOffset: "0.2em" },
          ".cm-overlay-finding": { textDecorationLine: "underline", textDecorationStyle: "wavy", textDecorationColor: "var(--destructive, #b91c1c)" },
          ".cm-overlay-source_update": { textDecorationLine: "underline", textDecorationStyle: "dashed", textUnderlineOffset: "0.2em" },
        }),
      ], lock.current),
    });
    view.current = editor;
    return () => { view.current = null; editor.destroy(); };
  }, [documentKey]);

  useLayoutEffect(() => {
    view.current?.dispatch({ effects: [
      lock.current.reconfigure(markdownLock(readOnly)),
      attributes.current.reconfigure(EditorView.contentAttributes.of({ "aria-label": label, "aria-readonly": String(readOnly), tabindex: "0" })),
    ] });
  }, [label, readOnly, documentKey]);

  useLayoutEffect(() => {
    view.current?.dispatch({ effects: phrases.current.reconfigure(EditorState.phrases.of({
      "Find": t("editor.find"), "Replace": t("editor.replaceLabel"),
      "next": t("editor.next"), "previous": t("editor.previous"), "all": t("editor.all"),
      "match case": t("editor.matchCase"), "regexp": t("editor.regexp"), "by word": t("editor.byWord"),
      "replace": t("editor.replace"), "replace all": t("editor.replaceAll"), "close": t("editor.close"),
      "current match": t("editor.currentMatch"), "on line": t("editor.onLine"),
      "replaced match on line $": t("editor.replacedMatch"), "replaced $ matches": t("editor.replacedMatches"),
      "Go to line": t("editor.goToLine"), "go": t("editor.go"),
    })) });
  }, [t, documentKey]);

  useLayoutEffect(() => {
    if (view.current && target) navigateMarkdown(view.current, target);
  }, [target, documentKey]);

  useLayoutEffect(() => {
    if (!view.current) return;
    const labels = Object.fromEntries(overlays.map(span => [span.id, overlayLabel(span, t)]));
    const titles = Object.fromEntries(overlays.map(span => [span.id, overlayTitle(span, t)]));
    applyOverlays(view.current, overlays, labels, titles);
  }, [overlays, documentKey, t]);

  useLayoutEffect(() => {
    const editor = view.current;
    if (!editor || externalText === undefined || externalText === appliedExternal.current) return;
    appliedExternal.current = externalText;
    if (editor.state.sliceDoc() === externalText) return;
    // One transaction, so the user can undo the applied finding with the editor's own history.
    // The service already saved this text; do not queue a second save for the same change.
    externalEdit.current = true;
    editor.dispatch({
      changes: { from: 0, to: editor.state.doc.length, insert: externalText },
    });
    externalEdit.current = false;
  }, [externalText]);

  const run = (command: Command) => {
    if (view.current) { view.current.focus(); command(view.current); }
  };

  const activateOverlay = (event: React.MouseEvent | React.KeyboardEvent) => {
    const span = overlaySpanAt(event.target, current.current.overlays);
    if (!span) return;
    if ("key" in event) {
      if (event.key !== "Enter" && event.key !== " ") return;
      event.preventDefault();
    }
    current.current.onOverlayActivate?.(span);
  };

  return (
    <section className="flex min-w-0 flex-col rounded border" aria-label={label}
      onClick={activateOverlay} onKeyDown={activateOverlay}>
      <div className="flex gap-2 border-b p-2" role="toolbar" aria-label={t("editor.tools")}>
        <button type="button" disabled={readOnly} onClick={() => run(undo)}>{t("editor.undo")}</button>
        <button type="button" disabled={readOnly} onClick={() => run(redo)}>{t("editor.redo")}</button>
        <button type="button" onClick={() => run(openSearchPanel)}>{t("editor.search")}</button>
        {overlays.length > 0 && (
          <select aria-label={t("editor.overlays")} data-testid={overlaySide ? `overlay-select-${overlaySide}` : "overlay-selector"}
            data-overlay-side={overlaySide} defaultValue=""
            onChange={event => {
              const span = overlays.find(candidate => candidate.id === event.target.value);
              if (!span || !view.current) return;
              navigateMarkdown(view.current, { from: span.start, to: span.end, label: overlayLabel(span, t) });
              current.current.onOverlayActivate?.(span);
            }}>
            <option value="">{t("editor.overlays")}</option>
            {overlays.map(span => <option key={span.id} value={span.id}>{overlayLabel(span, t)}</option>)}
          </select>
        )}
      </div>
      <div className="min-h-0 flex-1" ref={host} />
    </section>
  );
}
