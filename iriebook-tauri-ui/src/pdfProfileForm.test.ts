import { describe, expect, it } from "vitest";
import type { PdfProfileDocument } from "./bindings";
import {
  documentsEqual,
  joinLength,
  lengthInMillimetres,
  normalizeDocument,
  pageMillimetres,
  render,
  splitLength,
  withRender,
  withTitleLines,
} from "./pdfProfileForm";

function document(): PdfProfileDocument {
  return {
    id: "bookbite",
    label: "Bookbite",
    page: { width: "148mm", height: "210mm" },
    title_page: { bottom_lines: [{ text: "Editura Celestium" }] },
    render: { font_family: "Liberation Serif" },
    copyright: { type: "standard" },
    identifier_display: "biblioteca_nationala_romaniei",
    readonly: true,
  };
}

describe("pdfProfileForm", () => {
  it("splits and recomposes measurements", () => {
    expect(splitLength("2.2cm", "cm")).toEqual({ amount: "2.2", unit: "cm", valid: true });
    expect(splitLength("148 mm", "mm")).toEqual({ amount: "148", unit: "mm", valid: true });
    expect(splitLength("wide", "mm")).toEqual({ amount: "wide", unit: "mm", valid: false });
    expect(joinLength("12", "pt")).toBe("12pt");
    expect(joinLength("", "mm")).toBe("");
  });

  it("converts measurements to millimetres", () => {
    expect(lengthInMillimetres("148mm")).toBe(148);
    expect(lengthInMillimetres("2.2cm")).toBeCloseTo(22);
    expect(lengthInMillimetres("1in")).toBeCloseTo(25.4);
    expect(lengthInMillimetres("72pt")).toBeCloseTo(25.4);
    expect(lengthInMillimetres("")).toBeNull();
    expect(lengthInMillimetres("door")).toBeNull();
  });

  it("fills the optional document sections with defaults", () => {
    const normalized = normalizeDocument(document());

    expect(render(normalized).line_spacing).toBe(1.2);
    expect(render(normalized).inner_margin).toBe("2.2cm");
    expect(normalized.title_page?.bottom_lines).toHaveLength(1);
    expect(normalized.copyright).toEqual({ type: "standard" });
  });

  it("compares documents after normalisation", () => {
    const sparse = document();
    delete sparse.render;
    delete sparse.title_page;
    delete sparse.copyright;

    expect(documentsEqual(sparse, document())).toBe(false);
    expect(
      documentsEqual(sparse, { ...document(), title_page: { bottom_lines: [] } })
    ).toBe(true);
    expect(documentsEqual(null, null)).toBe(true);
    expect(documentsEqual(sparse, null)).toBe(false);
  });

  it("updates render, page and title lines without touching the rest", () => {
    const updated = withRender(document(), { font_size: "12pt" });
    expect(render(updated).font_size).toBe("12pt");
    expect(updated.page).toEqual({ width: "148mm", height: "210mm" });

    const lines = withTitleLines(updated, [
      { text: "Editura Celestium" },
      { text: "Oradea | 2026" },
    ]);
    expect(lines.title_page?.bottom_lines).toHaveLength(2);
    expect(lines.render).toBeDefined();
  });

  it("derives the preview ratio and falls back when unreadable", () => {
    expect(pageMillimetres(document())).toEqual({ width: 148, height: 210 });

    const broken = { ...document(), page: { width: "wide", height: "" } };
    expect(pageMillimetres(broken)).toEqual({ width: 148, height: 210 });
  });
});
