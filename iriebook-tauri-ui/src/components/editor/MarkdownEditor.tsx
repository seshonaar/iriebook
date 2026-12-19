import { useImperativeHandle, useLayoutEffect, useRef, type ReactNode, type Ref } from "react";
import { useTranslation } from "react-i18next";
import { Compartment, EditorState } from "@codemirror/state";
import { redo, undo } from "@codemirror/commands";
import { openSearchPanel } from "@codemirror/search";
import { EditorView, placeholder as markdownPlaceholder, type Command } from "@codemirror/view";
import { ChevronDown, ChevronLeft, ChevronRight, Redo2, Search, Undo2 } from "lucide-react";
import type { OverlaySpan } from "../../bindings";
import { cn } from "../../lib/utils";
import { Button } from "../ui/button";
import { createMarkdownState, markdownLock } from "./markdownState";
import { markdownParagraphNumbers } from "./markdownParagraphNumbers";
import { applyOverlays, markdownOverlays, overlaySpanAt } from "./markdownOverlays";
import { overlayLabel, overlayTitle } from "./overlayText";
import { clearMarkdownTarget, markdownTarget, navigateMarkdown, type MarkdownLineTarget, type MarkdownTarget } from "./markdownNavigation";

interface MarkdownEditorProps {
  /** Change ONLY when explicitly loading a different chapter/review revision.
   * Same-key acknowledgments never replace input, selection, or undo history. */
  documentKey: string;
  initialText: string;
  label: string;
  className?: string;
  readOnly?: boolean;
  paragraphNumbers?: boolean;
  placeholder?: string;
  onChange?: (text: string) => void;
  target?: MarkdownTarget | MarkdownLineTarget;
  /** A checked external edit (for example an applied finding) to load as one undoable
   * transaction. Same-key saves leave this undefined. */
  externalText?: string;
  /** Ranges and labels from the shared Rust overlay projection. Never recomputed here. */
  overlays?: OverlaySpan[];
  overlaySide?: "source" | "translation";
  activeOverlayId?: string;
  onOverlayActivate?: (span: OverlaySpan | null) => void;
  reviewToggle?: ReactNode;
  /** Incrementing value requests a collapsed caret: a review selection must not survive hiding. */
  clearSelectionAt?: number;
  /** Incrementing value scrolls the current selection back into view after a layout shift. */
  revealSelectionAt?: number;
  /** Incrementing value runs the editor's own undo command for an applied external edit. */
  undoRequestAt?: number;
  toolbarPreviewRef?: Ref<HTMLDivElement>;
  scrollContainerRef?: Ref<HTMLElement | null>;
}

/** Replaceable Markdown widget. Persistence and chapter workflows stay in Rust. */
export function MarkdownEditor({ documentKey, initialText, label, className, readOnly = false, paragraphNumbers = false, placeholder, onChange, target, externalText, overlays = [], overlaySide, activeOverlayId, onOverlayActivate, reviewToggle, clearSelectionAt = 0, revealSelectionAt = 0, undoRequestAt = 0, toolbarPreviewRef, scrollContainerRef }: MarkdownEditorProps) {
  const { t } = useTranslation();
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const lock = useRef(new Compartment());
  const attributes = useRef(new Compartment());
  const gutter = useRef(new Compartment());
  const phrases = useRef(new Compartment());
  const current = useRef({ initialText, label, readOnly, paragraphNumbers, placeholder, onChange, overlays, onOverlayActivate });
  const externalEdit = useRef(false);
  const appliedExternal = useRef<string | undefined>(externalText);

  useLayoutEffect(() => {
    current.current = { initialText, label, readOnly, paragraphNumbers, placeholder, onChange, overlays, onOverlayActivate };
  });

  useLayoutEffect(() => {
    const props = current.current;
    const editor = new EditorView({
      parent: host.current!,
      state: createMarkdownState(props.initialText, props.readOnly, [
        attributes.current.of(EditorView.contentAttributes.of({ "aria-label": props.label, "aria-readonly": String(props.readOnly), tabindex: "0" })),
        gutter.current.of(props.paragraphNumbers ? markdownParagraphNumbers : []),
        phrases.current.of([]),
        ...(props.placeholder ? [markdownPlaceholder(props.placeholder)] : []),
        markdownTarget,
        markdownOverlays,
        EditorView.updateListener.of(update => {
          if (update.docChanged && !externalEdit.current) current.current.onChange?.(update.state.sliceDoc());
        }),
        EditorView.theme({
          "&": { height: "100%", minHeight: "var(--markdown-editor-min-height, 16rem)", backgroundColor: "transparent" },
          ".cm-scroller": { overflow: "auto", fontFamily: "inherit" },
           ".cm-content": { padding: "1rem", whiteSpace: "pre-wrap", overflowWrap: "anywhere", fontSize: "var(--manuscript-font-size, inherit)" },
           ".cm-cursor": { borderLeft: "3px solid var(--foreground, currentColor)", marginLeft: "-1.5px" },
           "& .cm-selectionLayer .cm-selectionBackground": {
             backgroundColor: "color-mix(in srgb, var(--foreground) 16%, transparent)",
           },
           "&.cm-focused > .cm-scroller > .cm-layer.cm-selectionLayer .cm-selectionBackground": {
             backgroundColor: "color-mix(in srgb, var(--status-blue) 35%, transparent)",
           },
           "@media (prefers-reduced-motion: reduce)": {
             // CodeMirror restarts blinking by setting the animation name inline.
             ".cm-cursorLayer": { animationName: "none !important" },
           },
          "&.cm-focused": { outline: "2px solid currentColor", outlineOffset: "-2px" },
          ".cm-editor-target": { textDecoration: "underline", textDecorationStyle: "double", backgroundColor: "Highlight", color: "HighlightText" },
          ".cm-overlay": { cursor: "pointer", borderRadius: "2px" },
          ".cm-overlay:focus-visible": { outline: "2px solid currentColor", outlineOffset: "1px" },
          ".cm-overlay-terminology": { textDecorationLine: "underline", textDecorationStyle: "dotted", textUnderlineOffset: "0.2em" },
          ".cm-overlay-finding": { textDecorationLine: "underline", textDecorationStyle: "wavy", textDecorationColor: "var(--destructive, #b91c1c)" },
          ".cm-overlay-quote": { textDecorationLine: "underline", textDecorationStyle: "double", textDecorationColor: "var(--destructive, #b91c1c)" },
          ".cm-overlay-source_update": { textDecorationLine: "underline", textDecorationStyle: "dashed", textUnderlineOffset: "0.2em" },
        }),
      ], lock.current),
    });
    view.current = editor;
    return () => { view.current = null; editor.destroy(); };
  }, [documentKey]);

  useImperativeHandle<HTMLElement | null, HTMLElement | null>(
    scrollContainerRef, () => view.current?.scrollDOM ?? null, [documentKey],
  );

  useLayoutEffect(() => {
    view.current?.dispatch({ effects: [
      lock.current.reconfigure(markdownLock(readOnly)),
      attributes.current.reconfigure(EditorView.contentAttributes.of({ "aria-label": label, "aria-readonly": String(readOnly), tabindex: "0" })),
      gutter.current.reconfigure(paragraphNumbers ? markdownParagraphNumbers : []),
    ] });
  }, [label, readOnly, paragraphNumbers, documentKey]);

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

  const revealedAt = useRef(revealSelectionAt);
  useLayoutEffect(() => {
    if (revealSelectionAt === revealedAt.current) return;
    revealedAt.current = revealSelectionAt;
    requestAnimationFrame(() => {
      const editor = view.current;
      if (!editor) return;
      editor.dispatch({ effects: EditorView.scrollIntoView(editor.state.selection.main.head, { y: "center" }) });
    });
  }, [revealSelectionAt]);

  const clearedAt = useRef(clearSelectionAt);
  useLayoutEffect(() => {
    if (clearSelectionAt === clearedAt.current) return;
    clearedAt.current = clearSelectionAt;
    const editor = view.current;
    if (!editor) return;
    editor.dispatch({
      selection: { anchor: editor.state.selection.main.head },
      effects: clearMarkdownTarget.of(null),
    });
  }, [clearSelectionAt]);

  const undoneAt = useRef(undoRequestAt);
  useLayoutEffect(() => {
    if (undoRequestAt === 0 || undoRequestAt === undoneAt.current) return;
    undoneAt.current = undoRequestAt;
    const editor = view.current;
    if (!editor) return;
    editor.focus();
    undo(editor);
  }, [undoRequestAt]);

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

  const navigateOverlay = (span: OverlaySpan | undefined) => {
    if (!span || !view.current) return;
    navigateMarkdown(view.current, { from: span.start, to: span.end, label: overlayLabel(span, t) });
    onOverlayActivate?.(span);
  };
  const selectedOverlayId = overlays.some(span => span.id === activeOverlayId) ? activeOverlayId! : "";
  const selectedOverlay = overlays.find(span => span.id === selectedOverlayId);
  const issues = overlays.filter(span => span.kind === "finding" || span.kind === "quote");
  const issueIndex = issues.findIndex(span => span.id === activeOverlayId);
  const previousIssue = issues[issueIndex < 0 ? issues.length - 1 : issueIndex - 1];
  const nextIssue = issues[issueIndex + 1];

  return (
    <section className={cn("flex min-w-0 flex-col rounded border", className)} aria-label={label}
      onClick={activateOverlay} onKeyDown={activateOverlay}>
      <div className="flex shrink-0 flex-nowrap items-center gap-1 overflow-x-auto whitespace-nowrap border-b px-2 py-1"
        role="toolbar" aria-label={t("editor.tools")}>
        <Button type="button" variant="ghost" size="icon" className="h-7 w-7 shrink-0"
          aria-label={t("editor.undo")} title={t("editor.undo")} disabled={readOnly} onClick={() => run(undo)}>
          <Undo2 aria-hidden="true" />
        </Button>
        <Button type="button" variant="ghost" size="icon" className="h-7 w-7 shrink-0"
          aria-label={t("editor.redo")} title={t("editor.redo")} disabled={readOnly} onClick={() => run(redo)}>
          <Redo2 aria-hidden="true" />
        </Button>
        <Button type="button" variant="ghost" size="icon" className="h-7 w-7 shrink-0"
          aria-label={t("editor.search")} title={t("editor.search")} onClick={() => run(openSearchPanel)}>
          <Search aria-hidden="true" />
        </Button>
        {reviewToggle}
        {overlays.length > 0 && (
          // The native select is transparent on top: it keeps keyboard and driver behavior,
          // while ordinary text (not the platform's select text) draws the label and chevron.
          <div className="relative h-8 min-w-24 max-w-52 shrink-0 rounded-md focus-within:ring-1 focus-within:ring-ring">
            <span aria-hidden="true" className="pointer-events-none flex h-full items-center gap-1 rounded-md border border-input bg-background px-2 text-sm">
              <span className="truncate">{selectedOverlay ? overlayLabel(selectedOverlay, t) : t("editor.overlays")}</span>
              <ChevronDown className="ml-auto size-3.5 shrink-0 text-muted-foreground" />
            </span>
            <select className="absolute inset-0 h-full w-full cursor-pointer opacity-0"
              aria-label={t("editor.overlays")} data-testid={overlaySide ? `overlay-select-${overlaySide}` : "overlay-selector"}
              data-overlay-side={overlaySide} value={selectedOverlayId}
              onChange={event => {
                if (event.target.value) navigateOverlay(overlays.find(span => span.id === event.target.value));
                else onOverlayActivate?.(null);
              }}>
              <option value="">{t("editor.overlays")}</option>
              {overlays.map(span => <option key={span.id} value={span.id}>{overlayLabel(span, t)}</option>)}
            </select>
          </div>
        )}
        {issues.length > 0 && (
          <>
            <Button type="button" variant="ghost" size="icon" className="h-7 w-7 shrink-0"
              aria-label={t("editor.overlay.previousFinding")} title={t("editor.overlay.previousFinding")}
              disabled={!previousIssue} onClick={() => navigateOverlay(previousIssue)}>
              <ChevronLeft aria-hidden="true" />
            </Button>
            <Button type="button" variant="ghost" size="icon" className="h-7 w-7 shrink-0"
              aria-label={t("editor.overlay.nextFinding")} title={t("editor.overlay.nextFinding")}
              disabled={!nextIssue} onClick={() => navigateOverlay(nextIssue)}>
              <ChevronRight aria-hidden="true" />
            </Button>
          </>
        )}
      </div>
      {toolbarPreviewRef && <div className="shrink-0 empty:hidden" ref={toolbarPreviewRef} />}
      <div className="min-h-0 flex-1" ref={host} />
    </section>
  );
}
