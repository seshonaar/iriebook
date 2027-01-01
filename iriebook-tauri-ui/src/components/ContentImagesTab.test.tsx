import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { chooseOption } from "../test/select";
import { toast } from "sonner";
import type { BookInfo, ContentImageRow } from "../bindings";
import { commands } from "../bindings";
import { useAppContext, type AppState } from "../contexts/AppContext";
import { ContentImagesTab } from "./ContentImagesTab";

vi.mock("../contexts/AppContext", () => ({
  useAppContext: vi.fn(),
}));

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn(), loading: vi.fn(), dismiss: vi.fn() },
}));

const mockedCommands = vi.mocked(commands);
const mockedUseAppContext = vi.mocked(useAppContext);
const mockedToastSuccess = vi.mocked(toast.success);

const books: BookInfo[] = [
  {
    path: "/library/alpha/manuscript.md",
    display_name: "Alpha",
    selected: false,
    cover_image_path: null,
    metadata: null,
    google_docs_sync_info: null,
    git_changed_files: [],
  },
  {
    path: "/library/beta/manuscript.md",
    display_name: "Beta",
    selected: false,
    cover_image_path: null,
    metadata: null,
    google_docs_sync_info: null,
    git_changed_files: [],
  },
];

const defaultLayout = {
  description: null,
  width: null,
  height: null,
  anchor: null,
  page_break: false,
  page_container: "full-page" as const,
  page_fill: null,
  placement: null,
};

const chapters = [
  { ordinal: 1, title: "Prologue" },
  { ordinal: 2, title: "Chapter One" },
];

const catalog = {
  chapters,
  has_dedication: true,
  images: [
    {
      relative_path: "images/map.png",
      path: "/library/alpha/images/map.png",
      width_px: 640,
      height_px: 320,
      byte_size: 2048,
      revision: "42",
      used: true,
      layout: defaultLayout,
      syntax: "[IMAGE: images/map.png]",
    },
    {
      relative_path: "images/vector.svg",
      path: "/library/alpha/images/vector.svg",
      width_px: 0,
      height_px: 0,
      byte_size: 512,
      revision: "7",
      used: false,
      layout: defaultLayout,
      syntax: "[IMAGE: images/vector.svg]",
    },
  ],
};

function stateWith(images: ContentImageRow[] = catalog.images) {
  return { images, chapters, has_dedication: true };
}

function contextState(viewedBookIndex: number | null, bookList = books): AppState {
  return {
    books: bookList,
    viewedBookIndex,
  } as AppState;
}

function renderTab(viewedBookIndex: number | null = 0, bookList = books) {
  const dispatch = vi.fn();
  mockedUseAppContext.mockReturnValue({
    state: contextState(viewedBookIndex, bookList),
    dispatch,
  });
  return { dispatch, ...render(<ContentImagesTab />) };
}

describe("ContentImagesTab", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mockedCommands.contentImagesState.mockResolvedValue({
      status: "ok",
      data: catalog,
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("lists content images with facts, usage, syntax and thumbnails", async () => {
    renderTab();

    expect(await screen.findByTestId("content-images-list")).toBeInTheDocument();
    expect(mockedCommands.contentImagesState).toHaveBeenCalledWith(
      "/library/alpha/manuscript.md"
    );

    const mapRow = screen.getByTestId("content-image-row-images/map.png");
    expect(mapRow).toHaveAttribute("data-used", "true");
    expect(screen.getByTestId("content-image-usage-images/map.png")).toHaveTextContent(
      "contentImages.used"
    );
    expect(screen.getByTestId("content-image-facts-images/map.png")).toHaveTextContent(
      "640 × 320 · 2 KB"
    );
    expect(screen.getByTestId("content-image-syntax-images/map.png")).toHaveTextContent(
      "[IMAGE: images/map.png]"
    );
    expect(screen.getByTestId("content-image-thumbnail-images/map.png")).toHaveAttribute(
      "src",
      "file:///library/alpha/images/map.png?v=42"
    );

    const vectorRow = screen.getByTestId("content-image-row-images/vector.svg");
    expect(vectorRow).toHaveAttribute("data-used", "false");
    expect(screen.getByTestId("content-image-usage-images/vector.svg")).toHaveTextContent(
      "contentImages.unused"
    );
    expect(screen.getByTestId("content-image-facts-images/vector.svg")).toHaveTextContent(
      "contentImages.unreadable · 512 B"
    );

    const picker = screen.getByRole("combobox", { name: "contentImages.book.label" });
    expect(picker).toHaveTextContent("Alpha");
    await userEvent.click(picker);
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "contentImages.book.choose",
      "Alpha",
      "Beta",
    ]);
    await userEvent.keyboard("{Escape}");
  });

  it("syncs the book selector with the shared active book", async () => {
    const { dispatch } = renderTab();
    await screen.findByTestId("content-images-list");

    const picker = screen.getByRole("combobox", { name: "contentImages.book.label" });
    await chooseOption(picker, "Beta");
    expect(dispatch).toHaveBeenCalledWith({ type: "SET_VIEWED_BOOK", payload: 1 });

    await chooseOption(picker, "contentImages.book.choose");
    expect(dispatch).toHaveBeenCalledWith({ type: "SET_VIEWED_BOOK", payload: null });
  });

  it("follows active book changes made in the main list", async () => {
    const { rerender } = renderTab(0);
    await waitFor(() =>
      expect(mockedCommands.contentImagesState).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md"
      )
    );

    mockedUseAppContext.mockReturnValue({
      state: contextState(1),
      dispatch: vi.fn(),
    });
    rerender(<ContentImagesTab />);

    await waitFor(() =>
      expect(mockedCommands.contentImagesState).toHaveBeenLastCalledWith(
        "/library/beta/manuscript.md"
      )
    );
  });

  it("copies the core-owned directive for a row", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-image-copy-images/map.png"));

    await waitFor(() =>
      expect(writeText).toHaveBeenCalledWith("[IMAGE: images/map.png]")
    );
    expect(mockedToastSuccess).toHaveBeenCalledWith("contentImages.copied");
  });

  it("opens the zoom preview from a thumbnail", async () => {
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-image-preview-images/map.png"));

    expect(await screen.findByTestId("image-preview-viewport")).toBeInTheDocument();
  });

  it("shows an empty state when the images folder has no files", async () => {
    mockedCommands.contentImagesState.mockResolvedValue({
      status: "ok",
      data: { images: [], chapters: [], has_dedication: false },
    });
    renderTab();

    expect(await screen.findByTestId("content-images-empty")).toHaveTextContent(
      "contentImages.empty"
    );
    expect(screen.queryByTestId("content-images-list")).not.toBeInTheDocument();
  });

  it("prompts for a book without loading images when no book is active", () => {
    renderTab(null);

    expect(screen.getByTestId("content-images-empty")).toHaveTextContent(
      "contentImages.emptyChooseBook"
    );
    expect(screen.getByRole("combobox", { name: "contentImages.book.label" })).toHaveTextContent(
      "contentImages.book.choose"
    );
    expect(mockedCommands.contentImagesState).not.toHaveBeenCalled();
  });

  it("shows the backend error without treating it as an empty catalog", async () => {
    mockedCommands.contentImagesState.mockResolvedValue({
      status: "error",
      error: "images path is not a directory",
    });
    renderTab();

    expect(await screen.findByTestId("content-images-error")).toHaveTextContent(
      "images path is not a directory"
    );
    expect(screen.queryByTestId("content-images-empty")).not.toBeInTheDocument();
  });

  it("imports multiple selected images through the core operation", async () => {
    const sources = ["/incoming/map.png", "/incoming/chart.jpg"];
    const updated = stateWith([
      ...catalog.images,
      {
        relative_path: "images/chart.jpg",
        path: "/library/alpha/images/chart.jpg",
        width_px: 320,
        height_px: 180,
        byte_size: 1024,
        revision: "90",
        used: false,
        layout: defaultLayout,
        syntax: "[IMAGE: images/chart.jpg]",
      },
    ]);
    mockedCommands.selectFiles.mockResolvedValue({ status: "ok", data: sources });
    mockedCommands.contentImagesImport.mockResolvedValue({
      status: "ok",
      data: { status: "completed", state: updated, imported: 1, overwritten: 1, skipped: 0 },
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-images-import"));

    await waitFor(() =>
      expect(mockedCommands.selectFiles).toHaveBeenCalledWith(
        "contentImages.importPickerTitle",
        [["contentImages.imageFilter", ["png", "jpg", "jpeg"]]]
      )
    );
    await waitFor(() =>
      expect(mockedCommands.contentImagesImport).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        sources,
        []
      )
    );
    expect(await screen.findByTestId("content-image-row-images/chart.jpg")).toBeInTheDocument();
    expect(mockedToastSuccess).toHaveBeenCalledWith("contentImages.imported");
    expect(screen.queryByTestId("content-image-import-dialog")).not.toBeInTheDocument();
  });

  it("asks overwrite or skip for each conflicting import", async () => {
    const sources = ["/incoming/map.png", "/incoming/vector.svg"];
    const conflicts = [
      {
        source_path: sources[0],
        file_name: "map.png",
        relative_path: "images/map.png",
      },
      {
        source_path: sources[1],
        file_name: "vector.svg",
        relative_path: "images/vector.svg",
      },
    ];
    mockedCommands.selectFiles.mockResolvedValue({ status: "ok", data: sources });
    mockedCommands.contentImagesImport
      .mockResolvedValueOnce({
        status: "ok",
        data: { status: "needs_decisions", conflicts },
      })
      .mockResolvedValueOnce({
        status: "ok",
        data: {
          status: "completed",
          state: catalog,
          imported: 0,
          overwritten: 1,
          skipped: 1,
        },
      });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-images-import"));
    const dialog = await screen.findByTestId("content-image-import-dialog");
    expect(dialog).toHaveAttribute("data-conflict", "images/map.png");

    fireEvent.click(screen.getByTestId("content-image-import-skip"));
    await waitFor(() =>
      expect(screen.getByTestId("content-image-import-dialog")).toHaveAttribute(
        "data-conflict",
        "images/vector.svg"
      )
    );
    fireEvent.click(screen.getByTestId("content-image-import-overwrite"));

    await waitFor(() =>
      expect(mockedCommands.contentImagesImport).toHaveBeenLastCalledWith(
        "/library/alpha/manuscript.md",
        sources,
        [
          { source_path: sources[0], decision: "skip" },
          { source_path: sources[1], decision: "overwrite" },
        ]
      )
    );
    await waitFor(() =>
      expect(screen.queryByTestId("content-image-import-dialog")).not.toBeInTheDocument()
    );
    expect(mockedToastSuccess).toHaveBeenCalledWith("contentImages.imported");
  });

  it("applies one overwrite or skip choice to all remaining conflicts", async () => {
    const sources = ["/incoming/map.png", "/incoming/vector.svg"];
    const conflicts = [
      {
        source_path: sources[0],
        file_name: "map.png",
        relative_path: "images/map.png",
      },
      {
        source_path: sources[1],
        file_name: "vector.svg",
        relative_path: "images/vector.svg",
      },
    ];
    mockedCommands.selectFiles.mockResolvedValue({ status: "ok", data: sources });
    mockedCommands.contentImagesImport
      .mockResolvedValueOnce({
        status: "ok",
        data: { status: "needs_decisions", conflicts },
      })
      .mockResolvedValueOnce({
        status: "ok",
        data: {
          status: "completed",
          state: catalog,
          imported: 0,
          overwritten: 2,
          skipped: 0,
        },
      });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-images-import"));
    await screen.findByTestId("content-image-import-dialog");
    fireEvent.click(screen.getByTestId("content-image-import-apply-all"));
    fireEvent.click(screen.getByTestId("content-image-import-overwrite"));

    await waitFor(() =>
      expect(mockedCommands.contentImagesImport).toHaveBeenLastCalledWith(
        "/library/alpha/manuscript.md",
        sources,
        [
          { source_path: sources[0], decision: "overwrite" },
          { source_path: sources[1], decision: "overwrite" },
        ]
      )
    );
  });

  it("cancels a conflicting import without running it again", async () => {
    const sources = ["/incoming/map.png"];
    mockedCommands.selectFiles.mockResolvedValue({ status: "ok", data: sources });
    mockedCommands.contentImagesImport.mockResolvedValue({
      status: "ok",
      data: {
        status: "needs_decisions",
        conflicts: [
          {
            source_path: sources[0],
            file_name: "map.png",
            relative_path: "images/map.png",
          },
        ],
      },
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-images-import"));
    await screen.findByTestId("content-image-import-dialog");
    fireEvent.click(screen.getByTestId("content-image-import-cancel"));

    await waitFor(() =>
      expect(screen.queryByTestId("content-image-import-dialog")).not.toBeInTheDocument()
    );
    expect(mockedCommands.contentImagesImport).toHaveBeenCalledTimes(1);
  });

  it("replaces an image's contents while keeping its filename", async () => {
    mockedCommands.selectFile.mockResolvedValue({
      status: "ok",
      data: "/incoming/replacement.png",
    });
    const updated = stateWith([
      {
        ...catalog.images[0],
        width_px: 800,
        height_px: 400,
        revision: "99",
      },
      catalog.images[1],
    ]);
    mockedCommands.contentImagesReplace.mockResolvedValue({
      status: "ok",
      data: updated,
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-image-replace-images/map.png"));

    await waitFor(() =>
      expect(mockedCommands.selectFile).toHaveBeenCalledWith(
        "contentImages.replacePickerTitle",
        [["contentImages.imageFilter", ["png", "jpg", "jpeg"]]]
      )
    );
    await waitFor(() =>
      expect(mockedCommands.contentImagesReplace).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        "/incoming/replacement.png"
      )
    );
    await waitFor(() =>
      expect(screen.getByTestId("content-image-thumbnail-images/map.png")).toHaveAttribute(
        "src",
        "file:///library/alpha/images/map.png?v=99"
      )
    );
    expect(mockedToastSuccess).toHaveBeenCalledWith("contentImages.replaced");
  });

  it("renames a used image with a warning and without editing references", async () => {
    const updated = stateWith([
      {
        ...catalog.images[0],
        relative_path: "images/atlas.png",
        path: "/library/alpha/images/atlas.png",
        syntax: "[IMAGE: images/atlas.png]",
      },
      catalog.images[1],
    ]);
    mockedCommands.contentImagesRename.mockResolvedValue({
      status: "ok",
      data: updated,
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-image-rename-images/map.png"));

    expect(await screen.findByTestId("prompt-dialog")).toHaveTextContent(
      "contentImages.renameUsedWarning"
    );
    const input = screen.getByTestId("prompt-dialog-input");
    expect(input).toHaveValue("map.png");
    fireEvent.change(input, { target: { value: "atlas.png" } });
    fireEvent.click(screen.getByTestId("prompt-dialog-submit"));

    await waitFor(() =>
      expect(mockedCommands.contentImagesRename).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        "atlas.png"
      )
    );
    expect(await screen.findByTestId("content-image-row-images/atlas.png")).toBeInTheDocument();
    expect(screen.queryByTestId("content-image-row-images/map.png")).not.toBeInTheDocument();
    expect(mockedToastSuccess).toHaveBeenCalledWith("contentImages.renamed");
  });

  it("does not show the used warning when renaming an unused image", async () => {
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-image-rename-images/vector.svg"));

    const dialog = await screen.findByTestId("prompt-dialog");
    expect(dialog).toHaveTextContent("contentImages.renameDescription");
    expect(dialog).not.toHaveTextContent("contentImages.renameUsedWarning");
  });

  it("confirms deletion of a used image with a warning and refreshes the catalog", async () => {
    const updated = stateWith([catalog.images[1]]);
    mockedCommands.contentImagesDelete.mockResolvedValue({
      status: "ok",
      data: updated,
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-image-delete-images/map.png"));
    const dialog = await screen.findByTestId("confirm-dialog");
    expect(dialog).toHaveTextContent("contentImages.deleteUsedTitle");
    expect(dialog).toHaveTextContent("contentImages.deleteUsedDescription");

    fireEvent.click(screen.getByTestId("confirm-dialog-confirm"));
    await waitFor(() =>
      expect(mockedCommands.contentImagesDelete).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png"
      )
    );
    await waitFor(() =>
      expect(screen.queryByTestId("content-image-row-images/map.png")).not.toBeInTheDocument()
    );
    expect(mockedToastSuccess).toHaveBeenCalledWith("contentImages.deleted");
  });

  it("confirms deletion of an unused image and keeps the row when deletion fails", async () => {
    mockedCommands.contentImagesDelete.mockResolvedValue({
      status: "error",
      error: "Content image problem: permission denied",
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-image-delete-images/vector.svg"));
    const dialog = await screen.findByTestId("confirm-dialog");
    expect(dialog).toHaveTextContent("contentImages.deleteTitle");
    expect(dialog).not.toHaveTextContent("contentImages.deleteUsedTitle");

    fireEvent.click(screen.getByTestId("confirm-dialog-confirm"));
    expect(await screen.findByTestId("content-images-error")).toHaveTextContent(
      "Content image problem: permission denied"
    );
    expect(screen.getByTestId("content-image-row-images/vector.svg")).toBeInTheDocument();
  });

  it("edits structured attributes and refreshes the core directive", async () => {
    const layout = {
      description: "The old city",
      width: "60%",
      height: "2in",
      anchor: "top-left" as const,
      page_break: true,
      page_container: "printable-area" as const,
      page_fill: null,
      placement: { slot: "after-dedication" as const },
    };
    const updated = stateWith([
      {
        ...catalog.images[0],
        layout,
        syntax:
          "[IMAGE: images/map.png | The old city]{width=60% height=2in anchor=top-left .page-break .printable-area}",
      },
      catalog.images[1],
    ]);
    mockedCommands.contentImagesSaveLayout.mockResolvedValue({
      status: "ok",
      data: updated,
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-image-attributes-images/map.png"));
    const dialog = await screen.findByTestId("content-image-attributes-dialog");
    expect(dialog).toHaveAttribute("data-image", "images/map.png");
    expect(dialog.className).toContain("max-h-[85vh]");
    expect(dialog.className).toContain("overflow-y-auto");
    expect(dialog).not.toHaveTextContent("Set the Google Docs directive for");
    expect(screen.getByTestId("content-image-attributes-description")).toHaveValue("");
    expect(screen.getByTestId("content-image-attributes-width")).toHaveValue("");
    expect(screen.getByTestId("content-image-attributes-height")).toHaveValue("");
    expect(screen.getByTestId("content-image-attributes-page-break")).not.toBeChecked();
    expect(screen.queryByTestId("content-image-anchor-center")).not.toBeInTheDocument();
    expect(screen.queryByTestId("content-image-placement")).not.toBeInTheDocument();

    fireEvent.change(screen.getByTestId("content-image-attributes-description"), {
      target: { value: "The old city" },
    });
    fireEvent.change(screen.getByTestId("content-image-attributes-width"), {
      target: { value: "60%" },
    });
    fireEvent.change(screen.getByTestId("content-image-attributes-height"), {
      target: { value: "2in" },
    });
    fireEvent.click(screen.getByTestId("content-image-attributes-page-break"));
    expect(screen.getByTestId("content-image-page-container")).toHaveTextContent("contentImages.attributesDialog.pageContainerFull");
    expect(screen.getByTestId("content-image-page-fill")).toHaveTextContent("contentImages.attributesDialog.pageFillCrop");
    expect(screen.queryByTestId("content-image-anchor-center")).not.toBeInTheDocument();
    await chooseOption(screen.getByTestId("content-image-page-container"), "contentImages.attributesDialog.pageContainerPrintable");
    expect(screen.getByTestId("content-image-anchor-center")).toBeChecked();
    fireEvent.click(screen.getByTestId("content-image-anchor-top-left"));
    expect(screen.getByTestId("content-image-anchor-top-left")).toBeChecked();
    expect(screen.getByTestId("content-image-placement")).toHaveTextContent("contentImages.attributesDialog.placementNone");
    await chooseOption(screen.getByTestId("content-image-placement"), "contentImages.attributesDialog.placementAfterDedication");
    expect(screen.getByTestId("content-image-placement-auto-note")).toHaveTextContent(
      "contentImages.autoPlacedNote"
    );
    fireEvent.click(screen.getByTestId("content-image-attributes-save"));

    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        layout
      )
    );
    await waitFor(() =>
      expect(screen.queryByTestId("content-image-attributes-dialog")).not.toBeInTheDocument()
    );
    expect(screen.getByTestId("content-image-syntax-images/map.png")).toHaveTextContent(
      "[IMAGE: images/map.png | The old city]{width=60% height=2in anchor=top-left .page-break .printable-area}"
    );
    expect(screen.getByTestId("content-image-auto-placed-images/map.png")).toHaveTextContent(
      "contentImages.autoPlacedNote"
    );
    expect(screen.getByTestId("content-image-usage-images/map.png")).toHaveTextContent(
      "contentImages.autoPlaced"
    );
    expect(mockedToastSuccess).toHaveBeenCalledWith("contentImages.attributesDialog.saved");
  });

  it("saves a before-chapter placement selected from actual chapter names", async () => {
    const layout = {
      description: null,
      width: null,
      height: null,
      anchor: null,
      page_break: true,
      page_container: "full-page" as const,
      page_fill: null,
      placement: { slot: "before-chapter" as const, chapter: 2, title: "Chapter One" },
    };
    mockedCommands.contentImagesSaveLayout.mockResolvedValue({
      status: "ok",
      data: stateWith([
        { ...catalog.images[0], layout, syntax: "[IMAGE: images/map.png]{.page-break .full-page}" },
        catalog.images[1],
      ]),
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-image-attributes-images/map.png"));
    await screen.findByTestId("content-image-attributes-dialog");
    fireEvent.click(screen.getByTestId("content-image-attributes-page-break"));
    await chooseOption(screen.getByTestId("content-image-placement"), "contentImages.attributesDialog.placementBeforeChapter");

    const chapterSelect = screen.getByTestId("content-image-placement-chapter");
    expect(chapterSelect).toHaveTextContent("1. Prologue");
    await userEvent.click(chapterSelect);
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "1. Prologue",
      "2. Chapter One",
    ]);
    await userEvent.keyboard("{Escape}");
    await chooseOption(chapterSelect, "2. Chapter One");
    expect(chapterSelect).toHaveTextContent("2. Chapter One");
    expect(screen.getByTestId("content-image-placement-auto-note")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("content-image-attributes-save"));

    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        {
          description: "",
          width: "",
          height: "",
          anchor: "center",
          page_break: true,
          page_container: "full-page",
          page_fill: "crop",
          placement: { slot: "before-chapter", chapter: 2, title: "Chapter One" },
        }
      )
    );
    expect(await screen.findByTestId("content-image-auto-placed-images/map.png")).toHaveTextContent(
      "contentImages.autoPlacedNote"
    );
  });

  it("clears a page placement when Alone on a page is unchecked", async () => {
    const storedLayout = {
      description: null,
      width: null,
      height: null,
      anchor: null,
      page_break: true,
      page_container: "printable-area" as const,
      page_fill: null,
      placement: { slot: "after-dedication" as const },
    };
    mockedCommands.contentImagesState.mockResolvedValue({
      status: "ok",
      data: stateWith([
        { ...catalog.images[0], layout: storedLayout },
        catalog.images[1],
      ]),
    });
    mockedCommands.contentImagesSaveLayout.mockResolvedValue({
      status: "ok",
      data: catalog,
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-image-attributes-images/map.png"));
    await screen.findByTestId("content-image-attributes-dialog");
    expect(screen.getByTestId("content-image-placement")).toHaveTextContent("contentImages.attributesDialog.placementAfterDedication");
    fireEvent.click(screen.getByTestId("content-image-attributes-page-break"));
    expect(screen.queryByTestId("content-image-placement")).not.toBeInTheDocument();
    fireEvent.click(screen.getByTestId("content-image-attributes-page-break"));
    expect(screen.getByTestId("content-image-placement")).toHaveTextContent("contentImages.attributesDialog.placementNone");
    fireEvent.click(screen.getByTestId("content-image-attributes-page-break"));
    fireEvent.click(screen.getByTestId("content-image-attributes-save"));

    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        {
          description: "",
          width: "",
          height: "",
          anchor: "center",
          page_break: false,
          page_container: "full-page",
          page_fill: null,
          placement: null,
        }
      )
    );
  });

  it("prefills stored attributes and sends cleared choices to core", async () => {
    const storedLayout = {
      description: "The old city",
      width: "60%",
      height: "2in",
      anchor: "top-left" as const,
      page_break: true,
      page_container: "printable-area" as const,
      page_fill: null,
      placement: null,
    };
    mockedCommands.contentImagesState.mockResolvedValue({
      status: "ok",
      data: stateWith([
        {
          ...catalog.images[0],
          layout: storedLayout,
          syntax:
            "[IMAGE: images/map.png | The old city]{width=60% height=2in anchor=top-left .page-break}",
        },
        catalog.images[1],
      ]),
    });
    mockedCommands.contentImagesSaveLayout.mockResolvedValue({
      status: "ok",
      data: catalog,
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-image-attributes-images/map.png"));
    await screen.findByTestId("content-image-attributes-dialog");
    expect(screen.getByTestId("content-image-attributes-description")).toHaveValue(
      "The old city"
    );
    expect(screen.getByTestId("content-image-attributes-width")).toHaveValue("60%");
    expect(screen.getByTestId("content-image-attributes-height")).toHaveValue("2in");
    expect(screen.getByTestId("content-image-attributes-page-break")).toBeChecked();
    expect(screen.getByTestId("content-image-anchor-top-left")).toBeChecked();

    fireEvent.change(screen.getByTestId("content-image-attributes-description"), {
      target: { value: "" },
    });
    fireEvent.change(screen.getByTestId("content-image-attributes-width"), {
      target: { value: "" },
    });
    fireEvent.change(screen.getByTestId("content-image-attributes-height"), {
      target: { value: "" },
    });
    fireEvent.click(screen.getByTestId("content-image-attributes-page-break"));
    expect(screen.queryByTestId("content-image-anchor-top-left")).not.toBeInTheDocument();
    fireEvent.click(screen.getByTestId("content-image-attributes-page-break"));
    expect(screen.getByTestId("content-image-page-container")).toHaveTextContent("contentImages.attributesDialog.pageContainerFull");
    expect(screen.queryByTestId("content-image-anchor-center")).not.toBeInTheDocument();
    expect(screen.getByTestId("content-image-page-fill")).toHaveTextContent("contentImages.attributesDialog.pageFillCrop");
    fireEvent.click(screen.getByTestId("content-image-attributes-page-break"));
    fireEvent.click(screen.getByTestId("content-image-attributes-save"));

    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        {
          description: "",
          width: "",
          height: "",
          anchor: "center",
          page_break: false,
          page_container: "full-page",
          page_fill: null,
          placement: null,
        }
      )
    );
    await waitFor(() =>
      expect(screen.queryByTestId("content-image-attributes-dialog")).not.toBeInTheDocument()
    );
    expect(screen.getByTestId("content-image-syntax-images/map.png")).toHaveTextContent(
      "[IMAGE: images/map.png]"
    );
  });

  it("defaults the page container to full physical page with crop and switches to the printable anchor grid", async () => {
    const layout = {
      description: null,
      width: null,
      height: null,
      anchor: null,
      page_break: true,
      page_container: "full-page" as const,
      page_fill: null,
      placement: null,
    };
    mockedCommands.contentImagesSaveLayout.mockResolvedValue({
      status: "ok",
      data: stateWith([
        { ...catalog.images[0], layout, syntax: "[IMAGE: images/map.png]{.page-break .full-page}" },
        catalog.images[1],
      ]),
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-image-attributes-images/map.png"));
    await screen.findByTestId("content-image-attributes-dialog");
    expect(screen.queryByTestId("content-image-page-container")).not.toBeInTheDocument();
    fireEvent.click(screen.getByTestId("content-image-attributes-page-break"));
    expect(screen.getByTestId("content-image-page-container")).toHaveTextContent("contentImages.attributesDialog.pageContainerFull");
    expect(screen.queryByTestId("content-image-anchor-center")).not.toBeInTheDocument();
    const fill = screen.getByTestId("content-image-page-fill");
    expect(fill).toHaveTextContent("contentImages.attributesDialog.pageFillCrop");
    await userEvent.click(fill);
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "contentImages.attributesDialog.pageFillCrop",
      "contentImages.attributesDialog.pageFillFit",
    ]);
    await userEvent.keyboard("{Escape}");
    expect(screen.getByTestId("content-image-attributes-dialog")).toHaveTextContent(
      "contentImages.attributesDialog.fullPageHint"
    );

    await chooseOption(screen.getByTestId("content-image-page-container"), "contentImages.attributesDialog.pageContainerPrintable");
    expect(screen.getByTestId("content-image-page-container")).toHaveTextContent("contentImages.attributesDialog.pageContainerPrintable");
    expect(screen.getByTestId("content-image-anchor-center")).toBeChecked();
    expect(screen.queryByTestId("content-image-page-fill")).not.toBeInTheDocument();
    fireEvent.click(screen.getByTestId("content-image-anchor-top-left"));
    expect(screen.getByTestId("content-image-anchor-top-left")).toBeChecked();

    await chooseOption(screen.getByTestId("content-image-page-container"), "contentImages.attributesDialog.pageContainerFull");
    expect(screen.queryByTestId("content-image-anchor-top-left")).not.toBeInTheDocument();
    expect(screen.getByTestId("content-image-page-fill")).toHaveTextContent("contentImages.attributesDialog.pageFillCrop");
    fireEvent.click(screen.getByTestId("content-image-attributes-save"));

    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        {
          description: "",
          width: "",
          height: "",
          anchor: "center",
          page_break: true,
          page_container: "full-page",
          page_fill: "crop",
          placement: null,
        }
      )
    );
    await waitFor(() =>
      expect(screen.queryByTestId("content-image-attributes-dialog")).not.toBeInTheDocument()
    );
  });

  it("submits fit and resets full-page choices when Alone on a page is cleared", async () => {
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-image-attributes-images/map.png"));
    await screen.findByTestId("content-image-attributes-dialog");
    fireEvent.click(screen.getByTestId("content-image-attributes-page-break"));
    expect(screen.getByTestId("content-image-page-container")).toHaveTextContent("contentImages.attributesDialog.pageContainerFull");
    await chooseOption(screen.getByTestId("content-image-page-fill"), "contentImages.attributesDialog.pageFillFit");
    fireEvent.click(screen.getByTestId("content-image-attributes-page-break"));
    expect(screen.queryByTestId("content-image-page-container")).not.toBeInTheDocument();
    fireEvent.click(screen.getByTestId("content-image-attributes-page-break"));
    expect(screen.getByTestId("content-image-page-container")).toHaveTextContent("contentImages.attributesDialog.pageContainerFull");
    expect(screen.queryByTestId("content-image-anchor-center")).not.toBeInTheDocument();
    expect(screen.getByTestId("content-image-page-fill")).toHaveTextContent("contentImages.attributesDialog.pageFillCrop");
    await chooseOption(screen.getByTestId("content-image-page-fill"), "contentImages.attributesDialog.pageFillFit");
    fireEvent.click(screen.getByTestId("content-image-attributes-save"));

    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        {
          description: "",
          width: "",
          height: "",
          anchor: "center",
          page_break: true,
          page_container: "full-page",
          page_fill: "fit",
          placement: null,
        }
      )
    );
  });

  it("keeps the attributes dialog open with the core error and can cancel", async () => {
    const error = "Invalid content image width 'wide'";
    mockedCommands.contentImagesSaveLayout.mockResolvedValue({
      status: "error",
      error,
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-image-attributes-images/map.png"));
    await screen.findByTestId("content-image-attributes-dialog");
    fireEvent.change(screen.getByTestId("content-image-attributes-width"), {
      target: { value: "wide" },
    });
    fireEvent.click(screen.getByTestId("content-image-attributes-page-break"));
    await chooseOption(screen.getByTestId("content-image-page-container"), "contentImages.attributesDialog.pageContainerPrintable");
    fireEvent.click(screen.getByTestId("content-image-anchor-bottom-right"));
    fireEvent.click(screen.getByTestId("content-image-attributes-save"));

    expect(await screen.findByTestId("content-image-attributes-error")).toHaveTextContent(error);
    expect(screen.getByTestId("content-image-attributes-dialog")).toBeInTheDocument();
    expect(screen.getByTestId("content-image-attributes-width")).toHaveValue("wide");
    expect(screen.getByTestId("content-image-anchor-bottom-right")).toBeChecked();
    expect(screen.getByTestId("content-image-syntax-images/map.png")).toHaveTextContent(
      "[IMAGE: images/map.png]"
    );

    fireEvent.click(screen.getByTestId("content-image-attributes-cancel"));
    await waitFor(() =>
      expect(screen.queryByTestId("content-image-attributes-dialog")).not.toBeInTheDocument()
    );
    expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledTimes(1);
  });
});
