import { StateEffect, StateField } from "@codemirror/state";
import { Decoration, EditorView, type DecorationSet } from "@codemirror/view";
import type { OverlaySpan } from "../../bindings";

/** Overlay ranges are UTF-16 offsets produced by the shared Rust projection. The widget
 * does not search or re-resolve text; a changed document clears them until the next save
 * revision supplies fresh ranges. */
interface OverlayInput {
  spans: OverlaySpan[];
  labels: Record<string, string>;
  titles: Record<string, string>;
}

const setOverlaySpans = StateEffect.define<OverlayInput>();

export const markdownOverlays = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value, transaction) {
    if (transaction.docChanged) return Decoration.none;
    for (const effect of transaction.effects) {
      if (!effect.is(setOverlaySpans)) continue;
      const marks = effect.value.spans
        .filter(span => span.start >= 0 && span.end > span.start && span.end <= transaction.state.doc.length)
        // CodeMirror requires sorted decoration ranges. Priority was already resolved in Rust;
        // this sort is a widget requirement, not a second policy decision.
        .sort((left, right) => left.start - right.start || left.end - right.end || left.id.localeCompare(right.id))
        .map(span => Decoration.mark({
          class: `cm-overlay cm-overlay-${span.kind}`,
          attributes: {
            "data-overlay-id": span.id,
            "data-overlay-kind": span.kind,
            "data-overlay-side": span.side,
            "data-finding-id": span.finding_id ?? "",
            "data-knowledge-id": span.knowledge_id ?? "",
            "data-snapshot-id": span.snapshot_id,
            "data-overlay-start": String(span.start),
            "data-overlay-end": String(span.end),
            "data-overlay-offset-unit": "utf16",
            "data-testid": `overlay-${span.id}`,
            "aria-label": effect.value.labels[span.id] ?? span.kind,
            title: effect.value.titles[span.id] ?? effect.value.labels[span.id] ?? span.kind,
          },
        }).range(span.start, span.end));
      return Decoration.set(marks, true);
    }
    return value;
  },
  provide: field => EditorView.decorations.from(field),
});

export function applyOverlays(
  view: EditorView,
  spans: OverlaySpan[],
  labels: Record<string, string>,
  titles: Record<string, string>,
): void {
  view.dispatch({ effects: setOverlaySpans.of({ spans, labels, titles }) });
}

export function overlaySpanAt(target: EventTarget | null, spans: OverlaySpan[]): OverlaySpan | undefined {
  const element = target instanceof Element ? target.closest<HTMLElement>("[data-overlay-id]") : null;
  const id = element?.dataset.overlayId;
  return id ? spans.find(span => span.id === id) : undefined;
}
