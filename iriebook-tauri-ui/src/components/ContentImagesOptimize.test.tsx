import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { toast } from "sonner";
import type { BookInfo, ContentImageRow, ContentImagesState } from "../bindings";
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
const mockedToastError = vi.mocked(toast.error);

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
];

const layout = {
  description: null,
  width: null,
  height: null,
  anchor: null,
  page_break: false,
  page_container: "full-page" as const,
  page_fill: null,
  placement: null,
};

function row(relativePath: string, byteSize: number): ContentImageRow {
  return {
    relative_path: relativePath,
    path: `/library/alpha/${relativePath}`,
    width_px: 640,
    height_px: 480,
    byte_size: byteSize,
    revision: "1",
    used: true,
    layout,
    syntax: `[IMAGE: ${relativePath}]`,
  };
}

function stateWith(images: ContentImageRow[]): ContentImagesState {
  return { images, chapters: [], has_dedication: false };
}

function contextState(): AppState {
  return { books, viewedBookIndex: 0 } as AppState;
}

function renderTab() {
  mockedUseAppContext.mockReturnValue({
    state: contextState(),
    dispatch: vi.fn(),
  });
  return render(<ContentImagesTab />);
}

describe("ContentImagesTab optimize images", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mockedCommands.contentImagesState.mockResolvedValue({
      status: "ok",
      data: stateWith([row("images/map.png", 3_000_000)]),
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("requires confirmation, then applies optimized state and reports size reduction", async () => {
    mockedCommands.contentImagesOptimize.mockResolvedValue({
      status: "ok",
      data: {
        state: stateWith([row("images/map.jpg", 300_000)]),
        optimized: 1,
        bytes_before: 3_000_000,
        bytes_after: 300_000,
      },
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-images-optimize"));
    const dialog = await screen.findByTestId("confirm-dialog");
    expect(dialog).toHaveTextContent("contentImages.optimizeTitle");
    expect(dialog).toHaveTextContent("contentImages.optimizeDescription");
    expect(mockedCommands.contentImagesOptimize).not.toHaveBeenCalled();

    fireEvent.click(screen.getByTestId("confirm-dialog-confirm"));

    await waitFor(() =>
      expect(mockedCommands.contentImagesOptimize).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md"
      )
    );
    await screen.findByTestId("content-image-row-images/map.jpg");
    expect(
      screen.queryByTestId("content-image-row-images/map.png")
    ).not.toBeInTheDocument();
    expect(mockedToastSuccess).toHaveBeenCalledWith("contentImages.optimized");
  });

  it("cancelling the confirmation sends no optimize request", async () => {
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-images-optimize"));
    await screen.findByTestId("confirm-dialog");
    fireEvent.click(screen.getByTestId("confirm-dialog-cancel"));

    await waitFor(() =>
      expect(screen.queryByTestId("confirm-dialog")).not.toBeInTheDocument()
    );
    expect(mockedCommands.contentImagesOptimize).not.toHaveBeenCalled();
  });

  it("reports when every image is already optimized", async () => {
    const initial = stateWith([
      { ...row("images/map.jpg", 300_000), layout, syntax: "[IMAGE: images/map.jpg]" },
    ]);
    mockedCommands.contentImagesState.mockResolvedValue({
      status: "ok",
      data: initial,
    });
    mockedCommands.contentImagesOptimize.mockResolvedValue({
      status: "ok",
      data: {
        state: initial,
        optimized: 0,
        bytes_before: 300_000,
        bytes_after: 300_000,
      },
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-images-optimize"));
    await screen.findByTestId("confirm-dialog");
    fireEvent.click(screen.getByTestId("confirm-dialog-confirm"));

    await waitFor(() =>
      expect(mockedToastSuccess).toHaveBeenCalledWith("contentImages.optimizedNone")
    );
  });

  it("shows an error and keeps the existing rows when optimization fails", async () => {
    mockedCommands.contentImagesOptimize.mockResolvedValue({
      status: "error",
      error: "disk full",
    });
    renderTab();
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-images-optimize"));
    await screen.findByTestId("confirm-dialog");
    fireEvent.click(screen.getByTestId("confirm-dialog-confirm"));

    expect(await screen.findByTestId("content-images-error")).toHaveTextContent(
      "disk full"
    );
    expect(mockedToastError).toHaveBeenCalledWith("disk full");
    expect(
      screen.getByTestId("content-image-row-images/map.png")
    ).toBeInTheDocument();
  });

  it("disables optimization when the catalog has no images", async () => {
    mockedCommands.contentImagesState.mockResolvedValue({
      status: "ok",
      data: stateWith([]),
    });
    renderTab();
    await screen.findByTestId("content-images-empty");
    expect(screen.getByTestId("content-images-optimize")).toBeDisabled();
  });
});
