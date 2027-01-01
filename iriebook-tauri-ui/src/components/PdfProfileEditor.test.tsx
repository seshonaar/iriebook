import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { PdfProfileDocument } from "../bindings";
import { PdfProfileEditor } from "./PdfProfileEditor";
import { chooseOption } from "../test/select";

function document(): PdfProfileDocument {
  return {
    id: "bookbite",
    label: "Bookbite",
    page: { width: "148mm", height: "210mm" },
    title_page: {
      bottom_lines: [{ text: "Editura Celestium" }, { text: "Oradea | 2026" }],
    },
    render: {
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
    },
    copyright: { type: "standard" },
    identifier_display: "biblioteca_nationala_romaniei",
    readonly: true,
  };
}

function Harness({
  onChange,
  bookAuthor,
  bookTitle,
}: {
  onChange?: (document: PdfProfileDocument) => void;
  bookAuthor?: string;
  bookTitle?: string;
}) {
  const [draft, setDraft] = useState(document);
  return (
    <>
      <PdfProfileEditor
        document={draft}
        onChange={(next) => {
          setDraft(next);
          onChange?.(next);
        }}
        bookAuthor={bookAuthor}
        bookTitle={bookTitle}
      />
      <pre data-testid="draft">{JSON.stringify(draft)}</pre>
    </>
  );
}

function draft(): PdfProfileDocument {
  return JSON.parse(screen.getByTestId("draft").textContent ?? "{}");
}

describe("PdfProfileEditor", () => {
  afterEach(cleanup);

  it("groups the profile into friendly cards with a live preview", () => {
    render(<Harness />);

    expect(screen.getByTestId("pdf-profile-page-section")).toBeInTheDocument();
    expect(screen.getByTestId("pdf-profile-margins-section")).toBeInTheDocument();
    expect(screen.getByTestId("pdf-profile-title-page-section")).toBeInTheDocument();
    expect(screen.getByTestId("pdf-profile-copyright-section")).toBeInTheDocument();
    expect(screen.getByTestId("pdf-profile-advanced-section")).toBeInTheDocument();
    expect(screen.getByTestId("pdf-profile-preview")).toBeInTheDocument();
    expect(screen.getByTestId("pdf-profile-preview-title-lines")).toHaveTextContent(
      "Editura Celestium"
    );
  });

  it("edits measurements through number and unit controls", async () => {
    const user = userEvent.setup();
    render(<Harness />);

    const width = screen.getByTestId("pdf-profile-page-width");
    await user.clear(width);
    await user.type(width, "152");

    expect(draft().page.width).toBe("152mm");
  });

  it("adds, reorders and removes title page lines", async () => {
    const user = userEvent.setup();
    render(<Harness />);

    await user.click(screen.getByTestId("pdf-profile-title-line-add"));
    await user.type(screen.getByTestId("pdf-profile-title-line-2"), "A treia");

    expect(draft().title_page?.bottom_lines?.map((line) => line.text)).toEqual([
      "Editura Celestium",
      "Oradea | 2026",
      "A treia",
    ]);

    await user.click(screen.getByLabelText("pdfProfile.editor.titlePage.moveUp 3"));
    expect(draft().title_page?.bottom_lines?.[1].text).toBe("A treia");

    await user.click(screen.getByLabelText("pdfProfile.editor.titlePage.remove 3"));
    expect(draft().title_page?.bottom_lines?.map((line) => line.text)).toEqual([
      "Editura Celestium",
      "A treia",
    ]);
  });

  it("seeds the bibliographic record from the book metadata", async () => {
    const user = userEvent.setup();
    render(<Harness bookAuthor="Jane Doe" bookTitle="Example Book" />);

    await user.click(screen.getByTestId("pdf-profile-copyright-bibliographic"));

    const record = draft().copyright;
    expect(record).toMatchObject({
      type: "biblioteca_nationala_romaniei",
      author_heading: "JANE DOE",
      title: "Example Book",
    });
    expect(screen.getByLabelText("pdfProfile.editor.copyright.authorHeading")).toHaveValue(
      "JANE DOE"
    );

    await user.click(screen.getByTestId("pdf-profile-copyright-standard"));
    expect(draft().copyright).toEqual({ type: "standard" });
  });

  it("toggles justification and switches fonts", async () => {
    const user = userEvent.setup();
    render(<Harness />);

    await user.click(screen.getByLabelText("pdfProfile.editor.page.justified"));
    expect(draft().render?.justified).toBe(false);

    await chooseOption(screen.getByTestId("pdf-profile-font-family"), "EB Garamond", user);
    expect(draft().render?.font_family).toBe("EB Garamond");
  });

  it("reveals the advanced rendering switches on demand", async () => {
    const user = userEvent.setup();
    render(<Harness />);

    expect(screen.queryByTestId("pdf-profile-engine")).not.toBeInTheDocument();

    await user.click(screen.getByTestId("pdf-profile-advanced-toggle"));

    expect(screen.getByTestId("pdf-profile-engine")).toHaveTextContent("xelatex");
    await user.click(screen.getByTestId("pdf-profile-enabled"));
    expect(draft().render?.enabled).toBe(false);
  });

  it("mirrors invalid measurements in the preview and the field", async () => {
    const user = userEvent.setup();
    render(<Harness />);

    const height = screen.getByTestId("pdf-profile-page-height");
    await user.clear(height);

    expect(draft().page.height).toBe("");
    expect(screen.getByText("pdfProfile.editor.lengthError")).toBeInTheDocument();
    expect(screen.getByTestId("pdf-profile-preview-page")).toBeInTheDocument();
  });
});
