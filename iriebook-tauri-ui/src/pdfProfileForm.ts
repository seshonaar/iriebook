import type {
  CopyrightRenderingConfig,
  PdfProfileDocument,
  PdfProfileRenderDocument,
  PdfProfileTitlePageDocument,
} from "./bindings";

/**
 * Friendly form helpers for the per-book PDF profile editor. They keep the
 * document the source of truth and only translate between its measurement
 * strings and the number + unit controls.
 */

export const LENGTH_UNITS = ["mm", "cm", "in", "pt"] as const;
export type LengthUnit = (typeof LENGTH_UNITS)[number];

export type ResolvedRenderSettings = Omit<
  Required<PdfProfileRenderDocument>,
  "line_spacing"
> & { line_spacing: number };

export const DEFAULT_RENDER: ResolvedRenderSettings = {
  enabled: true,
  font_family: "Liberation Serif",
  font_size: "11pt",
  line_spacing: 1.2,
  inner_margin: "2.2cm",
  outer_margin: "1.8cm",
  top_margin: "1.8cm",
  bottom_margin: "1.8cm",
  justified: true,
  pdf_engine: "xelatex",
};

export const FONT_CHOICES = [
  "Liberation Serif",
  "Liberation Sans",
  "DejaVu Serif",
  "DejaVu Sans",
  "EB Garamond",
  "Noto Serif",
  "TeX Gyre Pagella",
];

export const ENGINE_CHOICES = ["xelatex", "lualatex", "pdflatex", "tectonic"];

export const MIN_LINE_SPACING = 0.5;
export const MAX_LINE_SPACING = 3;

export type SplitLength = { amount: string; unit: string; valid: boolean };

const LENGTH_PATTERN = /^(-?\d+(?:\.\d+)?)\s*([a-z]+)?$/i;

/** Split `2.2cm` into an amount and a unit without rejecting odd input. */
export function splitLength(value: string | undefined, fallbackUnit: string): SplitLength {
  const trimmed = (value ?? "").trim();
  const match = LENGTH_PATTERN.exec(trimmed);
  if (!match) {
    return { amount: trimmed, unit: fallbackUnit, valid: false };
  }
  return { amount: match[1], unit: match[2] ?? fallbackUnit, valid: true };
}

/** Recompose a measurement control pair into the document's string form. */
export function joinLength(amount: string, unit: string): string {
  const trimmed = amount.trim();
  return trimmed === "" ? "" : `${trimmed}${unit}`;
}

/** Millimetres for a measurement string; `null` when it cannot be read. */
export function lengthInMillimetres(value: string | undefined): number | null {
  const { amount, unit, valid } = splitLength(value, "mm");
  if (!valid) {
    return null;
  }
  const number = Number(amount);
  if (!Number.isFinite(number)) {
    return null;
  }
  switch (unit.toLowerCase()) {
    case "mm":
      return number;
    case "cm":
      return number * 10;
    case "in":
      return number * 25.4;
    case "pt":
      return number * 25.4 / 72;
    default:
      return null;
  }
}

export function render(document: PdfProfileDocument): ResolvedRenderSettings {
  const settings = document.render ?? {};
  return {
    ...DEFAULT_RENDER,
    ...settings,
    line_spacing: settings.line_spacing ?? DEFAULT_RENDER.line_spacing,
  };
}

export function titlePage(document: PdfProfileDocument): PdfProfileTitlePageDocument {
  return document.title_page ?? { bottom_lines: [] };
}

export function copyright(document: PdfProfileDocument): CopyrightRenderingConfig {
  return document.copyright ?? { type: "standard" };
}

/**
 * Fill the optional sections serde leaves out when a hand-edited file omits
 * them, so the form and its dirty check always compare complete documents.
 */
export function normalizeDocument(document: PdfProfileDocument): PdfProfileDocument {
  return {
    id: document.id,
    label: document.label,
    page: { width: document.page.width, height: document.page.height },
    title_page: { bottom_lines: titlePage(document).bottom_lines ?? [] },
    render: render(document),
    copyright: copyright(document),
    identifier_display: document.identifier_display,
    readonly: document.readonly,
  };
}

export function documentsEqual(
  left: PdfProfileDocument | null,
  right: PdfProfileDocument | null
): boolean {
  if (left === null || right === null) {
    return left === right;
  }
  return JSON.stringify(normalizeDocument(left)) === JSON.stringify(normalizeDocument(right));
}

export function withRender(
  document: PdfProfileDocument,
  change: Partial<PdfProfileRenderDocument>
): PdfProfileDocument {
  return { ...document, render: { ...render(document), ...change } };
}

export function withPage(
  document: PdfProfileDocument,
  change: Partial<{ width: string; height: string }>
): PdfProfileDocument {
  return { ...document, page: { ...document.page, ...change } };
}

export function withTitleLines(
  document: PdfProfileDocument,
  bottomLines: NonNullable<PdfProfileTitlePageDocument["bottom_lines"]>
): PdfProfileDocument {
  return { ...document, title_page: { bottom_lines: bottomLines } };
}

export function withCopyright(
  document: PdfProfileDocument,
  next: CopyrightRenderingConfig
): PdfProfileDocument {
  return { ...document, copyright: next };
}

/** The trim ratio used by the preview; falls back to A5 when unreadable. */
export function pageMillimetres(document: PdfProfileDocument): { width: number; height: number } {
  return {
    width: lengthInMillimetres(document.page.width) ?? 148,
    height: lengthInMillimetres(document.page.height) ?? 210,
  };
}

export function describeMillimetres(value: number): string {
  return Number.isInteger(value) ? `${value}` : value.toFixed(1);
}
