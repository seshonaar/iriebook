import type { TFunction } from "i18next";
import type { OverlaySpan } from "../../bindings";

function category(span: OverlaySpan, t: TFunction): string {
  return span.category ? t(`translation.assessment.category.${span.category}`) : t("editor.overlay.unknown");
}

function severity(span: OverlaySpan, t: TFunction): string {
  return span.severity ? t(`translation.assessment.severity.${span.severity}`) : t("editor.overlay.unknown");
}

function applicability(span: OverlaySpan, t: TFunction): string {
  return span.applicability
    ? t(`translation.assessment.applicability.${span.applicability}`)
    : t("editor.overlay.unknown");
}

/** Compose the human sentence in the presentation layer from structured overlay facts. */
export function overlayLabel(span: OverlaySpan, t: TFunction): string {
  if (span.kind === "source_update") {
    return t("editor.overlay.sourceUpdate", {
      action: span.action ? t(`translation.sourceUpdate.action.${span.action}`) : t("editor.overlay.unknown"),
      targetState: span.target_state ? t(`translation.sourceUpdate.targetState.${span.target_state}`) : t("editor.overlay.unknown"),
    });
  }
  if (span.kind === "finding") {
    return t("editor.overlay.finding", {
      category: category(span, t),
      severity: severity(span, t),
      target: span.target || t("editor.overlay.unknown"),
      applicability: applicability(span, t),
    });
  }
  if (span.kind === "quote") {
    return t(`translation.structureValidation.kind.${span.target ?? "double_closing"}`);
  }
  return t("editor.overlay.terminology", {
    preferred: span.preferred || t("editor.overlay.unknown"),
    source: span.source_term || t("editor.overlay.unknown"),
  });
}

/** Widget title: composed label plus content, never a Rust-built connector. */
export function overlayTitle(span: OverlaySpan, t: TFunction): string {
  const parts = [overlayLabel(span, t)];
  if (span.detail) parts.push(span.detail);
  if (span.suggested_text) {
    parts.push(t("editor.overlay.suggestion", { suggestion: span.suggested_text }));
  }
  return parts.join(" — ");
}
