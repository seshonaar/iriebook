import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CoverPanel } from "./CoverPanel";
import { commands, type CoverPanelState } from "../bindings";

const mockedCommands = vi.mocked(commands);

const panelState: CoverPanelState = {
  template: {
    path: ".iriebook/covers/template.designcraft",
    editable_path: "/tmp/book/.iriebook/covers/template.designcraft",
    sha256: "a".repeat(64),
    present: true,
    problem: null,
  },
  can_create_starter: false,
  setup: {
    binding: "perfect_bound",
    printer: "Synthetic Printer",
    interior_paper: "Cream 80gsm",
    cover_stock: "Matte 300gsm",
    cover_finish: "Matte",
    trim_width_mm: 152.4,
    trim_height_mm: 228.6,
    bleed_mm: 3.175,
    bleed_uniform: true,
    fold_safety_mm: 5,
    minimum_spine_lettering_mm: 6.35,
    spine_mode: "given",
    spine_width_mm: 19.05,
    thickness_per_page_mm: null,
    leaf_caliper_mm: null,
    allowance_mm: null,
    page_count: 320,
  },
  export_state: "never_exported",
  last_export: null,
  effective_cover: "book_root",
  legacy_profile_artwork: "absent",
  effective_cover_path: "/tmp/book/cover.jpg",
  preview_path: null,
  preview_revision: null,
};

describe("CoverPanel", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mockedCommands.coverPanelState.mockResolvedValue({
      status: "ok",
      data: panelState,
    });
    mockedCommands.getPdfPageProfiles.mockResolvedValue({
      status: "ok",
      data: [
        { profile: "draft_2_digital", label: "Draft2Digital", width: "5.5in", height: "8.5in", identifier_display: "simple" },
        { profile: "bookbite", label: "Bookbite", width: "148mm", height: "210mm", identifier_display: "biblioteca_nationala_romaniei" },
      ],
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("creates a starter only for a book without a template and opens the saved copy", async () => {
    const user = userEvent.setup();
    mockedCommands.coverPanelState.mockResolvedValueOnce({
      status: "ok",
      data: { ...panelState, template: null, setup: null, can_create_starter: true },
    });
    mockedCommands.coverCreateTemplate.mockResolvedValue({ status: "ok", data: panelState });
    mockedCommands.openFile.mockResolvedValue({ status: "ok", data: null });
    mockedCommands.coverRefreshTemplate.mockResolvedValue({ status: "ok", data: panelState });
    render(<CoverPanel bookPath="/tmp/book.md" />);

    await user.click(await screen.findByRole("button", { name: "cover.template.create" }));
    expect(mockedCommands.coverCreateTemplate).toHaveBeenCalledWith("/tmp/book.md");
    expect(screen.queryByRole("button", { name: "cover.template.create" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "cover.template.open" }));
    expect(mockedCommands.openFile).toHaveBeenCalledWith(panelState.template?.editable_path);
    await user.click(screen.getByRole("button", { name: "cover.template.refresh" }));
    expect(mockedCommands.coverRefreshTemplate).toHaveBeenCalledWith("/tmp/book.md", null);
  });

  it("defaults to EPUB and shows printer controls only for a PDF profile", async () => {
    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();
    expect(await screen.findByTestId("cover-ebook-preview")).toBeInTheDocument();
    expect(screen.queryByTestId("cover-print-setup")).not.toBeInTheDocument();
    expect(screen.getByTestId("cover-use-as-ebook")).toHaveAccessibleName("Use as ebook cover");
    expect(screen.getByTestId("cover-effective-cover")).toHaveAttribute("data-state", "book_root");
    expect(screen.getByTestId("cover-legacy-profile-artwork")).toHaveAttribute("data-state", "absent");
    expect(screen.getByTestId("cover-adoption-state")).toHaveAttribute("data-state", "preview");
    await screen.findByRole("option", { name: /Draft2Digital/ });
    await user.selectOptions(screen.getByRole("combobox", { name: "cover.output.label" }), "draft_2_digital");
    expect(await screen.findByTestId("cover-print-setup")).toBeInTheDocument();
    for (const testId of [
      "cover-template-picker",
      "cover-printer",
      "cover-binding",
      "cover-interior-paper",
      "cover-cover-stock",
      "cover-cover-finish",
      "cover-bleed",
      "cover-fold-safety",
      "cover-min-spine-lettering",
      "cover-spine-mode",
      "cover-spine-width",
      "cover-thickness-per-page",
      "cover-leaf-caliper",
      "cover-spine-allowance",
      "cover-page-count",
      "cover-wrap-preview",
      "cover-wrap-export",
      "cover-export-facts",
      "cover-export-state",
    ]) {
      expect(screen.getByTestId(testId)).toBeInTheDocument();
    }

    expect(screen.getByTestId("cover-export-state")).toHaveAttribute(
      "data-state",
      "never_exported"
    );
  });

  it("shows an error-only panel instead of default setup fields for an invalid config", async () => {
    mockedCommands.coverPanelState.mockResolvedValueOnce({
      status: "error",
      error: { code: "invalid_config", message: "config.json is not a valid cover config" },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);

    const error = await screen.findByTestId("cover-error");
    expect(error).toHaveAttribute("data-error-code", "invalid_config");
    expect(screen.queryByTestId("cover-print-setup")).not.toBeInTheDocument();
    expect(screen.getByTestId("cover-retry")).toBeInTheDocument();
  });

  it("previews, adopts, and reports the adopted state", async () => {
    const onAdopted = vi.fn();
    mockedCommands.coverPreviewFront.mockResolvedValue({
      status: "ok",
      data: {
        path: "/tmp/book/.iriebook/covers/previews/front.png",
        width_px: 864,
        height_px: 1296,
        template_sha256: "a".repeat(64),
        content_sha256: "b".repeat(64),
        revision: "42",
      },
    });
    mockedCommands.coverAdoptFront.mockResolvedValue({
      status: "ok",
      data: { ...panelState, effective_cover_path: "/tmp/book/cover.jpg" },
    });

    render(<CoverPanel bookPath="/tmp/book.md" onAdopted={onAdopted} />);
    const user = userEvent.setup();

    await user.click(await screen.findByTestId("cover-ebook-preview"));
    await waitFor(() =>
      expect(mockedCommands.coverPreviewFront).toHaveBeenCalledWith("/tmp/book.md")
    );
    expect(screen.getByTestId("cover-ebook-preview-image")).toBeInTheDocument();

    await user.click(screen.getByTestId("cover-use-as-ebook"));
    await waitFor(() =>
      expect(mockedCommands.coverAdoptFront).toHaveBeenCalledWith(
        "/tmp/book.md",
        "b".repeat(64)
      )
    );
    expect(screen.getByTestId("cover-adoption-state")).toHaveAttribute(
      "data-state",
      "adopted"
    );
    expect(onAdopted).toHaveBeenCalledWith("/tmp/book/cover.jpg");
  });

  it("renders a wrap preview without opening an external viewer", async () => {
    mockedCommands.coverPreviewWrap.mockResolvedValue({
      status: "ok",
      data: {
        path: "/tmp/book/.iriebook/covers/previews/wrap-preview.pdf",
        revision: "7",
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();
    await screen.findByRole("option", { name: /Draft2Digital/ });
    await user.selectOptions(screen.getByRole("combobox", { name: "cover.output.label" }), "draft_2_digital");
    await waitFor(() => expect(screen.getByTestId("cover-wrap-preview")).toBeEnabled());
    await user.click(await screen.findByTestId("cover-wrap-preview"));

    await waitFor(() =>
      expect(mockedCommands.coverPreviewWrap).toHaveBeenCalledWith("/tmp/book.md", 320, "draft_2_digital")
    );
    expect(await screen.findByTestId("cover-wrap-preview-result")).toHaveAttribute(
      "data-path",
      "/tmp/book/.iriebook/covers/previews/wrap-preview.pdf"
    );
    expect(mockedCommands.openFile).not.toHaveBeenCalled();
    await user.selectOptions(screen.getByRole("combobox", { name: "cover.output.label" }), "bookbite");
    expect(screen.queryByTestId("cover-wrap-preview-result")).not.toBeInTheDocument();
    expect(mockedCommands.coverPanelState).toHaveBeenLastCalledWith("/tmp/book.md", "bookbite");
  });

  it("surfaces typed error codes from the workflow", async () => {
    mockedCommands.coverPreviewFront.mockResolvedValue({
      status: "error",
      error: { code: "overset", message: "spine author does not fit" },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();
    await user.click(await screen.findByTestId("cover-ebook-preview"));

    const error = await screen.findByTestId("cover-error");
    expect(error).toHaveAttribute("data-error-code", "overset");
    expect(error).toHaveTextContent("spine author does not fit");
  });

  it("imports a template before any profile and saves setup only to the selected profile", async () => {
    mockedCommands.selectFile.mockResolvedValue({
      status: "ok",
      data: "/tmp/book/template.designcraft",
    });
    mockedCommands.coverSaveSetup.mockResolvedValue({
      status: "ok",
      data: panelState,
    });
    mockedCommands.coverRefreshTemplate.mockResolvedValue({ status: "ok", data: panelState });

    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();

    await user.click(await screen.findByTestId("cover-template-picker"));
    expect(mockedCommands.coverRefreshTemplate).toHaveBeenCalledWith(
      "/tmp/book.md", "/tmp/book/template.designcraft"
    );
    expect(mockedCommands.coverSaveSetup).not.toHaveBeenCalled();
    await screen.findByRole("option", { name: /Bookbite/ });
    await user.selectOptions(screen.getByRole("combobox", { name: "cover.output.label" }), "bookbite");
    await waitFor(() => expect(screen.getByTestId("cover-save-setup")).toBeEnabled());
    await user.click(screen.getByTestId("cover-save-setup"));

    await waitFor(() =>
      expect(mockedCommands.coverSaveSetup).toHaveBeenCalledWith(
        "/tmp/book.md",
        expect.objectContaining({
          spine_mode: "given",
          page_count: "320",
          template_source: null,
        }),
        "bookbite"
      )
    );
  });
});
