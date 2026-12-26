import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { toast } from "sonner";
import type { BookInfo } from "../bindings";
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

const catalog = {
  images: [
    {
      relative_path: "images/map.png",
      path: "/library/alpha/images/map.png",
      width_px: 640,
      height_px: 320,
      byte_size: 2048,
      revision: "42",
      used: true,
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
      syntax: "[IMAGE: images/vector.svg]",
    },
  ],
};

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
    vi.clearAllMocks();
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
    expect(picker).toHaveValue("0");
    expect(within(picker).getAllByRole("option").map((option) => option.textContent)).toEqual([
      "contentImages.book.choose",
      "Alpha",
      "Beta",
    ]);
  });

  it("syncs the book selector with the shared active book", async () => {
    const { dispatch } = renderTab();
    await screen.findByTestId("content-images-list");

    const picker = screen.getByRole("combobox", { name: "contentImages.book.label" });
    fireEvent.change(picker, { target: { value: "1" } });
    expect(dispatch).toHaveBeenCalledWith({ type: "SET_VIEWED_BOOK", payload: 1 });

    fireEvent.change(picker, { target: { value: "" } });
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
      data: { images: [] },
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
    expect(screen.getByRole("combobox", { name: "contentImages.book.label" })).toHaveValue("");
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
});
