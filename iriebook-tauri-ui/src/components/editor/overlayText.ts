import type { TFunction } from "i18next";
import type { OverlaySpan } from "../../bindings";

/** Compose the human sentence in the presentation layer from structured overlay facts. */
export function overlayLabel(span: OverlaySpan, t: TFunction): string {
  if (span.kind === "finding") {
    return t("editor.overlay.finding", {
      category: t(`translation.assessment.category.${span.category ?? "phrasing"}`),
      severity: t(`translation.assessment.severity.${span.severity ?? "minor"}`),
      target: span.target ?? "",
      applicability: t(`translation.assessment.applicability.${span.applicability ?? "absent"}`),
    });
  }
  return t("editor.overlay.terminology", {
    preferred: span.preferred ?? "",
    source: span.source_term ?? "",
  });
}
