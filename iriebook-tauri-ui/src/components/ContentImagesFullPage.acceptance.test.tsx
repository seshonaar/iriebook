//! Independent acceptance for full-physical-page content-image dialog policy
//! through the real shared application context.
//!
//! Covers Page container visibility only with Alone on a page, the printable
//! area default with anchor grid, full physical page hiding the anchor grid
//! and clearing its selection, Page fill only for full physical page with crop
//! default, explicit crop/fit values sent to core without syntax assembly,
//! stored full-page crop prefill, and unchecking Alone on a page resetting
//! container/fill/anchor before save.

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
import { setLibraryView } from "../contexts/actions";
import { ContentImagesTab } from "./ContentImagesTab";

vi.mock("sonner", () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
    loading: vi.fn(),
    dismiss: vi.fn(),
  },
}));

const mockedCommands = vi.mocked(commands);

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

function row(overrides: Partial<ContentImageRow> = {}): ContentImageRow {
  return {
    relative_path: "images/plate.png",
    path: "/library/alpha/images/plate.png",
    width_px: 640,
    height_px: 320,
    byte_size: 2048,
    revision: "42",
    used: true,
    layout: emptyLayout,
    syntax: "[CORE-ORIGINAL]",
    ...overrides,
  };
}

function catalog(image: ContentImageRow): ContentImagesState {
  return { images: [image], chapters: [], has_dedication: false };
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

async function seedLibrary(context: () => ReturnType<typeof useAppContext>) {
  await act(async () => {
    await context().dispatch(setLibraryView("/library", books, 0));
  });
}

function ok<T>(data: T) {
  return { status: "ok" as const, data };
}

async function openAttributes() {
  await screen.findByTestId("content-images-list");
  fireEvent.click(
    screen.getByTestId("content-image-attributes-images/plate.png")
  );
  return screen.findByTestId("content-image-attributes-dialog");
}

describe("Content images full physical page acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    for (const command of [
      mockedCommands.contentImagesState,
      mockedCommands.contentImagesSaveLayout,
      mockedCommands.contentImagesRename,
      mockedCommands.contentImagesDelete,
      mockedCommands.contentImagesReplace,
      mockedCommands.contentImagesImport,
      mockedCommands.selectFile,
      mockedCommands.selectFiles,
    ]) {
      command.mockReset();
    }
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: vi.fn().mockResolvedValue(undefined) },
      configurable: true,
    });
  });

  afterEach(cleanup);

  it("defaults page break to full physical page with crop fill and scrollable dialog, and switches explicitly to printable and back", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(catalog(row({ syntax: "[CORE-ORIGINAL]" })))
    );
    const sentinel =
      "[CORE-SENTINEL-FULL-PAGE weird-order]{.full-page-fit .full-page .page-break}";
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      ok(
        catalog(
          row({
            layout: {
              description: null,
              width: null,
              height: null,
              anchor: null,
              page_break: true,
              page_container: "full-page" as const,
              page_fill: "fit",
              placement: null,
            },
            syntax: sentinel,
          })
        )
      )
    );
    const { context } = renderTab();
    await seedLibrary(context);
    const dialog = await openAttributes();

    expect(dialog).toHaveClass("max-h-[85vh]", "overflow-y-auto");
    expect(
      within(dialog).queryByTestId("content-image-page-container")
    ).not.toBeInTheDocument();
    expect(
      within(dialog).queryByTestId("content-image-page-fill")
    ).not.toBeInTheDocument();
    expect(within(dialog).queryAllByRole("radio")).toHaveLength(0);

    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-page-break")
    );
    expect(within(dialog).getByTestId("content-image-page-container")).toHaveTextContent("contentImages.attributesDialog.pageContainerFull");
    expect(within(dialog).getByTestId("content-image-page-fill")).toHaveTextContent("contentImages.attributesDialog.pageFillCrop");
    expect(within(dialog).queryAllByRole("radio")).toHaveLength(0);
    expect(dialog).toHaveTextContent(
      "contentImages.attributesDialog.pageContainerLabel"
    );
    expect(dialog).toHaveTextContent(
      "contentImages.attributesDialog.pageContainerHint"
    );
    expect(dialog).toHaveTextContent(
      "contentImages.attributesDialog.pageFillLabel"
    );
    expect(dialog).toHaveTextContent(
      "contentImages.attributesDialog.fullPageHint"
    );

    await chooseOption(within(dialog).getByTestId("content-image-page-container"), "contentImages.attributesDialog.pageContainerPrintable");
    expect(within(dialog).getAllByRole("radio")).toHaveLength(9);
    expect(
      within(dialog).getByTestId("content-image-anchor-center")
    ).toBeChecked();
    expect(
      within(dialog).queryByTestId("content-image-page-fill")
    ).not.toBeInTheDocument();
    fireEvent.click(
      within(dialog).getByTestId("content-image-anchor-bottom-right")
    );
    expect(
      within(dialog).getByTestId("content-image-anchor-bottom-right")
    ).toBeChecked();

    await chooseOption(within(dialog).getByTestId("content-image-page-container"), "contentImages.attributesDialog.pageContainerFull");
    expect(
      within(dialog).queryByTestId("content-image-anchor-center")
    ).not.toBeInTheDocument();
    expect(within(dialog).queryAllByRole("radio")).toHaveLength(0);
    expect(within(dialog).getByTestId("content-image-page-fill")).toHaveTextContent("contentImages.attributesDialog.pageFillCrop");
    await chooseOption(within(dialog).getByTestId("content-image-page-fill"), "contentImages.attributesDialog.pageFillFit");
    expect(within(dialog).getByTestId("content-image-page-fill")).toHaveTextContent("contentImages.attributesDialog.pageFillFit");
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );

    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/plate.png",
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
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );
    expect(
      screen.getByTestId("content-image-syntax-images/plate.png")
    ).toHaveTextContent(sentinel);
    fireEvent.click(
      screen.getByTestId("content-image-copy-images/plate.png")
    );
    await waitFor(() =>
      expect(
        vi.mocked(navigator.clipboard.writeText)
      ).toHaveBeenCalledWith(sentinel)
    );
  });

  it("prefills stored default full-page crop and sends explicit full-page/crop choices to core", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(
        catalog(
          row({
            layout: {
              description: "Plate",
              width: null,
              height: null,
              anchor: null,
              page_break: true,
              page_container: "full-page" as const,
              page_fill: null,
              placement: null,
            },
            syntax: "[CORE-STORED-CROP]",
          })
        )
      )
    );
    const sentinel = "[CORE-SAVED-CROP]";
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      ok(
        catalog(
          row({
            layout: {
              description: "Plate",
              width: null,
              height: null,
              anchor: null,
              page_break: true,
              page_container: "full-page" as const,
              page_fill: null,
              placement: null,
            },
            syntax: sentinel,
          })
        )
      )
    );
    const { context } = renderTab();
    await seedLibrary(context);
    const dialog = await openAttributes();

    expect(
      within(dialog).getByTestId("content-image-attributes-page-break")
    ).toBeChecked();
    expect(within(dialog).getByTestId("content-image-page-container")).toHaveTextContent("contentImages.attributesDialog.pageContainerFull");
    expect(within(dialog).getByTestId("content-image-page-fill")).toHaveTextContent("contentImages.attributesDialog.pageFillCrop");
    expect(within(dialog).queryAllByRole("radio")).toHaveLength(0);

    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );
    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/plate.png",
        {
          description: "Plate",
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
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );
    expect(
      screen.getByTestId("content-image-syntax-images/plate.png")
    ).toHaveTextContent(sentinel);
  });

  it("resets page break to full-page/crop/center when Alone on a page is unchecked before saving", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(
        catalog(
          row({
            layout: {
              description: "Plate",
              width: "60%",
              height: null,
              anchor: null,
              page_break: true,
              page_container: "full-page" as const,
              page_fill: "fit",
              placement: null,
            },
            syntax: "[CORE-STORED-FIT]",
          })
        )
      )
    );
    const sentinel = "[CORE-CLEARED-FULL-PAGE]";
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      ok(
        catalog(
          row({
            layout: {
              description: "Plate",
              width: "60%",
              height: null,
              anchor: null,
              page_break: false,
              page_container: "printable-area" as const,
              page_fill: null,
              placement: null,
            },
            syntax: sentinel,
          })
        )
      )
    );
    const { context } = renderTab();
    await seedLibrary(context);
    const dialog = await openAttributes();

    const pageBreak = within(dialog).getByTestId(
      "content-image-attributes-page-break"
    );
    expect(pageBreak).toBeChecked();
    expect(within(dialog).getByTestId("content-image-page-container")).toHaveTextContent("contentImages.attributesDialog.pageContainerFull");
    expect(within(dialog).getByTestId("content-image-page-fill")).toHaveTextContent("contentImages.attributesDialog.pageFillFit");
    expect(within(dialog).queryAllByRole("radio")).toHaveLength(0);

    fireEvent.click(pageBreak);
    expect(pageBreak).not.toBeChecked();
    expect(
      within(dialog).queryByTestId("content-image-page-container")
    ).not.toBeInTheDocument();
    expect(
      within(dialog).queryByTestId("content-image-page-fill")
    ).not.toBeInTheDocument();
    expect(within(dialog).queryAllByRole("radio")).toHaveLength(0);

    fireEvent.click(pageBreak);
    expect(pageBreak).toBeChecked();
    expect(within(dialog).getByTestId("content-image-page-container")).toHaveTextContent("contentImages.attributesDialog.pageContainerFull");
    expect(within(dialog).getByTestId("content-image-page-fill")).toHaveTextContent("contentImages.attributesDialog.pageFillCrop");
    expect(within(dialog).queryAllByRole("radio")).toHaveLength(0);

    fireEvent.click(pageBreak);
    expect(pageBreak).not.toBeChecked();
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );
    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/plate.png",
        {
          description: "Plate",
          width: "60%",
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
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );
    expect(
      screen.getByTestId("content-image-syntax-images/plate.png")
    ).toHaveTextContent(sentinel);
  });

  it("prefills explicit printable-area container with its anchor grid and submits printable choices", async () => {
    const storedLayout: ContentImageLayoutSettings = {
      description: "Map",
      width: "60%",
      height: null,
      anchor: "bottom-right",
      page_break: true,
      page_container: "printable-area" as const,
      page_fill: null,
      placement: null,
    };
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(
        catalog(
          row({
            layout: storedLayout,
            syntax: "[CORE-STORED-PRINTABLE]",
          })
        )
      )
    );
    const sentinel = "[CORE-SAVED-PRINTABLE]";
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      ok(
        catalog(
          row({
            layout: storedLayout,
            syntax: sentinel,
          })
        )
      )
    );
    const { context } = renderTab();
    await seedLibrary(context);
    const dialog = await openAttributes();

    expect(
      within(dialog).getByTestId("content-image-attributes-page-break")
    ).toBeChecked();
    expect(within(dialog).getByTestId("content-image-page-container")).toHaveTextContent("contentImages.attributesDialog.pageContainerPrintable");
    expect(
      within(dialog).queryByTestId("content-image-page-fill")
    ).not.toBeInTheDocument();
    expect(within(dialog).getAllByRole("radio")).toHaveLength(9);
    expect(
      within(dialog).getByTestId("content-image-anchor-bottom-right")
    ).toBeChecked();

    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );
    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/plate.png",
        {
          description: "Map",
          width: "60%",
          height: "",
          anchor: "bottom-right",
          page_break: true,
          page_container: "printable-area",
          page_fill: null,
          placement: null,
        }
      )
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );
    expect(
      screen.getByTestId("content-image-syntax-images/plate.png")
    ).toHaveTextContent(sentinel);
  });
});
