import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { commands, type PdfProfileDocument, type PdfProfileState } from "../bindings";
import { PdfProfileEditorDialog } from "./PdfProfileEditorDialog";

const mocked = vi.mocked(commands);

const profile: PdfProfileState = {
  active_profile: "bookbite",
  active_label: "Bookbite",
  width: "148mm",
  height: "210mm",
  identifier_display: "biblioteca_nationala_romaniei",
  profile_path: "/library/book/profiles/pdf/bookbite/profile.json",
};

function document(): PdfProfileDocument {
  return {
    id: "bookbite",
    label: "Bookbite",
    page: { width: "148mm", height: "210mm" },
    title_page: { bottom_lines: [{ text: "Editura Celestium" }] },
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

function renderDialog(overrides: { onOpenChange?: (open: boolean) => void; onSaved?: () => void } = {}) {
  return render(
    <PdfProfileEditorDialog
      open
      onOpenChange={overrides.onOpenChange ?? vi.fn()}
      bookPath="/library/book/book.md"
      profile={profile}
      bookTitle="Example Book"
      bookAuthor="Jane Doe"
      onSaved={overrides.onSaved}
    />
  );
}

describe("PdfProfileEditorDialog", () => {
  beforeEach(() => {
    mocked.getBookPdfProfileDocument.mockResolvedValue({ status: "ok", data: document() });
    mocked.getBookPdfProfileDefaults.mockResolvedValue(document());
    mocked.saveBookPdfProfileDocument.mockResolvedValue({ status: "ok", data: null });
  });

  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it("loads the book's document into the friendly form", async () => {
    renderDialog();

    expect(await screen.findByTestId("pdf-profile-editor")).toBeInTheDocument();
    expect(mocked.getBookPdfProfileDocument).toHaveBeenCalledWith("/library/book/book.md");
    expect(screen.getByTestId("pdf-profile-page-width")).toHaveValue("148");
    expect(screen.getByTestId("pdf-profile-save")).toBeDisabled();
  });

  it("keeps the header and the action bar outside the scrolling body", async () => {
    renderDialog();

    const body = await screen.findByTestId("pdf-profile-editor-body");
    expect(body.className).toContain("overflow-y-auto");
    expect(body).toContainElement(screen.getByTestId("pdf-profile-editor"));
    expect(body).not.toContainElement(screen.getByTestId("pdf-profile-save"));
    expect(body).not.toContainElement(screen.getByTestId("pdf-profile-reset"));
    expect(body).not.toContainElement(screen.getByText("pdfProfile.editor.title"));
  });

  it("marks the draft dirty and saves through the backend on confirm", async () => {
    const user = userEvent.setup();
    const onOpenChange = vi.fn();
    const onSaved = vi.fn();
    renderDialog({ onOpenChange, onSaved });

    const width = await screen.findByTestId("pdf-profile-page-width");
    await user.clear(width);
    await user.type(width, "152");

    expect(screen.getByTestId("pdf-profile-unsaved")).toBeInTheDocument();
    expect(screen.getByTestId("pdf-profile-save")).toBeEnabled();

    await user.click(screen.getByTestId("pdf-profile-save"));

    await waitFor(() =>
      expect(mocked.saveBookPdfProfileDocument).toHaveBeenCalledWith(
        "/library/book/book.md",
        expect.objectContaining({
          page: { width: "152mm", height: "210mm" },
        })
      )
    );
    expect(onSaved).toHaveBeenCalled();
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("keeps the draft open and lists backend problems when a save is refused", async () => {
    const user = userEvent.setup();
    const onOpenChange = vi.fn();
    mocked.saveBookPdfProfileDocument.mockResolvedValueOnce({
      status: "error",
      error: "Line spacing must be between 0.5 and 3.",
    });
    renderDialog({ onOpenChange });

    await user.click(await screen.findByTestId("pdf-profile-title-line-add"));

    await user.click(screen.getByTestId("pdf-profile-save"));

    const problems = await screen.findByTestId("pdf-profile-problems");
    expect(problems).toHaveTextContent("Line spacing must be between 0.5 and 3.");
    expect(onOpenChange).not.toHaveBeenCalledWith(false);
  });

  it("resets the draft to the profile defaults without saving", async () => {
    const user = userEvent.setup();
    const defaults = { ...document(), page: { width: "5.5in", height: "8.5in" } };
    mocked.getBookPdfProfileDefaults.mockResolvedValueOnce(defaults);
    renderDialog();

    const width = await screen.findByTestId("pdf-profile-page-width");
    await user.clear(width);
    await user.type(width, "152");

    await user.click(screen.getByTestId("pdf-profile-reset"));

    await waitFor(() => expect(screen.getByTestId("pdf-profile-page-width")).toHaveValue("5.5"));
    expect(screen.getByTestId("pdf-profile-page-width")).toHaveValue("5.5");
    expect(mocked.saveBookPdfProfileDocument).not.toHaveBeenCalled();
  });

  it("discards edits back to the loaded document", async () => {
    const user = userEvent.setup();
    renderDialog();

    const width = await screen.findByTestId("pdf-profile-page-width");
    await user.clear(width);
    await user.type(width, "152");
    expect(screen.getByTestId("pdf-profile-unsaved")).toBeInTheDocument();

    await user.click(screen.getByTestId("pdf-profile-discard"));

    expect(screen.getByTestId("pdf-profile-page-width")).toHaveValue("148");
    expect(screen.queryByTestId("pdf-profile-unsaved")).not.toBeInTheDocument();
  });

  it("cancels without writing", async () => {
    const user = userEvent.setup();
    const onOpenChange = vi.fn();
    renderDialog({ onOpenChange });

    await user.click(await screen.findByTestId("pdf-profile-cancel"));

    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(mocked.saveBookPdfProfileDocument).not.toHaveBeenCalled();
  });

  it("reports a load failure instead of showing an empty form", async () => {
    mocked.getBookPdfProfileDocument.mockResolvedValueOnce({
      status: "error",
      error: "Failed to parse PDF profile JSON",
    });
    renderDialog();

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "pdfProfile.editor.loadFailed"
    );
    expect(screen.queryByTestId("pdf-profile-editor")).not.toBeInTheDocument();
  });
});
