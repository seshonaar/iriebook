//! Independent acceptance for the Content images tab catalog, shared active
//! book synchronization, read-only actions, preview/clipboard behavior, and
//! state handling through the real shared application context.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { chooseOption } from "../test/select";
import type { ReactNode } from "react";
import { toast } from "sonner";
import {
  commands,
  type BookInfo,
  type ContentImageLayoutSettings,
  type ContentImageRow,
  type ContentImagesState,
} from "../bindings";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { setLibraryView, setViewedBook } from "../contexts/actions";
import { ContentImagesTab } from "./ContentImagesTab";

const emptyLayout: ContentImageLayoutSettings = {
  description: null,
  width: null,
  height: null,
  anchor: null,
  page_break: false,
  page_container: "full-page" as const,
  page_fill: null,
  placement: null,
};

vi.mock("sonner", () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
    loading: vi.fn(),
    dismiss: vi.fn(),
  },
}));

const mockedCommands = vi.mocked(commands);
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
  {
    path: "/library/beta/translations/english/manuscript.md",
    display_name: "Beta — English",
    selected: false,
    cover_image_path: null,
    metadata: null,
    google_docs_sync_info: null,
    git_changed_files: [],
  },
  {
    path: "/library/gamma/book.md",
    display_name: "Gamma",
    selected: false,
    cover_image_path: null,
    metadata: null,
    google_docs_sync_info: null,
    git_changed_files: [],
  },
];

function row(
  relative: string,
  path: string,
  width: number,
  height: number,
  byteSize: number,
  revision: string,
  used: boolean,
  syntax: string
): ContentImageRow {
  return {
    relative_path: relative,
    path,
    width_px: width,
    height_px: height,
    byte_size: byteSize,
    revision,
    used,
    layout: emptyLayout,
    syntax,
  };
}

function catalog(images: ContentImageRow[]): ContentImagesState {
  return { images, chapters: [], has_dedication: false };
}

function alphaCatalog(): ContentImagesState {
  return catalog([
    row(
      "images/map.png",
      "/library/alpha/images/map.png",
      640,
      320,
      2048,
      "42",
      true,
      "[IMAGE: images/core-sentinel-map.png]"
    ),
    row(
      "images/vector.svg",
      "/library/alpha/images/vector.svg",
      0,
      0,
      512,
      "7",
      false,
      "[IMAGE: images/vector.svg]"
    ),
    row(
      "images/nested/large.tiff",
      "/library/alpha/images/nested/large.tiff",
      1200,
      800,
      1572864,
      "99",
      false,
      "[IMAGE: images/nested/large.tiff]"
    ),
  ]);
}

function oneRow(book: string): ContentImagesState {
  const relative = `images/${book}.png`;
  return catalog([
    row(
      relative,
      `/library/${book}/${relative}`,
      12,
      8,
      64,
      "5",
      false,
      `[IMAGE: ${relative}]`
    ),
  ]);
}

let latestContext!: ReturnType<typeof useAppContext>;

function ContextProbe({ children }: { children: ReactNode }) {
  latestContext = useAppContext();
  return <>{children}</>;
}

function renderTab() {
  const view = render(
    <AppProvider>
      <ContextProbe>
        <ContentImagesTab />
      </ContextProbe>
    </AppProvider>
  );
  return { view, context: () => latestContext };
}

async function seedLibrary(
  context: () => ReturnType<typeof useAppContext>,
  viewedBookIndex: number | null,
  bookList = books
) {
  await act(async () => {
    await context().dispatch(
      setLibraryView(bookList.length > 0 ? "/library" : null, bookList, viewedBookIndex)
    );
  });
}

function ok(data: ContentImagesState) {
  return { status: "ok" as const, data };
}

describe("Content images tab acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockedCommands.contentImagesState.mockReset();
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: vi.fn().mockResolvedValue(undefined) },
      configurable: true,
    });
  });

  afterEach(cleanup);

  it("renders catalog rows from core strings with facts, preview, and clipboard success/failure", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(ok(alphaCatalog()));
    const { context } = renderTab();
    await seedLibrary(context, 0);

    expect(await screen.findByTestId("content-images-list")).toBeInTheDocument();
    expect(mockedCommands.contentImagesState).toHaveBeenCalledWith(
      "/library/alpha/manuscript.md"
    );
    expect(context().state.viewedBookIndex).toBe(0);

    const picker = screen.getByRole("combobox", {
      name: "contentImages.book.label",
    });
    expect(picker).toHaveTextContent("Alpha");
    await userEvent.click(picker);
    expect(
      screen.getAllByRole("option").map((option) => option.textContent)
    ).toEqual([
      "contentImages.book.choose",
      "Alpha",
      "Beta — English",
      "Gamma",
    ]);
    await userEvent.keyboard("{Escape}");

    const mapRow = screen.getByTestId("content-image-row-images/map.png");
    expect(mapRow).toHaveAttribute("data-used", "true");
    expect(
      screen.getByTestId("content-image-usage-images/map.png")
    ).toHaveTextContent("contentImages.used");
    expect(
      screen.getByTestId("content-image-facts-images/map.png")
    ).toHaveTextContent("640 × 320 · 2 KB");
    expect(
      screen.getByTestId("content-image-syntax-images/map.png")
    ).toHaveTextContent("[IMAGE: images/core-sentinel-map.png]");
    const thumbnail = screen.getByTestId(
      "content-image-thumbnail-images/map.png"
    );
    expect(thumbnail).toHaveAttribute(
      "src",
      "file:///library/alpha/images/map.png?v=42"
    );
    expect(thumbnail).toHaveAttribute("loading", "lazy");

    const previewButton = screen.getByTestId(
      "content-image-preview-images/map.png"
    );
    const copyButton = screen.getByTestId(
      "content-image-copy-images/map.png"
    );
    const attributesButton = screen.getByTestId(
      "content-image-attributes-images/map.png"
    );
    const renameButton = screen.getByTestId(
      "content-image-rename-images/map.png"
    );
    const replaceButton = screen.getByTestId(
      "content-image-replace-images/map.png"
    );
    const deleteButton = screen.getByTestId(
      "content-image-delete-images/map.png"
    );
    expect(previewButton).toHaveAccessibleName("contentImages.preview");
    expect(copyButton).toHaveAccessibleName("contentImages.copyLabel");
    expect(copyButton).toHaveAttribute("title", "contentImages.copy");
    expect(attributesButton).toHaveAccessibleName("contentImages.attributesLabel");
    expect(renameButton).toHaveAccessibleName("contentImages.renameLabel");
    expect(replaceButton).toHaveAccessibleName("contentImages.replaceLabel");
    expect(deleteButton).toHaveAccessibleName("contentImages.deleteLabel");
    expect(within(mapRow).getAllByRole("button")).toEqual([
      previewButton,
      copyButton,
      attributesButton,
      renameButton,
      replaceButton,
      deleteButton,
    ]);

    const vectorRow = screen.getByTestId(
      "content-image-row-images/vector.svg"
    );
    expect(vectorRow).toHaveAttribute("data-used", "false");
    expect(
      screen.getByTestId("content-image-usage-images/vector.svg")
    ).toHaveTextContent("contentImages.unused");
    expect(
      screen.getByTestId("content-image-facts-images/vector.svg")
    ).toHaveTextContent("contentImages.unreadable · 512 B");
    expect(
      screen.getByTestId("content-image-facts-images/nested/large.tiff")
    ).toHaveTextContent("1200 × 800 · 1.5 MB");

    const writeText = vi.mocked(navigator.clipboard.writeText);
    fireEvent.click(copyButton);
    await waitFor(() =>
      expect(writeText).toHaveBeenCalledWith(
        "[IMAGE: images/core-sentinel-map.png]"
      )
    );
    expect(mockedToastSuccess).toHaveBeenCalledWith("contentImages.copied");

    writeText.mockRejectedValueOnce(new Error("clipboard denied"));
    fireEvent.click(
      screen.getByTestId("content-image-copy-images/vector.svg")
    );
    await waitFor(() =>
      expect(writeText).toHaveBeenCalledWith("[IMAGE: images/vector.svg]")
    );
    await waitFor(() =>
      expect(mockedToastError).toHaveBeenCalledWith(
        "contentImages.copyFailed",
        { description: "Error: clipboard denied" }
      )
    );

    fireEvent.click(previewButton);
    expect(
      await screen.findByTestId("image-preview-viewport")
    ).toBeInTheDocument();
    const previewImage = screen.getByAltText("contentImages.previewAlt");
    expect(previewImage).toHaveAttribute(
      "src",
      "file:///library/alpha/images/map.png?v=42"
    );
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    await waitFor(() =>
      expect(
        screen.queryByTestId("image-preview-viewport")
      ).not.toBeInTheDocument()
    );
  });

  it("writes the shared active book from the selector and reloads from main-list changes", async () => {
    mockedCommands.contentImagesState.mockImplementation((path) =>
      Promise.resolve(
        ok(oneRow(path.includes("/beta/") ? "beta" : path.includes("/gamma/") ? "gamma" : "alpha"))
      )
    );
    const { context } = renderTab();
    await seedLibrary(context, 0);
    await screen.findByTestId("content-image-row-images/alpha.png");
    const picker = screen.getByRole("combobox", {
      name: "contentImages.book.label",
    });
    expect(picker).toHaveTextContent("Alpha");

    await chooseOption(picker, "Gamma");
    await waitFor(() =>
      expect(context().state.viewedBookIndex).toBe(2)
    );
    await waitFor(() =>
      expect(
        screen.getByTestId("content-image-row-images/gamma.png")
      ).toBeInTheDocument()
    );
    expect(mockedCommands.contentImagesState).toHaveBeenCalledWith(
      "/library/gamma/book.md"
    );
    expect(
      screen.queryByTestId("content-image-row-images/alpha.png")
    ).not.toBeInTheDocument();

    // A main-list active-book change through the same shared state reloads tab.
    await act(async () => {
      await context().dispatch(setViewedBook(1));
    });
    await waitFor(() =>
      expect(
        screen.getByTestId("content-image-row-images/beta.png")
      ).toBeInTheDocument()
    );
    expect(context().state.viewedBookIndex).toBe(1);
    expect(mockedCommands.contentImagesState).toHaveBeenCalledWith(
      "/library/beta/translations/english/manuscript.md"
    );
    expect(
      screen.queryByTestId("content-image-row-images/gamma.png")
    ).not.toBeInTheDocument();

    const callsBeforeClear = mockedCommands.contentImagesState.mock.calls.length;
    await chooseOption(
      screen.getByRole("combobox", { name: "contentImages.book.label" }),
      "contentImages.book.choose"
    );
    await waitFor(() => expect(context().state.viewedBookIndex).toBeNull());
    expect(screen.getByTestId("content-images-empty")).toHaveTextContent(
      "contentImages.emptyChooseBook"
    );
    expect(mockedCommands.contentImagesState).toHaveBeenCalledTimes(
      callsBeforeClear
    );
    expect(
      screen.getByRole("combobox", { name: "contentImages.book.label" })
    ).toHaveTextContent("contentImages.book.choose");
  });

  it("shows loading while reading and the empty catalog state after an empty result", async () => {
    let resolveCatalog!: (value: ReturnType<typeof ok>) => void;
    mockedCommands.contentImagesState.mockReturnValueOnce(
      new Promise((resolve) => {
        resolveCatalog = resolve;
      })
    );
    const { context } = renderTab();
    await seedLibrary(context, 0);

    expect(
      await screen.findByTestId("content-images-loading")
    ).toHaveTextContent("contentImages.loading");
    resolveCatalog(ok(catalog([])));
    expect(
      await screen.findByTestId("content-images-empty")
    ).toHaveTextContent("contentImages.empty");
    expect(
      screen.queryByTestId("content-images-loading")
    ).not.toBeInTheDocument();
    expect(screen.queryByTestId("content-images-list")).not.toBeInTheDocument();
  });

  it("prompts for no library and no active book without reading any book files", async () => {
    const { context } = renderTab();

    expect(screen.getByTestId("content-images-empty")).toHaveTextContent(
      "contentImages.emptyNoBooks"
    );
    const noBooksPicker = screen.getByRole("combobox", {
      name: "contentImages.book.label",
    });
    expect(noBooksPicker).toBeDisabled();
    expect(noBooksPicker).toHaveTextContent("contentImages.book.noBooks");
    expect(mockedCommands.contentImagesState).not.toHaveBeenCalled();

    await seedLibrary(context, null);
    await waitFor(() =>
      expect(screen.getByTestId("content-images-empty")).toHaveTextContent(
        "contentImages.emptyChooseBook"
      )
    );
    const choosePicker = screen.getByRole("combobox", {
      name: "contentImages.book.label",
    });
    expect(choosePicker).toBeEnabled();
    expect(choosePicker).toHaveTextContent("contentImages.book.choose");
    await userEvent.click(choosePicker);
    expect(
      screen.getAllByRole("option").map((option) => option.textContent)
    ).toEqual([
      "contentImages.book.choose",
      "Alpha",
      "Beta — English",
      "Gamma",
    ]);
    await userEvent.keyboard("{Escape}");
    expect(mockedCommands.contentImagesState).not.toHaveBeenCalled();
  });

  it("surfaces a storage error and recovers when another book is selected", async () => {
    mockedCommands.contentImagesState.mockImplementation((path) =>
      Promise.resolve(
        path.includes("/alpha/")
          ? { status: "error" as const, error: "images path is not a directory" }
          : ok(oneRow("beta"))
      )
    );
    const { context } = renderTab();
    await seedLibrary(context, 0);

    const error = await screen.findByTestId("content-images-error");
    expect(error).toHaveTextContent("images path is not a directory");
    expect(error).toHaveAttribute("role", "alert");
    expect(screen.queryByTestId("content-images-empty")).not.toBeInTheDocument();
    expect(screen.queryByTestId("content-images-list")).not.toBeInTheDocument();

    await chooseOption(
      screen.getByRole("combobox", { name: "contentImages.book.label" }),
      "Beta — English"
    );
    await waitFor(() =>
      expect(
        screen.getByTestId("content-image-row-images/beta.png")
      ).toBeInTheDocument()
    );
    expect(screen.queryByTestId("content-images-error")).not.toBeInTheDocument();
  });

  it("ignores a stale catalog response for the previously active book", async () => {
    let resolveAlpha!: (value: ReturnType<typeof ok>) => void;
    mockedCommands.contentImagesState.mockImplementation((path) => {
      if (path.includes("/alpha/")) {
        return new Promise((resolve) => {
          resolveAlpha = resolve;
        });
      }
      return Promise.resolve(ok(oneRow("beta")));
    });
    const { context } = renderTab();
    await seedLibrary(context, 0);
    await waitFor(() =>
      expect(mockedCommands.contentImagesState).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md"
      )
    );

    await act(async () => {
      await context().dispatch(setViewedBook(1));
    });
    await waitFor(() =>
      expect(
        screen.getByTestId("content-image-row-images/beta.png")
      ).toBeInTheDocument()
    );
    resolveAlpha(ok(oneRow("alpha")));
    await act(async () => {
      await Promise.resolve();
    });
    expect(
      screen.getByTestId("content-image-row-images/beta.png")
    ).toBeInTheDocument();
    expect(
      screen.queryByTestId("content-image-row-images/alpha.png")
    ).not.toBeInTheDocument();
    expect(context().state.viewedBookIndex).toBe(1);
  });
});
