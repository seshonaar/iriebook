//! Independent acceptance for the Content images page-anchor selection in the
//! structured attributes dialog through the real shared application context.
//!
//! Covers the 3x3 radio grid visibility only with Page break, default center,
//! unchecking reset, raw explicit anchor submission (no presentation syntax
//! assembly or normalization), core error retention/cancel reset, busy lockout,
//! and the removed explanatory dialog description.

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
  type ContentImageAnchor,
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

const ANCHOR_OPTIONS: Array<[ContentImageAnchor, string]> = [
  ["top-left", "topLeft"],
  ["top-center", "topCenter"],
  ["top-right", "topRight"],
  ["middle-left", "middleLeft"],
  ["center", "center"],
  ["middle-right", "middleRight"],
  ["bottom-left", "bottomLeft"],
  ["bottom-center", "bottomCenter"],
  ["bottom-right", "bottomRight"],
];

function row(overrides: Partial<ContentImageRow> = {}): ContentImageRow {
  return {
    relative_path: "images/map.png",
    path: "/library/alpha/images/map.png",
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

function error(message: string) {
  return { status: "error" as const, error: message };
}

async function openAttributes() {
  await screen.findByTestId("content-images-list");
  fireEvent.click(
    screen.getByTestId("content-image-attributes-images/map.png")
  );
  return screen.findByTestId("content-image-attributes-dialog");
}

async function choosePrintableArea(dialog: HTMLElement) {
  await chooseOption(within(dialog).getByTestId("content-image-page-container"), "contentImages.attributesDialog.pageContainerPrintable");
}

describe("Content images anchor acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    for (const command of [
      mockedCommands.contentImagesState,
      mockedCommands.contentImagesSaveLayout,
      mockedCommands.contentImagesRename,
      mockedCommands.contentImagesDelete,
    ]) {
      command.mockReset();
    }
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: vi.fn().mockResolvedValue(undefined) },
      configurable: true,
    });
  });

  afterEach(cleanup);

  it("shows the anchor grid only with page break and printable area, defaults to center, and sends the raw selection without building syntax", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(ok(catalog(row())));
    const sentinel =
      "[CORE-SENTINEL-ANCHOR weird-order]{.page-break anchor=top-left}";
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      ok(
        catalog(
          row({
            layout: {
              description: null,
              width: null,
              height: null,
              anchor: "top-left",
              page_break: true,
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

    expect(
      within(dialog).queryByText("contentImages.attributesDialog.description")
    ).not.toBeInTheDocument();
    expect(
      within(dialog).queryByText(/Set the Google Docs directive for/)
    ).not.toBeInTheDocument();
    expect(
      within(dialog).queryByTestId("content-image-anchor-center")
    ).not.toBeInTheDocument();
    expect(within(dialog).queryAllByRole("radio")).toHaveLength(0);

    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-page-break")
    );
    expect(within(dialog).getByTestId("content-image-page-container")).toHaveTextContent("contentImages.attributesDialog.pageContainerFull");
    expect(within(dialog).queryAllByRole("radio")).toHaveLength(0);
    await choosePrintableArea(dialog);
    expect(within(dialog).getAllByRole("radio")).toHaveLength(9);
    expect(
      within(dialog).getByTestId("content-image-anchor-center")
    ).toBeChecked();
    expect(dialog).toHaveTextContent(
      "contentImages.attributesDialog.anchorLabel"
    );
    expect(dialog).toHaveTextContent(
      "contentImages.attributesDialog.anchorHint"
    );

    fireEvent.click(
      within(dialog).getByTestId("content-image-anchor-top-left")
    );
    expect(
      within(dialog).getByTestId("content-image-anchor-top-left")
    ).toBeChecked();
    expect(
      within(dialog).getByTestId("content-image-anchor-center")
    ).not.toBeChecked();
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );

    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        {
          description: "",
          width: "",
          height: "",
          anchor: "top-left",
          page_break: true,
          page_container: "printable-area" as const,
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
      screen.getByTestId("content-image-syntax-images/map.png")
    ).toHaveTextContent(sentinel);
    expect(mockedToastSuccess).toHaveBeenCalledWith(
      "contentImages.attributesDialog.saved"
    );
    fireEvent.click(
      screen.getByTestId("content-image-copy-images/map.png")
    );
    await waitFor(() =>
      expect(
        vi.mocked(navigator.clipboard.writeText)
      ).toHaveBeenCalledWith(sentinel)
    );

    const reopened = await openAttributes();
    expect(
      within(reopened).getByTestId("content-image-anchor-top-left")
    ).toBeChecked();
    expect(
      within(reopened).getByTestId("content-image-anchor-center")
    ).not.toBeChecked();
    expect(
      within(reopened).getByTestId("content-image-attributes-page-break")
    ).toBeChecked();
  });

  it("hides and resets the anchor to center when page break is unchecked before saving", async () => {
    const storedLayout: ContentImageLayoutSettings = {
      description: "The old city",
      width: "60%",
      height: "2in",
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
            syntax: "[CORE-STORED-ANCHORED]",
          })
        )
      )
    );
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      ok(
        catalog(
          row({
            layout: {
              description: "Map",
              width: null,
              height: null,
              anchor: null,
              page_break: false,
              page_container: "full-page" as const,
              page_fill: null,
              placement: null,
            },
            syntax: "[CORE-CENTER-DEFAULT]",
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
    expect(
      within(dialog).getByTestId("content-image-anchor-bottom-right")
    ).toBeChecked();
    fireEvent.click(pageBreak);
    expect(pageBreak).not.toBeChecked();
    expect(
      within(dialog).queryByTestId("content-image-anchor-center")
    ).not.toBeInTheDocument();
    expect(within(dialog).queryAllByRole("radio")).toHaveLength(0);

    fireEvent.click(pageBreak);
    expect(within(dialog).getByTestId("content-image-page-container")).toHaveTextContent("contentImages.attributesDialog.pageContainerFull");
    expect(within(dialog).queryAllByRole("radio")).toHaveLength(0);
    await choosePrintableArea(dialog);
    expect(within(dialog).getAllByRole("radio")).toHaveLength(9);
    expect(
      within(dialog).getByTestId("content-image-anchor-center")
    ).toBeChecked();
    expect(
      within(dialog).getByTestId("content-image-anchor-bottom-right")
    ).not.toBeChecked();

    fireEvent.click(pageBreak);
    fireEvent.change(
      within(dialog).getByTestId("content-image-attributes-description"),
      { target: { value: "Map" } }
    );
    fireEvent.change(
      within(dialog).getByTestId("content-image-attributes-width"),
      { target: { value: "" } }
    );
    fireEvent.change(
      within(dialog).getByTestId("content-image-attributes-height"),
      { target: { value: "" } }
    );
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );

    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        {
          description: "Map",
          width: "",
          height: "",
          anchor: "center",
          page_break: false,
          page_container: "full-page" as const,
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
      screen.getByTestId("content-image-syntax-images/map.png")
    ).toHaveTextContent("[CORE-CENTER-DEFAULT]");

    const reopened = await openAttributes();
    expect(
      within(reopened).getByTestId("content-image-attributes-page-break")
    ).not.toBeChecked();
    expect(
      within(reopened).queryByTestId("content-image-anchor-center")
    ).not.toBeInTheDocument();
  });

  it("exposes all nine labelled grid radios and submits each anchor value verbatim", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(ok(catalog(row())));
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      ok(
        catalog(
          row({
            layout: {
              description: null,
              width: null,
              height: null,
              anchor: "middle-right",
              page_break: true,
              page_container: "printable-area" as const,
              page_fill: null,
              placement: null,
            },
            syntax: "[CORE-MIDDLE-RIGHT]",
          })
        )
      )
    );
    const { context } = renderTab();
    await seedLibrary(context);
    const dialog = await openAttributes();
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-page-break")
    );
    await choosePrintableArea(dialog);

    for (const [value, labelKey] of ANCHOR_OPTIONS) {
      const radio = within(dialog).getByTestId(
        `content-image-anchor-${value}`
      );
      expect(radio).toHaveAttribute("type", "radio");
      expect(radio).toHaveAttribute("name", "content-image-anchor");
      expect(radio).toHaveAttribute("value", value);
      expect(
        within(dialog).getByLabelText(
          `contentImages.attributesDialog.anchorOptions.${labelKey}`
        )
      ).toBe(radio);
      fireEvent.click(radio);
      expect(radio).toBeChecked();
      for (const [otherValue] of ANCHOR_OPTIONS) {
        if (otherValue !== value) {
          expect(
            within(dialog).getByTestId(
              `content-image-anchor-${otherValue}`
            )
          ).not.toBeChecked();
        }
      }
    }

    fireEvent.click(
      within(dialog).getByTestId("content-image-anchor-middle-right")
    );
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );
    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        {
          description: "",
          width: "",
          height: "",
          anchor: "middle-right",
          page_break: true,
          page_container: "printable-area" as const,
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
      screen.getByTestId("content-image-syntax-images/map.png")
    ).toHaveTextContent("[CORE-MIDDLE-RIGHT]");
  });

  it("retains the selected anchor on core errors and resets to stored values after cancel", async () => {
    const storedLayout: ContentImageLayoutSettings = {
      description: "The old city",
      width: null,
      height: null,
      anchor: "top-left",
      page_break: true,
      page_container: "printable-area" as const,
      page_fill: null,
      placement: null,
    };
    const coreError =
      "content-images.yaml entry 'images/map.png': Content image anchor can only be set when page break is selected";
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(
        catalog(
          row({
            layout: storedLayout,
            syntax: "[CORE-STORED-TOP-LEFT]",
          })
        )
      )
    );
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      error(coreError)
    );
    const { context } = renderTab();
    await seedLibrary(context);
    let dialog = await openAttributes();
    expect(
      within(dialog).getByTestId("content-image-anchor-top-left")
    ).toBeChecked();

    fireEvent.change(
      within(dialog).getByTestId("content-image-attributes-description"),
      { target: { value: "Changed" } }
    );
    fireEvent.click(
      within(dialog).getByTestId("content-image-anchor-bottom-right")
    );
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );

    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        {
          description: "Changed",
          width: "",
          height: "",
          anchor: "bottom-right",
          page_break: true,
          page_container: "printable-area" as const,
          page_fill: null,
          placement: null,
        }
      )
    );
    expect(
      await within(dialog).findByTestId("content-image-attributes-error")
    ).toHaveTextContent(coreError);
    expect(screen.getByTestId("content-images-error")).toHaveTextContent(
      coreError
    );
    expect(
      within(dialog).getByTestId("content-image-anchor-bottom-right")
    ).toBeChecked();
    expect(
      within(dialog).getByTestId("content-image-anchor-top-left")
    ).not.toBeChecked();
    expect(
      within(dialog).getByTestId("content-image-attributes-description")
    ).toHaveValue("Changed");
    expect(
      screen.getByTestId("content-image-syntax-images/map.png")
    ).toHaveTextContent("[CORE-STORED-TOP-LEFT]");
    expect(mockedToastError).toHaveBeenCalledWith(coreError);

    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-cancel")
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );
    expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledTimes(1);

    dialog = await openAttributes();
    expect(
      within(dialog).getByTestId("content-image-anchor-top-left")
    ).toBeChecked();
    expect(
      within(dialog).getByTestId("content-image-anchor-bottom-right")
    ).not.toBeChecked();
    expect(
      within(dialog).getByTestId("content-image-attributes-description")
    ).toHaveValue("The old city");
    expect(
      within(dialog).queryByTestId("content-image-attributes-error")
    ).not.toBeInTheDocument();
  });

  it("locks the anchor grid during save and refreshes the selected anchor from the core result", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(ok(catalog(row())));
    let resolveSave!: (
      value: Awaited<ReturnType<typeof commands.contentImagesSaveLayout>>
    ) => void;
    mockedCommands.contentImagesSaveLayout.mockReturnValue(
      new Promise((resolve) => {
        resolveSave = resolve;
      })
    );
    const { context } = renderTab();
    await seedLibrary(context);
    const dialog = await openAttributes();
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-page-break")
    );
    await choosePrintableArea(dialog);
    fireEvent.click(
      within(dialog).getByTestId("content-image-anchor-bottom-center")
    );
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );

    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        {
          description: "",
          width: "",
          height: "",
          anchor: "bottom-center",
          page_break: true,
          page_container: "printable-area" as const,
          page_fill: null,
          placement: null,
        }
      )
    );
    for (const [value] of ANCHOR_OPTIONS) {
      expect(
        within(dialog).getByTestId(`content-image-anchor-${value}`)
      ).toBeDisabled();
    }
    expect(
      within(dialog).getByTestId("content-image-attributes-page-break")
    ).toBeDisabled();
    expect(
      within(dialog).getByTestId("content-image-attributes-save")
    ).toBeDisabled();
    expect(
      screen.getByTestId("content-image-attributes-images/map.png")
    ).toBeDisabled();

    resolveSave(
      ok(
        catalog(
          row({
            layout: {
              description: null,
              width: null,
              height: null,
              anchor: "bottom-center",
              page_break: true,
              page_container: "printable-area" as const,
              page_fill: null,
              placement: null,
            },
            syntax: "[CORE-BOTTOM-CENTER]",
          })
        )
      )
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );
    expect(
      screen.getByTestId("content-image-syntax-images/map.png")
    ).toHaveTextContent("[CORE-BOTTOM-CENTER]");
    const reopened = await openAttributes();
    expect(
      within(reopened).getByTestId("content-image-anchor-bottom-center")
    ).toBeChecked();
  });
});
