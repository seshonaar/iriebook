//! Independent acceptance for Content images layout attributes and manifest
//! behavior at the presentation boundary through the real shared application
//! context.
//!
//! Structures only: the dialog exposes labelled structured fields (no free-form
//! attribute editor), sends explicit raw user choices to the core intent, and
//! displays/copies the core-returned directive without assembling or
//! normalizing syntax itself. Covers prefill, save, clear-all, validation and
//! malformed-manifest errors that keep dialog/row state, cancel/reset, busy
//! lockout, and rename/delete adopting core-returned layout rows.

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
    path: "/library/beta/manuscript.md",
    display_name: "Beta",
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
  page_container: "printable-area" as const,
  page_fill: null,
  placement: null,
};

const storedLayout: ContentImageLayoutSettings = {
  description: "The old city",
  width: "60%",
  height: "2in",
  anchor: "top-left",
  page_break: true,
  page_container: "printable-area" as const,
  page_fill: null,
  placement: null,
};

function row(
  relative: string,
  overrides: Partial<ContentImageRow> = {}
): ContentImageRow {
  return {
    relative_path: relative,
    path: `/library/alpha/${relative}`,
    width_px: 640,
    height_px: 320,
    byte_size: 2048,
    revision: "42",
    used: true,
    layout: emptyLayout,
    syntax: `[IMAGE: ${relative}]`,
    ...overrides,
  };
}

function catalog(images: ContentImageRow[]): ContentImagesState {
  return { images, chapters: [], has_dedication: false };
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

describe("Content images layout acceptance", () => {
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

  it("prefills structured fields and sends raw user choices without assembling syntax", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(
        catalog([
          row("images/map.png", {
            layout: {
              description: "Old map",
              width: "50%",
              height: null,
              anchor: null,
              page_break: false,
              page_container: "printable-area" as const,
              page_fill: null,
              placement: null,
            },
            syntax: "[CORE-STORED-SYNTAX]",
          }),
        ])
      )
    );
    const coreSentinel = "[CORE-SENTINEL weird-order]{.page-break height=2in width=60%}";
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      ok(
        catalog([
          row("images/map.png", {
            layout: {
              description: "The old city",
              width: "60%",
              height: "2in",
              anchor: null,
              page_break: true,
              page_container: "printable-area" as const,
              page_fill: null,
              placement: null,
            },
            syntax: coreSentinel,
          }),
        ])
      )
    );
    const { context } = renderTab();
    await seedLibrary(context);
    await screen.findByTestId("content-images-list");

    fireEvent.click(
      screen.getByTestId("content-image-attributes-images/map.png")
    );
    const dialog = await screen.findByTestId("content-image-attributes-dialog");
    expect(dialog).toHaveAttribute("data-image", "images/map.png");
    expect(
      within(dialog).queryByText("contentImages.attributesDialog.description")
    ).not.toBeInTheDocument();
    expect(
      within(dialog).queryByText(/Set the Google Docs directive for/)
    ).not.toBeInTheDocument();

    const description = within(dialog).getByLabelText(
      "contentImages.attributesDialog.descriptionLabel"
    );
    const width = within(dialog).getByLabelText(
      "contentImages.attributesDialog.widthLabel"
    );
    const height = within(dialog).getByLabelText(
      "contentImages.attributesDialog.heightLabel"
    );
    expect(description).toHaveValue("Old map");
    expect(width).toHaveValue("50%");
    expect(height).toHaveValue("");
    expect(
      within(dialog).getByTestId("content-image-attributes-page-break")
    ).not.toBeChecked();
    expect(within(dialog).getAllByRole("textbox")).toHaveLength(3);
    expect(dialog.querySelector("textarea")).toBeNull();

    fireEvent.change(description, { target: { value: "  The old city  " } });
    fireEvent.change(width, { target: { value: " 60% " } });
    fireEvent.change(height, { target: { value: "2IN" } });
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-page-break")
    );
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );

    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        {
          description: "  The old city  ",
          width: " 60% ",
          height: "2IN",
          anchor: "center",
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
    ).toHaveTextContent(coreSentinel);
    expect(mockedToastSuccess).toHaveBeenCalledWith(
      "contentImages.attributesDialog.saved"
    );

    fireEvent.click(
      screen.getByTestId("content-image-copy-images/map.png")
    );
    await waitFor(() =>
      expect(
        vi.mocked(navigator.clipboard.writeText)
      ).toHaveBeenCalledWith(coreSentinel)
    );

    fireEvent.click(
      screen.getByTestId("content-image-attributes-images/map.png")
    );
    const reopened = await screen.findByTestId(
      "content-image-attributes-dialog"
    );
    expect(
      within(reopened).getByTestId("content-image-attributes-description")
    ).toHaveValue("The old city");
    expect(
      within(reopened).getByTestId("content-image-attributes-width")
    ).toHaveValue("60%");
    expect(
      within(reopened).getByTestId("content-image-attributes-height")
    ).toHaveValue("2in");
    expect(
      within(reopened).getByTestId("content-image-attributes-page-break")
    ).toBeChecked();
    fireEvent.click(
      within(reopened).getByTestId("content-image-attributes-cancel")
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );
    expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledTimes(1);
  });

  it("clears every field by sending explicit blanks to core and renders the core default directive", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(
        catalog([
          row("images/map.png", {
            layout: storedLayout,
            syntax: "[CORE-STORED-CONFIGURED]",
          }),
        ])
      )
    );
    const clearedSentinel = "[CORE-CLEARED-DEFAULT]";
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      ok(
        catalog([
          row("images/map.png", {
            layout: emptyLayout,
            syntax: clearedSentinel,
          }),
        ])
      )
    );
    const { context } = renderTab();
    await seedLibrary(context);
    await screen.findByTestId("content-images-list");

    fireEvent.click(
      screen.getByTestId("content-image-attributes-images/map.png")
    );
    const dialog = await screen.findByTestId("content-image-attributes-dialog");
    const description = within(dialog).getByTestId(
      "content-image-attributes-description"
    );
    const width = within(dialog).getByTestId("content-image-attributes-width");
    const height = within(dialog).getByTestId("content-image-attributes-height");
    const pageBreak = within(dialog).getByTestId(
      "content-image-attributes-page-break"
    );
    expect(description).toHaveValue("The old city");
    expect(width).toHaveValue("60%");
    expect(height).toHaveValue("2in");
    expect(pageBreak).toBeChecked();

    fireEvent.change(description, { target: { value: "" } });
    fireEvent.change(width, { target: { value: "" } });
    fireEvent.change(height, { target: { value: "" } });
    fireEvent.click(pageBreak);
    expect(pageBreak).not.toBeChecked();
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );

    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        { description: "", width: "", height: "", anchor: "center", page_break: false, page_container: "printable-area" as const, page_fill: null, placement: null }
      )
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );
    expect(
      screen.getByTestId("content-image-syntax-images/map.png")
    ).toHaveTextContent(clearedSentinel);

    fireEvent.click(
      screen.getByTestId("content-image-attributes-images/map.png")
    );
    const reopened = await screen.findByTestId(
      "content-image-attributes-dialog"
    );
    expect(
      within(reopened).getByTestId("content-image-attributes-description")
    ).toHaveValue("");
    expect(
      within(reopened).getByTestId("content-image-attributes-width")
    ).toHaveValue("");
    expect(
      within(reopened).getByTestId("content-image-attributes-height")
    ).toHaveValue("");
    expect(
      within(reopened).getByTestId("content-image-attributes-page-break")
    ).not.toBeChecked();
    fireEvent.click(
      within(reopened).getByTestId("content-image-attributes-cancel")
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );
  });

  it("submits invalid choices to core and keeps dialog values and row when core refuses", async () => {
    const invalidValueError =
      "Invalid content image width 'wide': expected a positive length such as 60% or 2in using %, in, cm, mm, pt, px, em, or rem";
    const malformedManifestError =
      "content-images.yaml must use version 1 (found 2)";
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(
        catalog([
          row("images/map.png", {
            layout: emptyLayout,
            syntax: "[CORE-ORIGINAL]",
          }),
        ])
      )
    );
    mockedCommands.contentImagesSaveLayout
      .mockResolvedValueOnce(error(invalidValueError))
      .mockResolvedValueOnce(error(malformedManifestError));
    const { context } = renderTab();
    await seedLibrary(context);
    await screen.findByTestId("content-images-list");

    fireEvent.click(
      screen.getByTestId("content-image-attributes-images/map.png")
    );
    let dialog = await screen.findByTestId("content-image-attributes-dialog");
    fireEvent.change(
      within(dialog).getByTestId("content-image-attributes-description"),
      { target: { value: "Bad]text" } }
    );
    fireEvent.change(
      within(dialog).getByTestId("content-image-attributes-width"),
      { target: { value: "wide" } }
    );
    fireEvent.change(
      within(dialog).getByTestId("content-image-attributes-height"),
      { target: { value: "2IN" } }
    );
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-page-break")
    );
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );

    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        {
          description: "Bad]text",
          width: "wide",
          height: "2IN",
          anchor: "center",
          page_break: true,
          page_container: "printable-area" as const,
          page_fill: null,
          placement: null,
        }
      )
    );
    expect(
      await within(dialog).findByTestId("content-image-attributes-error")
    ).toHaveTextContent(invalidValueError);
    expect(screen.getByTestId("content-images-error")).toHaveTextContent(
      invalidValueError
    );
    expect(
      within(dialog).getByTestId("content-image-attributes-description")
    ).toHaveValue("Bad]text");
    expect(
      within(dialog).getByTestId("content-image-attributes-width")
    ).toHaveValue("wide");
    expect(
      within(dialog).getByTestId("content-image-attributes-height")
    ).toHaveValue("2IN");
    expect(
      within(dialog).getByTestId("content-image-attributes-page-break")
    ).toBeChecked();
    expect(
      screen.getByTestId("content-image-syntax-images/map.png")
    ).toHaveTextContent("[CORE-ORIGINAL]");
    expect(mockedToastError).toHaveBeenCalledWith(invalidValueError);

    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-cancel")
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );
    expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledTimes(1);

    fireEvent.click(
      screen.getByTestId("content-image-attributes-images/map.png")
    );
    dialog = await screen.findByTestId("content-image-attributes-dialog");
    expect(
      within(dialog).getByTestId("content-image-attributes-description")
    ).toHaveValue("");
    expect(
      within(dialog).getByTestId("content-image-attributes-page-break")
    ).not.toBeChecked();
    fireEvent.change(
      within(dialog).getByTestId("content-image-attributes-description"),
      { target: { value: "Map" } }
    );
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );
    expect(
      await within(dialog).findByTestId("content-image-attributes-error")
    ).toHaveTextContent(malformedManifestError);
    expect(
      within(dialog).getByTestId("content-image-attributes-description")
    ).toHaveValue("Map");
    expect(
      screen.getByTestId("content-image-row-images/map.png")
    ).toBeInTheDocument();
    expect(mockedCommands.contentImagesSaveLayout).toHaveBeenLastCalledWith(
      "/library/alpha/manuscript.md",
      "images/map.png",
      { description: "Map", width: "", height: "", anchor: "center", page_break: false, page_container: "printable-area" as const, page_fill: null, placement: null }
    );
  });

  it("locks the dialog and row actions while saving, then refreshes from the core result", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(
        catalog([
          row("images/map.png", {
            layout: {
              description: "Old",
              width: null,
              height: null,
              anchor: null,
              page_break: false,
              page_container: "printable-area" as const,
              page_fill: null,
              placement: null,
            },
            syntax: "[CORE-OLD]",
          }),
        ])
      )
    );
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
    await screen.findByTestId("content-images-list");

    fireEvent.click(
      screen.getByTestId("content-image-attributes-images/map.png")
    );
    const dialog = await screen.findByTestId("content-image-attributes-dialog");
    const description = within(dialog).getByTestId(
      "content-image-attributes-description"
    );
    fireEvent.change(description, { target: { value: "New" } });
    fireEvent.change(
      within(dialog).getByTestId("content-image-attributes-width"),
      { target: { value: "80%" } }
    );
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );
    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        { description: "New", width: "80%", height: "", anchor: "center", page_break: false, page_container: "printable-area" as const, page_fill: null, placement: null }
      )
    );

    expect(description).toBeDisabled();
    expect(
      within(dialog).getByTestId("content-image-attributes-width")
    ).toBeDisabled();
    expect(
      within(dialog).getByTestId("content-image-attributes-height")
    ).toBeDisabled();
    expect(
      within(dialog).getByTestId("content-image-attributes-page-break")
    ).toBeDisabled();
    expect(
      within(dialog).getByTestId("content-image-attributes-save")
    ).toBeDisabled();
    expect(
      within(dialog).getByTestId("content-image-attributes-cancel")
    ).toBeDisabled();
    expect(
      screen.getByTestId("content-image-attributes-images/map.png")
    ).toBeDisabled();
    expect(
      screen.getByTestId("content-image-rename-images/map.png")
    ).toBeDisabled();
    expect(
      screen.getByTestId("content-image-replace-images/map.png")
    ).toBeDisabled();
    expect(
      screen.getByTestId("content-image-delete-images/map.png")
    ).toBeDisabled();
    expect(screen.getByTestId("content-images-import")).toBeDisabled();
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-cancel")
    );
    expect(
      screen.getByTestId("content-image-attributes-dialog")
    ).toBeInTheDocument();

    const sentinel = "[CORE-SAVED-WHILE-LOCKED]";
    resolveSave(
      ok(
        catalog([
          row("images/map.png", {
            layout: {
              description: "New",
              width: "80%",
              height: null,
              anchor: null,
              page_break: false,
              page_container: "printable-area" as const,
              page_fill: null,
              placement: null,
            },
            syntax: sentinel,
          }),
        ])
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
    expect(
      screen.getByTestId("content-image-attributes-images/map.png")
    ).toBeEnabled();
    expect(
      screen.getByTestId("content-image-rename-images/map.png")
    ).toBeEnabled();
    expect(screen.getByTestId("content-images-import")).toBeEnabled();

    fireEvent.click(
      screen.getByTestId("content-image-attributes-images/map.png")
    );
    const reopened = await screen.findByTestId(
      "content-image-attributes-dialog"
    );
    expect(
      within(reopened).getByTestId("content-image-attributes-description")
    ).toHaveValue("New");
    expect(
      within(reopened).getByTestId("content-image-attributes-width")
    ).toHaveValue("80%");
    expect(
      within(reopened).getByTestId("content-image-attributes-page-break")
    ).not.toBeChecked();
  });

  it("adopts core-returned layout rows after rename and delete", async () => {
    const mapLayout: ContentImageLayoutSettings = {
      description: "Photo",
      width: "50%",
      height: null,
      anchor: "top-left",
      page_break: true,
      page_container: "printable-area" as const,
      page_fill: null,
      placement: null,
    };
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(
        catalog([
          row("images/nested/photo.png", {
            layout: mapLayout,
            syntax: "[CORE-NESTED-PHOTO]",
          }),
          row("images/chart.png", {
            layout: {
              description: "Chart",
              width: null,
              height: null,
              anchor: null,
              page_break: false,
              page_container: "printable-area" as const,
              page_fill: null,
              placement: null,
            },
            syntax: "[CORE-CHART]",
          }),
        ])
      )
    );
    mockedCommands.contentImagesRename.mockResolvedValue(
      ok(
        catalog([
          row("images/nested/portrait.png", {
            layout: mapLayout,
            syntax: "[CORE-MOVED-PORTRAIT]",
          }),
          row("images/chart.png", {
            layout: {
              description: "Chart",
              width: null,
              height: null,
              anchor: null,
              page_break: false,
              page_container: "printable-area" as const,
              page_fill: null,
              placement: null,
            },
            syntax: "[CORE-CHART]",
          }),
        ])
      )
    );
    mockedCommands.contentImagesDelete.mockResolvedValue(
      ok(
        catalog([
          row("images/chart.png", {
            layout: {
              description: "Chart",
              width: null,
              height: null,
              anchor: null,
              page_break: false,
              page_container: "printable-area" as const,
              page_fill: null,
              placement: null,
            },
            syntax: "[CORE-CHART]",
          }),
        ])
      )
    );
    const { context } = renderTab();
    await seedLibrary(context);
    await screen.findByTestId("content-images-list");

    fireEvent.click(
      screen.getByTestId("content-image-rename-images/nested/photo.png")
    );
    const prompt = await screen.findByTestId("prompt-dialog");
    fireEvent.change(within(prompt).getByTestId("prompt-dialog-input"), {
      target: { value: "portrait.png" },
    });
    fireEvent.click(within(prompt).getByTestId("prompt-dialog-submit"));
    await waitFor(() =>
      expect(mockedCommands.contentImagesRename).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/nested/photo.png",
        "portrait.png"
      )
    );
    expect(
      await screen.findByTestId(
        "content-image-row-images/nested/portrait.png"
      )
    ).toBeInTheDocument();
    expect(
      screen.getByTestId("content-image-syntax-images/nested/portrait.png")
    ).toHaveTextContent("[CORE-MOVED-PORTRAIT]");
    fireEvent.click(
      screen.getByTestId(
        "content-image-attributes-images/nested/portrait.png"
      )
    );
    const dialog = await screen.findByTestId("content-image-attributes-dialog");
    expect(
      within(dialog).getByTestId("content-image-attributes-description")
    ).toHaveValue("Photo");
    expect(
      within(dialog).getByTestId("content-image-attributes-width")
    ).toHaveValue("50%");
    expect(
      within(dialog).getByTestId("content-image-attributes-page-break")
    ).toBeChecked();
    expect(
      within(dialog).getByTestId("content-image-anchor-top-left")
    ).toBeChecked();
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-cancel")
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );

    fireEvent.click(
      screen.getByTestId("content-image-delete-images/nested/portrait.png")
    );
    const confirm = await screen.findByTestId("confirm-dialog");
    fireEvent.click(within(confirm).getByTestId("confirm-dialog-confirm"));
    await waitFor(() =>
      expect(mockedCommands.contentImagesDelete).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/nested/portrait.png"
      )
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-row-images/nested/portrait.png")
      ).not.toBeInTheDocument()
    );
    expect(
      screen.getByTestId("content-image-syntax-images/chart.png")
    ).toHaveTextContent("[CORE-CHART]");
  });

  it("keeps catalog and rows on malformed-manifest refusals from save, rename, and delete", async () => {
    const manifestYamlError = "content-images.yaml is not valid YAML: bad";
    const manifestVersionError = "content-images.yaml must use version 1 (found 2)";
    const manifestNonRegular =
      "Content images manifest is not a regular file: /tmp/book/content-images.yaml";
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(
        catalog([
          row("images/map.png", {
            layout: storedLayout,
            syntax: "[CORE-STORED-SYNTAX]",
          }),
        ])
      )
    );
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      error(manifestYamlError)
    );
    mockedCommands.contentImagesRename.mockResolvedValue(
      error(manifestVersionError)
    );
    mockedCommands.contentImagesDelete.mockResolvedValue(
      error(manifestNonRegular)
    );
    const { context } = renderTab();
    await seedLibrary(context);
    await screen.findByTestId("content-images-list");

    fireEvent.click(
      screen.getByTestId("content-image-attributes-images/map.png")
    );
    let dialog = await screen.findByTestId("content-image-attributes-dialog");
    fireEvent.change(
      within(dialog).getByTestId("content-image-attributes-width"),
      { target: { value: "70%" } }
    );
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );
    expect(
      await within(dialog).findByTestId("content-image-attributes-error")
    ).toHaveTextContent(manifestYamlError);
    expect(screen.getByTestId("content-images-error")).toHaveTextContent(
      manifestYamlError
    );
    expect(
      screen.getByTestId("content-image-row-images/map.png")
    ).toBeInTheDocument();
    expect(
      screen.getByTestId("content-image-syntax-images/map.png")
    ).toHaveTextContent("[CORE-STORED-SYNTAX]");
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-cancel")
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );

    fireEvent.click(
      screen.getByTestId("content-image-rename-images/map.png")
    );
    const prompt = await screen.findByTestId("prompt-dialog");
    fireEvent.change(within(prompt).getByTestId("prompt-dialog-input"), {
      target: { value: "atlas.png" },
    });
    fireEvent.click(within(prompt).getByTestId("prompt-dialog-submit"));
    await waitFor(() =>
      expect(mockedCommands.contentImagesRename).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        "atlas.png"
      )
    );
    expect(await screen.findByTestId("content-images-error")).toHaveTextContent(
      manifestVersionError
    );
    expect(
      screen.getByTestId("content-image-row-images/map.png")
    ).toBeInTheDocument();
    expect(
      screen.getByTestId("content-image-syntax-images/map.png")
    ).toHaveTextContent("[CORE-STORED-SYNTAX]");

    fireEvent.click(
      screen.getByTestId("content-image-delete-images/map.png")
    );
    const confirm = await screen.findByTestId("confirm-dialog");
    fireEvent.click(within(confirm).getByTestId("confirm-dialog-confirm"));
    await waitFor(() =>
      expect(mockedCommands.contentImagesDelete).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png"
      )
    );
    expect(
      await screen.findByTestId("content-images-error")
    ).toHaveTextContent(manifestNonRegular);
    expect(
      screen.getByTestId("content-image-row-images/map.png")
    ).toBeInTheDocument();
    fireEvent.click(
      screen.getByTestId("content-image-attributes-images/map.png")
    );
    dialog = await screen.findByTestId("content-image-attributes-dialog");
    expect(
      within(dialog).getByTestId("content-image-attributes-description")
    ).toHaveValue("The old city");
    expect(
      within(dialog).getByTestId("content-image-attributes-width")
    ).toHaveValue("60%");
    expect(
      within(dialog).getByTestId("content-image-attributes-height")
    ).toHaveValue("2in");
    expect(
      within(dialog).getByTestId("content-image-attributes-page-break")
    ).toBeChecked();
  });

  it("surfaces a malformed manifest catalog refusal without rows or stale data", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(
      error("content-images.yaml must use version 1 (found 2)")
    );
    const { context } = renderTab();
    await seedLibrary(context);

    const alert = await screen.findByTestId("content-images-error");
    expect(alert).toHaveTextContent(
      "content-images.yaml must use version 1 (found 2)"
    );
    expect(alert).toHaveAttribute("role", "alert");
    expect(screen.queryByTestId("content-images-list")).not.toBeInTheDocument();
    expect(
      screen.queryByTestId("content-image-row-images/map.png")
    ).not.toBeInTheDocument();
    expect(
      screen.queryByTestId("content-image-attributes-images/map.png")
    ).not.toBeInTheDocument();
  });
});
