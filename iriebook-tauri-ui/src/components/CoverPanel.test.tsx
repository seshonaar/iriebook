import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CoverPanel } from "./CoverPanel";
import { toast } from "sonner";
import { commands, type CoverPanelState } from "../bindings";

const mockedCommands = vi.mocked(commands);

function formatting(choice: "literal" | "markdown" | "uppercase") {
  return {
    choice,
    markdown: choice !== "literal",
    uppercase: choice === "uppercase",
  };
}

const panelState: CoverPanelState = {
  design: {
    name: "canonical",
    sha256: "a".repeat(64),
    current_sha256: "a".repeat(64),
    stale: false,
    present: true,
    problem: null,
  },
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
    use_front_artwork_on_wrap: false,
  },
  artwork: {
    front: null,
    wrap: null,
    edge_top: null,
    edge_side: null,
    edge_bottom: null,
  },
  export_state: "never_exported",
  last_export: null,
  fields: [
    { name: "Title", kind: "standard", value: "", default_value: "Synthetic Title", formatting: formatting("literal") },
    { name: "Series", kind: "standard", value: "", default_value: "", formatting: formatting("literal") },
    { name: "Volume", kind: "standard", value: "", default_value: "", formatting: formatting("literal") },
    { name: "SideVolume", kind: "standard", value: "", default_value: "", formatting: formatting("literal") },
    { name: "Author", kind: "standard", value: "", default_value: "Synthetic Author", formatting: formatting("literal") },
    { name: "Blurb", kind: "standard", value: "", default_value: "", formatting: formatting("markdown") },
  ],
  new_custom_formatting: formatting("literal"),
  custom_variables: [],
  custom_variables_error: null,
  custom_variables_path: "/tmp/book/cover.yaml",
  detected_page_count: 320,
  effective_cover: "book_root",
  effective_cover_path: "/tmp/book/cover.jpg",
  preview_path: null,
  preview_revision: null,
  preview_content_sha256: null,
  preview_stale: false,
  wrap_preview_path: null,
  wrap_preview_revision: null,
  wrap_edges_preview_path: null,
  printed_edges_state: "never_exported",
  printed_edges_path: null,
};

describe("CoverPanel", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mockedCommands.coverPanelState.mockResolvedValue({
      status: "ok",
      data: panelState,
    });
    mockedCommands.coverProfilePageCount.mockResolvedValue({
      status: "ok",
      data: 320,
    });
    mockedCommands.coverDesignsState.mockResolvedValue({
      status: "ok",
      data: {
        designs: [
          {
            name: "canonical",
            sha256: "a".repeat(64),
            thumbnail_path: "/tmp/work/.iriebook/design-thumbnails/canonical.png",
            used_by: ["book"],
            problem: null,
          },
          {
            name: "noir",
            sha256: "c".repeat(64),
            thumbnail_path: null,
            used_by: [],
            problem: null,
          },
        ],
      },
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

  it("associates a workspace design and opens it in DesignCraft", async () => {
    const user = userEvent.setup();
    mockedCommands.coverAssociateDesign.mockResolvedValue({ status: "ok", data: panelState });
    mockedCommands.coverDesignPath.mockResolvedValue({
      status: "ok",
      data: "/workspace/designs/canonical.designcraft",
    });
    mockedCommands.openFile.mockResolvedValue({ status: "ok", data: null });

    render(<CoverPanel bookPath="/tmp/book.md" />);

    await user.selectOptions(await screen.findByTestId("cover-design-select"), "noir");
    expect(mockedCommands.coverAssociateDesign).toHaveBeenCalledWith("/tmp/book.md", "noir");

    await waitFor(() => expect(screen.getByTestId("cover-design-open")).toBeEnabled());
    await user.click(screen.getByTestId("cover-design-open"));
    expect(mockedCommands.coverDesignPath).toHaveBeenCalledWith("canonical");
    expect(mockedCommands.openFile).toHaveBeenCalledWith(
      "/workspace/designs/canonical.designcraft"
    );
  });

  it("browses for front artwork and installs it", async () => {
    const user = userEvent.setup();
    mockedCommands.selectFile.mockResolvedValue({
      status: "ok",
      data: "/tmp/pictures/front.png",
    });
    mockedCommands.coverSetArtwork.mockResolvedValue({
      status: "ok",
      data: {
        ...panelState,
        artwork: {
          ...panelState.artwork,
          front: {
            path: "/tmp/book/cover-art.jpg",
            file_name: "cover-art.jpg",
            width_px: 1200,
            height_px: 1800,
            byte_size: 234_000,
            revision: "1700000000000",
            fallback: false,
          },
        },
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);

    await user.click(await screen.findByTestId("cover-artwork-choose-front"));

    expect(mockedCommands.selectFile).toHaveBeenCalledWith(
      "cover.artwork.chooseFrontTitle",
      [
        ["Images", ["jpg", "jpeg", "png", "webp"]],
      ]
    );
    expect(mockedCommands.coverSetArtwork).toHaveBeenCalledWith(
      "/tmp/book.md",
      "front",
      "/tmp/pictures/front.png"
    );
    expect(await screen.findByTestId("cover-artwork-facts-front")).toHaveTextContent(
      "cover-art.jpg"
    );
    expect(screen.getByTestId("cover-artwork-remove-front")).toBeInTheDocument();
  });

  it("browses for top edge artwork and installs it", async () => {
    const user = userEvent.setup();
    mockedCommands.selectFile.mockResolvedValue({
      status: "ok",
      data: "/tmp/pictures/top.png",
    });
    mockedCommands.coverSetArtwork.mockResolvedValue({
      status: "ok",
      data: {
        ...panelState,
        artwork: {
          ...panelState.artwork,
          edge_top: {
            path: "/tmp/book/cover-edge-top.jpg",
            file_name: "cover-edge-top.jpg",
            width_px: 3000,
            height_px: 400,
            byte_size: 120_000,
            revision: "1700000000000",
            fallback: false,
          },
        },
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);

    await user.click(await screen.findByTestId("cover-artwork-choose-edge_top"));

    expect(mockedCommands.selectFile).toHaveBeenCalledWith(
      "cover.artwork.chooseEdgeTopTitle",
      [["Images", ["jpg", "jpeg", "png", "webp"]]]
    );
    expect(mockedCommands.coverSetArtwork).toHaveBeenCalledWith(
      "/tmp/book.md",
      "edge_top",
      "/tmp/pictures/top.png"
    );
    expect(await screen.findByTestId("cover-artwork-facts-edge_top")).toHaveTextContent(
      "cover-edge-top.jpg"
    );
    expect(screen.getByTestId("cover-artwork-image-edge_top")).toHaveAttribute(
      "src",
      "file:///tmp/book/cover-edge-top.jpg?v=1700000000000"
    );
    expect(screen.getByTestId("cover-artwork-remove-edge_top")).toBeInTheDocument();
  });

  it("warns when the wrap exported but the printed edges failed", async () => {
    const user = userEvent.setup();
    const warning = vi.spyOn(toast, "warning").mockImplementation(() => "");
    mockedCommands.coverExportWrap.mockResolvedValue({
      status: "ok",
      data: {
        panel: panelState,
        printed_edges_error: "the printed edges need a full wrap picture",
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);

    await user.selectOptions(
      await screen.findByLabelText("cover.output.label"),
      "bookbite"
    );
    await user.click(await screen.findByTestId("cover-wrap-export"));

    await waitFor(() =>
      expect(mockedCommands.coverExportWrap).toHaveBeenCalledWith(
        "/tmp/book.md",
        expect.any(Number),
        "bookbite"
      )
    );
    expect(warning).toHaveBeenCalledWith(
      "cover.toasts.printedEdgesFailed"
    );
  });

  it("shows cover.jpg as a fallback front without offering to remove it", async () => {
    mockedCommands.coverPanelState.mockResolvedValueOnce({
      status: "ok",
      data: {
        ...panelState,
        artwork: {
          ...panelState.artwork,
          front: {
            path: "/tmp/book/cover.jpg",
            file_name: "cover.jpg",
            width_px: 1200,
            height_px: 1800,
            byte_size: 1000,
            revision: "1700000000000",
            fallback: true,
          },
        },
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);

    expect(await screen.findByTestId("cover-artwork-fallback-front")).toHaveTextContent(
      "cover.artwork.fallback"
    );
    expect(screen.queryByTestId("cover-artwork-remove-front")).not.toBeInTheDocument();
  });

  it("removes the chosen wrap after confirmation", async () => {
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(true);
    mockedCommands.coverPanelState.mockResolvedValueOnce({
      status: "ok",
      data: {
        ...panelState,
        artwork: {
          ...panelState.artwork,
          wrap: {
            path: "/tmp/book/cover-wrap.jpg",
            file_name: "cover-wrap.jpg",
            width_px: 2700,
            height_px: 1800,
            byte_size: 4000,
            revision: "1700000000000",
            fallback: false,
          },
        },
      },
    });
    mockedCommands.coverClearArtwork.mockResolvedValue({ status: "ok", data: panelState });
    const user = userEvent.setup();

    render(<CoverPanel bookPath="/tmp/book.md" />);

    await user.click(await screen.findByTestId("cover-artwork-remove-wrap"));

    expect(confirm).toHaveBeenCalled();
    expect(mockedCommands.coverClearArtwork).toHaveBeenCalledWith("/tmp/book.md", "wrap");
    await waitFor(() =>
      expect(screen.getByTestId("cover-artwork-wrap")).toHaveAttribute("data-state", "absent")
    );
    confirm.mockRestore();
  });

  it("reports an unusable picture without hiding the panel", async () => {
    mockedCommands.selectFile.mockResolvedValue({
      status: "ok",
      data: "/tmp/pictures/notes.png",
    });
    mockedCommands.coverSetArtwork.mockResolvedValue({
      status: "error",
      error: { code: "invalid_artwork", message: "notes.png is not a supported picture" },
    });
    const user = userEvent.setup();

    render(<CoverPanel bookPath="/tmp/book.md" />);

    await user.click(await screen.findByTestId("cover-artwork-choose-front"));

    expect(await screen.findByTestId("cover-error")).toHaveAttribute(
      "data-error-code",
      "invalid_artwork"
    );
  });

  it("shows standard defaults as watermarks and custom rows in read-only value boxes", async () => {
    mockedCommands.coverPanelState.mockResolvedValue({
      status: "ok",
      data: {
        ...panelState,
        fields: [
          ...panelState.fields,
          { name: "Tagline", kind: "custom", value: "A night that does not end\nand a morning that never comes", default_value: "", formatting: formatting("markdown") },
          { name: "Imprint", kind: "custom", value: "Cartea I", default_value: "", formatting: formatting("literal") },
        ],
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);

    expect(await screen.findByTestId("cover-field-value-standard-Title")).toHaveAttribute(
      "placeholder",
      "Synthetic Title"
    );
    expect(screen.getByTestId("cover-field-value-standard-Title").tagName).toBe("INPUT");
    expect(screen.getByTestId("cover-field-value-standard-Title")).toHaveAttribute("readonly");
    expect(screen.getByTestId("cover-field-name-standard-Title")).toHaveAttribute("readonly");
    expect(screen.getByTestId("cover-field-name-custom-1")).toHaveValue("Tagline");
    expect(screen.getByTestId("cover-field-value-custom-1")).toHaveValue(
      "A night that does not end and a morning that never comes"
    );
    expect(screen.getByTestId("cover-field-name-custom-2")).toHaveValue("Imprint");
    expect(screen.getByTestId("cover-field-value-custom-2")).toHaveValue("Cartea I");
    expect(screen.getByTestId("cover-save-variables")).toBeDisabled();
  });

  it("edits a value in the pencil popup and saves fields through the core operation", async () => {
    mockedCommands.coverSaveFields.mockResolvedValue({
      status: "ok",
      data: {
        ...panelState,
        fields: [
          { ...panelState.fields[0], value: "Override Title", formatting: formatting("uppercase") },
          ...panelState.fields.slice(1),
          { name: "Tagline", kind: "custom", value: "A night that does not end", default_value: "", formatting: formatting("literal") },
        ],
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();

    await user.click(await screen.findByTestId("cover-field-pencil-standard-Title"));
    mockedCommands.coverToggleFieldFormatting.mockResolvedValue({
      choice: "uppercase",
      markdown: true,
      uppercase: true,
    });
    await user.click(screen.getByTestId("cover-field-popup-uppercase"));
    await waitFor(() =>
      expect(screen.getByTestId("cover-field-popup-uppercase")).toBeChecked()
    );
    expect(screen.getByTestId("cover-field-popup-markdown")).toBeChecked();
    fireEvent.change(screen.getByTestId("cover-field-popup-value"), {
      target: { value: "Override Title" },
    });
    await user.click(screen.getByTestId("cover-field-popup-done"));
    await user.click(screen.getByTestId("cover-add-variable"));
    await user.type(screen.getByTestId("cover-field-name-custom-1"), "Tagline");
    await user.click(screen.getByTestId("cover-field-pencil-custom-1"));
    fireEvent.change(screen.getByTestId("cover-field-popup-value"), {
      target: { value: "A night that does not end" },
    });
    await user.click(screen.getByTestId("cover-field-popup-done"));

    expect(screen.getByTestId("cover-variables-dirty")).toBeInTheDocument();
    expect(screen.getByTestId("cover-ebook-preview")).toBeDisabled();
    await user.click(screen.getByTestId("cover-save-variables"));

    await waitFor(() =>
      expect(mockedCommands.coverSaveFields).toHaveBeenCalledWith(
        "/tmp/book.md",
        [
          { name: "Title", value: "Override Title", formatting: "uppercase" },
          { name: "Series", value: "", formatting: "literal" },
          { name: "Volume", value: "", formatting: "literal" },
          { name: "SideVolume", value: "", formatting: "literal" },
          { name: "Author", value: "", formatting: "literal" },
          { name: "Blurb", value: "", formatting: "markdown" },
          { name: "Tagline", value: "A night that does not end", formatting: "literal" },
        ]
      )
    );
    expect(screen.queryByTestId("cover-variables-dirty")).not.toBeInTheDocument();
    expect(screen.getByTestId("cover-ebook-preview")).toBeEnabled();
    expect(screen.getByTestId("cover-field-value-standard-Title")).toHaveValue(
      "Override Title"
    );
  });

  it("keeps the custom variable editor recoverable when cover.yaml is invalid", async () => {
    mockedCommands.coverPanelState.mockResolvedValue({
      status: "ok",
      data: {
        ...panelState,
        custom_variables: [],
        custom_variables_error: "cover.yaml field \"Title\" is reserved for edition metadata",
      },
    });
    mockedCommands.openFile.mockResolvedValue({ status: "ok", data: null });

    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();

    const problem = await screen.findByTestId("cover-variables-error");
    expect(problem).toHaveTextContent("reserved");
    expect(screen.getByTestId("cover-add-variable")).toBeDisabled();
    expect(screen.getByTestId("cover-save-variables")).toBeDisabled();
    expect(screen.getByTestId("cover-field-pencil-standard-Title")).toBeDisabled();

    await user.click(screen.getByTestId("cover-variables-open"));
    expect(mockedCommands.openFile).toHaveBeenCalledWith("/tmp/book/cover.yaml");
  });

  it("marks a design and preview that changed since the last render", async () => {
    mockedCommands.coverPanelState.mockResolvedValueOnce({
      status: "ok",
      data: {
        ...panelState,
        design: { ...panelState.design!, stale: true, current_sha256: "d".repeat(64) },
        preview_stale: true,
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);

    expect(await screen.findByTestId("cover-design-stale")).toBeInTheDocument();
    expect(screen.getByTestId("cover-preview-stale")).toBeInTheDocument();
  });

  it("defaults to EPUB and shows printer controls only for a PDF profile", async () => {
    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();
    expect(await screen.findByTestId("cover-ebook-preview")).toBeInTheDocument();
    expect(screen.queryByTestId("cover-print-setup")).not.toBeInTheDocument();
    expect(screen.getByTestId("cover-use-as-ebook")).toHaveAccessibleName("Use as ebook cover");
    expect(screen.getByTestId("cover-design-select")).toBeInTheDocument();
    expect(screen.queryByTestId("cover-effective-cover")).not.toBeInTheDocument();
    expect(screen.queryByTestId("cover-legacy-profile-artwork")).not.toBeInTheDocument();
    expect(screen.getByTestId("cover-adoption-state")).toHaveAttribute("data-state", "preview");
    await screen.findByRole("option", { name: /Draft2Digital/ });
    await user.selectOptions(screen.getByRole("combobox", { name: "cover.output.label" }), "draft_2_digital");
    expect(await screen.findByTestId("cover-print-setup")).toBeInTheDocument();
    expect(screen.getByTestId("cover-setup-defaults-hint")).toBeInTheDocument();
    for (const testId of [
      "cover-printer",
      "cover-binding",
      "cover-bleed",
      "cover-fold-safety",
      "cover-min-spine-lettering",
      "cover-spine-mode",
      "cover-spine-width",
      "cover-thickness-per-page",
      "cover-leaf-caliper",
      "cover-spine-allowance",
      "cover-page-count",
      "cover-use-front-artwork-on-wrap",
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
      error: { code: "invalid_design", message: "config.json is not a valid cover config" },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);

    const error = await screen.findByTestId("cover-error");
    expect(error).toHaveAttribute("data-error-code", "invalid_design");
    expect(screen.queryByTestId("cover-print-setup")).not.toBeInTheDocument();
    expect(screen.getByTestId("cover-retry")).toBeInTheDocument();
  });

  it("loads a stored front preview when the panel opens", async () => {
    mockedCommands.coverPanelState.mockResolvedValueOnce({
      status: "ok",
      data: {
        ...panelState,
        preview_path: "/tmp/book/.iriebook/covers/previews/front.png",
        preview_revision: "42",
        preview_content_sha256: "c".repeat(64),
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);

    const image = await screen.findByTestId("cover-ebook-preview-image");
    expect(image).toHaveAttribute(
      "src",
      "file:///tmp/book/.iriebook/covers/previews/front.png?v=42"
    );
    expect(screen.getByTestId("cover-use-as-ebook")).toBeEnabled();
    expect(mockedCommands.coverPreviewFront).not.toHaveBeenCalled();
  });

  it("shows a stale stored preview but does not offer adoption", async () => {
    mockedCommands.coverPanelState.mockResolvedValueOnce({
      status: "ok",
      data: {
        ...panelState,
        preview_path: "/tmp/book/.iriebook/covers/previews/front.png",
        preview_revision: "42",
        preview_content_sha256: "c".repeat(64),
        preview_stale: true,
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);

    expect(await screen.findByTestId("cover-ebook-preview-image")).toBeInTheDocument();
    expect(screen.getByTestId("cover-preview-stale")).toBeInTheDocument();
    expect(screen.getByTestId("cover-use-as-ebook")).toBeDisabled();
  });

  it("shows a loading animation while the cover preview renders", async () => {
    let resolvePreview!: (value: Awaited<ReturnType<typeof commands.coverPreviewFront>>) => void;
    mockedCommands.coverPreviewFront.mockReturnValue(
      new Promise((resolve) => {
        resolvePreview = resolve;
      })
    );

    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();
    await user.click(await screen.findByTestId("cover-ebook-preview"));

    expect(await screen.findByTestId("cover-ebook-preview-loading")).toHaveTextContent(
      "cover.preview.wait"
    );
    expect(screen.getByTestId("cover-ebook-preview")).toHaveAttribute("aria-busy", "true");
    expect(screen.getByTestId("cover-ebook-preview")).toHaveTextContent(
      "cover.preview.renderingFront"
    );
    expect(screen.getByTestId("cover-ebook-preview-spinner")).toHaveClass(
      "motion-safe:animate-spin"
    );

    await act(async () => {
      resolvePreview({
        status: "ok",
        data: {
          path: "/tmp/book/.iriebook/covers/previews/front.png",
          width_px: 864,
          height_px: 1296,
          design_sha256: "a".repeat(64),
          content_sha256: "b".repeat(64),
          revision: "42",
        },
      });
    });

    await waitFor(() =>
      expect(screen.queryByTestId("cover-ebook-preview-loading")).not.toBeInTheDocument()
    );
    expect(screen.getByTestId("cover-ebook-preview")).toHaveAttribute("aria-busy", "false");
  });

  it("shows a loading animation while the wrap preview renders", async () => {
    let resolvePreview!: (value: Awaited<ReturnType<typeof commands.coverPreviewWrap>>) => void;
    mockedCommands.coverPreviewWrap.mockReturnValue(
      new Promise((resolve) => {
        resolvePreview = resolve;
      })
    );

    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();
    await screen.findByRole("option", { name: /Draft2Digital/ });
    await user.selectOptions(
      screen.getByRole("combobox", { name: "cover.output.label" }),
      "draft_2_digital"
    );
    await user.click(await screen.findByTestId("cover-wrap-preview"));

    expect(await screen.findByTestId("cover-wrap-preview-loading")).toHaveTextContent(
      "cover.preview.wait"
    );
    expect(screen.getByTestId("cover-wrap-preview")).toHaveAttribute("aria-busy", "true");
    expect(screen.getByTestId("cover-wrap-preview")).toHaveTextContent(
      "cover.preview.renderingWrap"
    );
    expect(screen.getByTestId("cover-wrap-preview-spinner")).toHaveClass(
      "motion-safe:animate-spin"
    );

    await act(async () => {
      resolvePreview({
        status: "ok",
        data: {
          path: "/tmp/book/.iriebook/covers/previews/draft_2_digital/wrap-preview.pdf",
          revision: "9",
          printed_edges_path: null,
          printed_edges_error: null,
          page_count: 320,
          detected_page_count: 320,
        },
      });
    });

    await waitFor(() =>
      expect(screen.queryByTestId("cover-wrap-preview-loading")).not.toBeInTheDocument()
    );
    expect(screen.getByTestId("cover-wrap-preview")).toHaveAttribute("aria-busy", "false");
  });

  it("shows a loading animation while the wrap exports", async () => {
    let resolveExport!: (value: Awaited<ReturnType<typeof commands.coverExportWrap>>) => void;
    mockedCommands.coverExportWrap.mockReturnValue(
      new Promise((resolve) => {
        resolveExport = resolve;
      })
    );

    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();
    await screen.findByRole("option", { name: /Draft2Digital/ });
    await user.selectOptions(
      screen.getByRole("combobox", { name: "cover.output.label" }),
      "draft_2_digital"
    );
    await user.click(await screen.findByTestId("cover-wrap-export"));

    expect(await screen.findByTestId("cover-wrap-export-loading")).toHaveTextContent(
      "cover.preview.wait"
    );
    const exportButton = screen.getByTestId("cover-wrap-export");
    expect(exportButton).toHaveAttribute("aria-busy", "true");
    expect(exportButton).toHaveTextContent("cover.wrap.exporting");
    expect(screen.getByTestId("cover-wrap-export-spinner")).toHaveClass(
      "motion-safe:animate-spin"
    );
    expect(exportButton).toBeDisabled();
    expect(screen.getByTestId("cover-wrap-preview")).toBeDisabled();

    await act(async () => {
      resolveExport({
        status: "ok",
        data: { panel: panelState, printed_edges_error: null },
      });
    });

    await waitFor(() =>
      expect(screen.queryByTestId("cover-wrap-export-loading")).not.toBeInTheDocument()
    );
    expect(exportButton).toHaveAttribute("aria-busy", "false");
    expect(exportButton).toHaveTextContent("cover.wrap.export");
    expect(exportButton).toBeEnabled();
  });

  it("offers the edge proof beside the wrap when Generate wrap renders both", async () => {
    const user = userEvent.setup();
    mockedCommands.coverPreviewWrap.mockResolvedValue({
      status: "ok",
      data: {
        path: "/tmp/book/.iriebook/covers/previews/draft_2_digital/wrap-preview.pdf",
        revision: "9",
        printed_edges_path:
          "/tmp/book/.iriebook/covers/previews/draft_2_digital/printed-edges-preview.pdf",
        printed_edges_error: null,
        page_count: 320,
        detected_page_count: 320,
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);
    await screen.findByRole("option", { name: /Draft2Digital/ });
    await user.selectOptions(
      screen.getByRole("combobox", { name: "cover.output.label" }),
      "draft_2_digital"
    );

    const previewButton = await screen.findByTestId("cover-wrap-preview");
    expect(previewButton).toHaveTextContent("cover.wrap.preview");
    await user.click(previewButton);

    const result = await screen.findByTestId("cover-wrap-preview-result");
    expect(result).toHaveTextContent("cover.wrap.previewReady");
    expect(screen.getByTestId("cover-open-wrap-preview")).toHaveTextContent(
      "cover.wrap.openPreview"
    );
    const edges = screen.getByTestId("cover-open-printed-edges-preview");
    expect(edges).toHaveTextContent("cover.printedEdges.openPreview");

    await user.click(edges);
    expect(mockedCommands.openFile).toHaveBeenCalledWith(
      "/tmp/book/.iriebook/covers/previews/draft_2_digital/printed-edges-preview.pdf"
    );
  });

  it("warns when Generate wrap rendered the wrap but the edge proof failed", async () => {
    const user = userEvent.setup();
    const warning = vi.spyOn(toast, "warning").mockImplementation(() => "");
    mockedCommands.coverPreviewWrap.mockResolvedValue({
      status: "ok",
      data: {
        path: "/tmp/book/.iriebook/covers/previews/draft_2_digital/wrap-preview.pdf",
        revision: "9",
        printed_edges_path: null,
        printed_edges_error: "edge render failed",
        page_count: 320,
        detected_page_count: 320,
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);
    await screen.findByRole("option", { name: /Draft2Digital/ });
    await user.selectOptions(
      screen.getByRole("combobox", { name: "cover.output.label" }),
      "draft_2_digital"
    );
    await user.click(await screen.findByTestId("cover-wrap-preview"));

    await screen.findByTestId("cover-wrap-preview-result");
    expect(screen.queryByTestId("cover-open-printed-edges-preview")).not.toBeInTheDocument();
    expect(warning).toHaveBeenCalledWith("cover.toasts.printedEdgesFailed");
  });

  it("previews, adopts, and reports the adopted state", async () => {
    const onAdopted = vi.fn();
    mockedCommands.coverPreviewFront.mockResolvedValue({
      status: "ok",
      data: {
        path: "/tmp/book/.iriebook/covers/previews/front.png",
        width_px: 864,
        height_px: 1296,
        design_sha256: "a".repeat(64),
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

  it("opens the ebook front preview in the zoom viewer", async () => {
    mockedCommands.coverPreviewFront.mockResolvedValue({
      status: "ok",
      data: {
        path: "/tmp/book/.iriebook/covers/previews/front.png",
        width_px: 864,
        height_px: 1296,
        design_sha256: "a".repeat(64),
        content_sha256: "b".repeat(64),
        revision: "42",
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();

    await user.click(await screen.findByTestId("cover-ebook-preview"));
    await user.click(await screen.findByTestId("cover-ebook-preview-image"));

    expect(
      await screen.findByRole("button", { name: "books.viewer.zoomIn" })
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "books.viewer.zoomOut" })
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "books.viewer.zoomReset" })
    ).toBeInTheDocument();
  });

  it("loads a stored wrap preview for the selected profile", async () => {
    mockedCommands.coverPanelState.mockResolvedValue({
      status: "ok",
      data: {
        ...panelState,
        wrap_preview_path: "/tmp/book/.iriebook/covers/previews/draft_2_digital/wrap-preview.pdf",
        wrap_preview_revision: "7",
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();
    await screen.findByRole("option", { name: /Draft2Digital/ });
    await user.selectOptions(
      screen.getByRole("combobox", { name: "cover.output.label" }),
      "draft_2_digital"
    );

    const link = await screen.findByTestId("cover-wrap-preview-result");
    expect(link).toHaveAttribute(
      "data-path",
      "/tmp/book/.iriebook/covers/previews/draft_2_digital/wrap-preview.pdf"
    );
    expect(screen.getByTestId("cover-open-wrap-preview")).toHaveClass("text-sky-300");
    expect(mockedCommands.coverPreviewWrap).not.toHaveBeenCalled();
  });

  it("keeps a stored wrap preview link usable", async () => {
    mockedCommands.coverPanelState.mockResolvedValue({
      status: "ok",
      data: {
        ...panelState,
        wrap_preview_path: "/tmp/book/.iriebook/covers/previews/draft_2_digital/wrap-preview.pdf",
        wrap_preview_revision: "7",
      },
    });
    mockedCommands.openFile.mockResolvedValue({ status: "ok", data: null });

    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();
    await screen.findByRole("option", { name: /Draft2Digital/ });
    await user.selectOptions(
      screen.getByRole("combobox", { name: "cover.output.label" }),
      "draft_2_digital"
    );
    await user.click(await screen.findByTestId("cover-open-wrap-preview"));

    await waitFor(() =>
      expect(mockedCommands.openFile).toHaveBeenCalledWith(
        "/tmp/book/.iriebook/covers/previews/draft_2_digital/wrap-preview.pdf"
      )
    );
  });

  it("renders a wrap preview without opening an external viewer", async () => {
    mockedCommands.coverPreviewWrap.mockResolvedValue({
      status: "ok",
      data: {
        path: "/tmp/book/.iriebook/covers/previews/draft_2_digital/wrap-preview.pdf",
        revision: "7",
        printed_edges_path: null,
        printed_edges_error: null,
        page_count: 320,
        detected_page_count: 320,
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
      "/tmp/book/.iriebook/covers/previews/draft_2_digital/wrap-preview.pdf"
    );
    expect(screen.getByTestId("cover-open-wrap-preview")).toHaveClass("text-sky-300");
    expect(mockedCommands.openFile).not.toHaveBeenCalled();
    await user.selectOptions(screen.getByRole("combobox", { name: "cover.output.label" }), "bookbite");
    expect(screen.queryByTestId("cover-wrap-preview-result")).not.toBeInTheDocument();
    expect(mockedCommands.coverPanelState).toHaveBeenLastCalledWith("/tmp/book.md", "bookbite");
  });

  it("shows the effective page count returned by the wrap preview without saving setup", async () => {
    mockedCommands.coverPreviewWrap.mockResolvedValue({
      status: "ok",
      data: {
        path: "/tmp/book/.iriebook/covers/previews/draft_2_digital/wrap-preview.pdf",
        revision: "9",
        printed_edges_path: null,
        printed_edges_error: null,
        page_count: 342,
        detected_page_count: 342,
      },
    });
    mockedCommands.coverProfilePageCount.mockResolvedValue({
      status: "ok",
      data: 360,
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();
    await screen.findByRole("option", { name: /Draft2Digital/ });
    await user.selectOptions(screen.getByRole("combobox", { name: "cover.output.label" }), "draft_2_digital");

    const input = screen.getByTestId("cover-page-count");
    await waitFor(() => expect(input).toHaveValue(320));
    await user.click(screen.getByTestId("cover-wrap-preview"));

    await waitFor(() =>
      expect(mockedCommands.coverPreviewWrap).toHaveBeenCalledWith(
        "/tmp/book.md",
        320,
        "draft_2_digital"
      )
    );
    await waitFor(() => expect(input).toHaveValue(342));
    expect(input).toHaveAttribute("readonly");
    expect(screen.getByTestId("cover-page-count-detected")).toBeInTheDocument();
    expect(mockedCommands.coverSaveSetup).not.toHaveBeenCalled();

    await user.click(screen.getByTestId("cover-refresh-page-count"));
    await waitFor(() => expect(input).toHaveValue(360));
    expect(mockedCommands.coverProfilePageCount).toHaveBeenCalledWith(
      "/tmp/book.md",
      "draft_2_digital"
    );
    expect(mockedCommands.coverSaveSetup).not.toHaveBeenCalled();
  });

  it("keeps the typed page count editable when the preview used the fallback", async () => {
    mockedCommands.coverPanelState.mockResolvedValue({
      status: "ok",
      data: { ...panelState, detected_page_count: null },
    });
    mockedCommands.coverPreviewWrap.mockResolvedValue({
      status: "ok",
      data: {
        path: "/tmp/book/.iriebook/covers/previews/draft_2_digital/wrap-preview.pdf",
        revision: "10",
        printed_edges_path: null,
        printed_edges_error: null,
        page_count: 320,
        detected_page_count: null,
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();
    await screen.findByRole("option", { name: /Draft2Digital/ });
    await user.selectOptions(screen.getByRole("combobox", { name: "cover.output.label" }), "draft_2_digital");

    const input = screen.getByTestId("cover-page-count");
    await user.click(screen.getByTestId("cover-wrap-preview"));

    await waitFor(() =>
      expect(mockedCommands.coverPreviewWrap).toHaveBeenCalledWith(
        "/tmp/book.md",
        320,
        "draft_2_digital"
      )
    );
    expect(input).toHaveValue(320);
    expect(input).not.toHaveAttribute("readonly");
    expect(screen.queryByTestId("cover-page-count-detected")).not.toBeInTheDocument();

    await user.clear(input);
    await user.type(input, "321");
    expect(input).toHaveValue(321);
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

  it("opens the exported wrap measurement sidecar when present", async () => {
    const user = userEvent.setup();
    mockedCommands.openFile.mockResolvedValue({ status: "ok", data: null });
    mockedCommands.coverPanelState.mockResolvedValueOnce({
      status: "ok",
      data: {
        ...panelState,
        export_state: "current",
        last_export: {
          path: "/tmp/book/.iriebook/covers/exports/wrap.pdf",
          measurements_path:
            "/tmp/book/.iriebook/covers/exports/wrap-measurements.txt",
          exported_at: "2026-12-26T12:00:00Z",
          pdf_standard: "pdf_x_1a",
          page_count: 320,
          binding: "perfect_bound",
          printer: "Synthetic Printer",
          interior_paper: "Cream 80gsm",
          cover_stock: "Matte 300gsm",
          cover_finish: "Matte",
          trim_width_mm: 152.4,
          trim_height_mm: 228.6,
          spine_mode: "given",
          spine_width_mm: 19.05,
          design_sha256: "a".repeat(64),
          metadata_title: "Synthetic Title",
          metadata_author: "Synthetic Author",
        },
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);

    await user.click(await screen.findByTestId("cover-open-measurements"));

    expect(mockedCommands.openFile).toHaveBeenCalledWith(
      "/tmp/book/.iriebook/covers/exports/wrap-measurements.txt"
    );
  });

  it("does not link a missing measurement sidecar", async () => {
    mockedCommands.coverPanelState.mockResolvedValueOnce({
      status: "ok",
      data: {
        ...panelState,
        export_state: "current",
        last_export: {
          path: "/tmp/book/.iriebook/covers/exports/wrap.pdf",
          measurements_path: null,
          exported_at: "2026-12-26T12:00:00Z",
          pdf_standard: "pdf_x_1a",
          page_count: 320,
          binding: "perfect_bound",
          printer: "Synthetic Printer",
          interior_paper: "Cream 80gsm",
          cover_stock: "Matte 300gsm",
          cover_finish: "Matte",
          trim_width_mm: 152.4,
          trim_height_mm: 228.6,
          spine_mode: "given",
          spine_width_mm: 19.05,
          design_sha256: "a".repeat(64),
          metadata_title: "Synthetic Title",
          metadata_author: "Synthetic Author",
        },
      },
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);

    expect(await screen.findByTestId("cover-open-export")).toBeInTheDocument();
    expect(
      screen.queryByTestId("cover-open-measurements")
    ).not.toBeInTheDocument();
  });

  it("saves setup only to the selected profile", async () => {
    mockedCommands.coverSaveSetup.mockResolvedValue({
      status: "ok",
      data: panelState,
    });

    render(<CoverPanel bookPath="/tmp/book.md" />);
    const user = userEvent.setup();

    await screen.findByRole("option", { name: /Bookbite/ });
    expect(mockedCommands.coverSaveSetup).not.toHaveBeenCalled();
    await user.selectOptions(screen.getByRole("combobox", { name: "cover.output.label" }), "bookbite");
    await waitFor(() => expect(screen.getByTestId("cover-save-setup")).toBeEnabled());
    await user.click(screen.getByTestId("cover-use-front-artwork-on-wrap"));
    await user.click(screen.getByTestId("cover-save-setup"));

    await waitFor(() =>
      expect(mockedCommands.coverSaveSetup).toHaveBeenCalledWith(
        "/tmp/book.md",
        expect.objectContaining({
          spine_mode: "given",
          page_count: "320",
          use_front_artwork_on_wrap: true,
        }),
        "bookbite"
      )
    );
    expect(
      mockedCommands.coverSaveSetup.mock.calls[0][1]
    ).not.toHaveProperty("template_source");
  });
});
