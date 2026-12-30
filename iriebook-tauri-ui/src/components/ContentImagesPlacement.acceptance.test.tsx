//! Independent acceptance for automatic page-placement controls in the
//! Content images attributes dialog and tab through the real shared
//! application context.
//!
//! Covers placement visibility only with Page break, default/reset behavior,
//! unavailable choices, actual published chapter names with first-chapter
//! default, raw placement submission and core error retention, missing stored
//! chapter preservation, busy lockout/refresh, auto-placed badge/note, and
//! copyable inline-directive isolation.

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
  type ContentImageChapterOption,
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

const chapters: ContentImageChapterOption[] = [
  { ordinal: 1, title: "Prologue" },
  { ordinal: 2, title: "Chapter 1" },
  { ordinal: 3, title: "Epilogue" },
];

function row(overrides: Partial<ContentImageRow> = {}): ContentImageRow {
  return {
    relative_path: "images/map.png",
    path: "/library/alpha/images/map.png",
    width_px: 640,
    height_px: 320,
    byte_size: 2048,
    revision: "42",
    used: false,
    layout: emptyLayout,
    syntax: "[CORE-ORIGINAL]",
    ...overrides,
  };
}

function stateWith(
  images: ContentImageRow[],
  stateChapters: ContentImageChapterOption[] = chapters,
  hasDedication = true
): ContentImagesState {
  return {
    images,
    chapters: stateChapters,
    has_dedication: hasDedication,
  };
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

describe("Content images placement acceptance", () => {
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

  it("shows placement only with page break, sends raw placement, and updates auto-placed row/copy", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(stateWith([row()]))
    );
    const sentinel =
      "[CORE-SENTINEL-PLACED weird-order]{width=60% .page-break}";
    const placedLayout: ContentImageLayoutSettings = {
      description: "After dedication",
      width: "60%",
      height: null,
      anchor: null,
      page_break: true,
      page_container: "full-page" as const,
      page_fill: null,
      placement: { slot: "after-dedication" },
    };
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      ok(
        stateWith([
          row({
            layout: placedLayout,
            syntax: sentinel,
          }),
        ])
      )
    );
    const { context } = renderTab();
    await seedLibrary(context);
    const dialog = await openAttributes();

    expect(
      within(dialog).queryByTestId("content-image-placement")
    ).not.toBeInTheDocument();
    expect(
      within(dialog).queryByTestId("content-image-placement-auto-note")
    ).not.toBeInTheDocument();

    fireEvent.change(
      within(dialog).getByTestId("content-image-attributes-description"),
      { target: { value: "After dedication" } }
    );
    fireEvent.change(
      within(dialog).getByTestId("content-image-attributes-width"),
      { target: { value: "60%" } }
    );
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-page-break")
    );
    const placement = within(dialog).getByTestId("content-image-placement");
    expect(placement).toHaveValue("none");
    expect(
      within(dialog).queryByTestId("content-image-placement-auto-note")
    ).not.toBeInTheDocument();
    expect(
      within(placement).getAllByRole("option").map((option) => option.textContent)
    ).toEqual([
      "contentImages.attributesDialog.placementNone",
      "contentImages.attributesDialog.placementAfterDedication",
      "contentImages.attributesDialog.placementBeforeChapter",
    ]);
    expect(dialog).toHaveTextContent(
      "contentImages.attributesDialog.placementHint"
    );
    fireEvent.change(placement, { target: { value: "after-dedication" } });
    expect(placement).toHaveValue("after-dedication");
    expect(
      within(dialog).getByTestId("content-image-placement-auto-note")
    ).toHaveTextContent("contentImages.autoPlacedNote");
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );

    await waitFor(() =>
      expect(mockedCommands.contentImagesSaveLayout).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png",
        {
          description: "After dedication",
          width: "60%",
          height: "",
          anchor: "center",
          page_break: true,
          page_container: "full-page" as const,
          page_fill: "crop" as const,
          placement: { slot: "after-dedication" },
        }
      )
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );
    expect(screen.getByTestId("content-image-usage-images/map.png")).toHaveTextContent(
      "contentImages.autoPlaced"
    );
    expect(
      screen.getByTestId("content-image-auto-placed-images/map.png")
    ).toHaveTextContent("contentImages.autoPlacedNote");
    expect(
      screen.getByTestId("content-image-syntax-images/map.png")
    ).toHaveTextContent(sentinel);
    fireEvent.click(screen.getByTestId("content-image-copy-images/map.png"));
    await waitFor(() =>
      expect(vi.mocked(navigator.clipboard.writeText)).toHaveBeenCalledWith(
        sentinel
      )
    );
    expect(sentinel).not.toContain("placement");
    expect(sentinel).not.toContain("after-dedication");

    const reopened = await openAttributes();
    expect(
      within(reopened).getByTestId("content-image-placement")
    ).toHaveValue("after-dedication");
    expect(
      within(reopened).getByTestId("content-image-placement-auto-note")
    ).toBeInTheDocument();
  });

  it("lists actual published chapter names, defaults to the first chapter, and submits the selected title snapshot", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(stateWith([row()]))
    );
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      ok(
        stateWith([
          row({
            layout: {
              description: null,
              width: null,
              height: null,
              anchor: null,
              page_break: true,
              page_container: "full-page" as const,
              page_fill: null,
              placement: {
                slot: "before-chapter",
                chapter: 3,
                title: "Epilogue",
              },
            },
            syntax: "[CORE-EPILOGUE-IMAGE]{.page-break}",
          }),
        ])
      )
    );
    const { context } = renderTab();
    await seedLibrary(context);
    const dialog = await openAttributes();
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-page-break")
    );
    fireEvent.change(within(dialog).getByTestId("content-image-placement"), {
      target: { value: "before-chapter" },
    });
    const chapterSelect = within(dialog).getByTestId(
      "content-image-placement-chapter"
    );
    expect(chapterSelect).toHaveValue("1");
    expect(
      within(chapterSelect)
        .getAllByRole("option")
        .map((option) => option.textContent)
    ).toEqual(["1. Prologue", "2. Chapter 1", "3. Epilogue"]);
    expect(
      within(dialog).getByTestId("content-image-placement-auto-note")
    ).toHaveTextContent("contentImages.autoPlacedNote");
    fireEvent.change(chapterSelect, { target: { value: "3" } });
    expect(chapterSelect).toHaveValue("3");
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
          anchor: "center",
          page_break: true,
          page_container: "full-page" as const,
          page_fill: "crop" as const,
          placement: {
            slot: "before-chapter",
            chapter: 3,
            title: "Epilogue",
          },
        }
      )
    );
    expect(
      await screen.findByTestId("content-image-auto-placed-images/map.png")
    ).toHaveTextContent("contentImages.autoPlacedNote");
    expect(screen.getByTestId("content-image-usage-images/map.png")).toHaveTextContent(
      "contentImages.autoPlaced"
    );
  });

  it("disables unavailable placement choices and clears placement when page break is unchecked", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(stateWith([row()], [{ ordinal: 1, title: "Prologue" }], false))
    );
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      ok(stateWith([row()], [{ ordinal: 1, title: "Prologue" }], false))
    );
    const { context } = renderTab();
    await seedLibrary(context);
    const dialog = await openAttributes();
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-page-break")
    );
    const placement = within(dialog).getByTestId("content-image-placement");
    const after = within(placement).getByRole("option", {
      name: "contentImages.attributesDialog.placementAfterDedication",
    });
    const before = within(placement).getByRole("option", {
      name: "contentImages.attributesDialog.placementBeforeChapter",
    });
    expect(after).toBeDisabled();
    expect(before).not.toBeDisabled();
    fireEvent.change(placement, { target: { value: "before-chapter" } });
    expect(placement).toHaveValue("before-chapter");
    expect(
      within(dialog).getByTestId("content-image-placement-chapter")
    ).toHaveValue("1");
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-page-break")
    );
    expect(
      within(dialog).queryByTestId("content-image-placement")
    ).not.toBeInTheDocument();
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-page-break")
    );
    expect(
      within(dialog).getByTestId("content-image-placement")
    ).toHaveValue("none");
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
          description: "",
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
  });

  it("disables before-chapter when the manuscript has no chapters", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(stateWith([row()], [], true))
    );
    const { context } = renderTab();
    await seedLibrary(context);
    const dialog = await openAttributes();
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-page-break")
    );
    const placement = within(dialog).getByTestId("content-image-placement");
    expect(
      within(placement).getByRole("option", {
        name: "contentImages.attributesDialog.placementAfterDedication",
      })
    ).not.toBeDisabled();
    expect(
      within(placement).getByRole("option", {
        name: "contentImages.attributesDialog.placementBeforeChapter",
      })
    ).toBeDisabled();
  });

  it("preserves a missing stored chapter target for core rejection and resets on cancel", async () => {
    const staleLayout: ContentImageLayoutSettings = {
      description: "Stale",
      width: null,
      height: null,
      anchor: null,
      page_break: true,
      page_container: "printable-area" as const,
      page_fill: null,
      placement: {
        slot: "before-chapter",
        chapter: 9,
        title: "Removed Chapter",
      },
    };
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(stateWith([row({ layout: staleLayout })], chapters.slice(0, 2)))
    );
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      error("Content image was placed before chapter 9 'Removed Chapter', but that chapter is missing")
    );
    const { context } = renderTab();
    await seedLibrary(context);
    const dialog = await openAttributes();
    expect(
      within(dialog).getByTestId("content-image-placement")
    ).toHaveValue("before-chapter");
    const chapterSelect = within(dialog).getByTestId(
      "content-image-placement-chapter"
    );
    expect(chapterSelect).toHaveValue("9");
    expect(
      within(chapterSelect).getByRole("option", { selected: true })
    ).toHaveTextContent(
      "contentImages.attributesDialog.placementChapterUnavailable"
    );
    fireEvent.change(
      within(dialog).getByTestId("content-image-attributes-description"),
      { target: { value: "Changed" } }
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
          anchor: "center",
          page_break: true,
          page_container: "printable-area" as const,
          page_fill: null,
          placement: {
            slot: "before-chapter",
            chapter: 9,
            title: "Removed Chapter",
          },
        }
      )
    );
    expect(
      await within(dialog).findByTestId("content-image-attributes-error")
    ).toHaveTextContent("that chapter is missing");
    expect(screen.getByTestId("content-images-error")).toHaveTextContent(
      "that chapter is missing"
    );
    expect(mockedToastError).toHaveBeenCalledWith(
      "Content image was placed before chapter 9 'Removed Chapter', but that chapter is missing"
    );
    expect(
      within(dialog).getByTestId("content-image-attributes-description")
    ).toHaveValue("Changed");
    expect(
      within(dialog).getByTestId("content-image-placement")
    ).toHaveValue("before-chapter");
    expect(
      within(dialog).getByTestId("content-image-placement-auto-note")
    ).toBeInTheDocument();
    expect(screen.getByTestId("content-image-usage-images/map.png")).toHaveTextContent(
      "contentImages.autoPlaced"
    );

    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-cancel")
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );
    const reopened = await openAttributes();
    expect(
      within(reopened).getByTestId("content-image-attributes-description")
    ).toHaveValue("Stale");
    expect(
      within(reopened).getByTestId("content-image-placement")
    ).toHaveValue("before-chapter");
    expect(
      within(reopened).getByTestId("content-image-placement-chapter")
    ).toHaveValue("9");
  });

  it("retains placement/note on core conflict error and clears dialog state on cancel", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(stateWith([row({ used: true })]))
    );
    mockedCommands.contentImagesSaveLayout.mockResolvedValue(
      error(
        "Content image 'images/map.png' is placed automatically by its page placement and cannot also be referenced in the manuscript"
      )
    );
    const { context } = renderTab();
    await seedLibrary(context);
    const dialog = await openAttributes();
    fireEvent.change(
      within(dialog).getByTestId("content-image-attributes-description"),
      { target: { value: "Conflict" } }
    );
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-page-break")
    );
    fireEvent.change(within(dialog).getByTestId("content-image-placement"), {
      target: { value: "after-dedication" },
    });
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );
    expect(
      await within(dialog).findByTestId("content-image-attributes-error")
    ).toHaveTextContent("cannot also be referenced");
    expect(
      within(dialog).getByTestId("content-image-placement")
    ).toHaveValue("after-dedication");
    expect(
      within(dialog).getByTestId("content-image-placement-auto-note")
    ).toHaveTextContent("contentImages.autoPlacedNote");
    expect(
      within(dialog).getByTestId("content-image-attributes-description")
    ).toHaveValue("Conflict");
    expect(screen.getByTestId("content-image-usage-images/map.png")).toHaveTextContent(
      "contentImages.used"
    );
    expect(
      screen.queryByTestId("content-image-auto-placed-images/map.png")
    ).not.toBeInTheDocument();

    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-cancel")
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );
    const reopened = await openAttributes();
    expect(
      within(reopened).getByTestId("content-image-attributes-description")
    ).toHaveValue("");
    expect(
      within(reopened).queryByTestId("content-image-placement")
    ).not.toBeInTheDocument();
  });

  it("locks placement controls while saving and refreshes from the core-returned placement", async () => {
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(stateWith([row()]))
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
    const dialog = await openAttributes();
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-page-break")
    );
    fireEvent.change(within(dialog).getByTestId("content-image-placement"), {
      target: { value: "before-chapter" },
    });
    fireEvent.click(
      within(dialog).getByTestId("content-image-attributes-save")
    );

    await waitFor(() =>
      expect(
        within(dialog).getByTestId("content-image-placement")
      ).toBeDisabled()
    );
    expect(
      within(dialog).getByTestId("content-image-placement-chapter")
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
      within(dialog).getByTestId("content-image-page-container")
    ).toBeDisabled();
    expect(
      within(dialog).getByTestId("content-image-page-fill")
    ).toBeDisabled();
    expect(within(dialog).queryAllByRole("radio")).toHaveLength(0);

    const sentinel = "[CORE-REFRESHED-PLACED]{.page-break}";
    await act(async () => {
      resolveSave(
        ok(
          stateWith([
            row({
              layout: {
                description: null,
                width: null,
                height: null,
                anchor: null,
                page_break: true,
                page_container: "full-page" as const,
                page_fill: null,
                placement: {
                  slot: "before-chapter",
                  chapter: 2,
                  title: "Chapter 1",
                },
              },
              syntax: sentinel,
            }),
          ])
        )
      );
    });
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-attributes-dialog")
      ).not.toBeInTheDocument()
    );
    expect(screen.getByTestId("content-image-syntax-images/map.png")).toHaveTextContent(
      sentinel
    );
    expect(
      screen.getByTestId("content-image-auto-placed-images/map.png")
    ).toHaveTextContent("contentImages.autoPlacedNote");
    const reopened = await openAttributes();
    expect(
      within(reopened).getByTestId("content-image-placement")
    ).toHaveValue("before-chapter");
    expect(
      within(reopened).getByTestId("content-image-placement-chapter")
    ).toHaveValue("2");
  });

  it("renders Auto-placed badge/note for a placed row and leaves non-placed Used rows unchanged", async () => {
    const placedLayout: ContentImageLayoutSettings = {
      description: "Placed",
      width: "50%",
      height: null,
      anchor: null,
      page_break: true,
      page_container: "printable-area" as const,
      page_fill: null,
      placement: { slot: "after-dedication" },
    };
    mockedCommands.contentImagesState.mockResolvedValue(
      ok(
        stateWith([
          row({
            relative_path: "images/placed.png",
            path: "/library/alpha/images/placed.png",
            used: false,
            layout: placedLayout,
            syntax: "[CORE-PLACED-INLINE]{width=50% .page-break}",
          }),
          row({
            relative_path: "images/used.png",
            path: "/library/alpha/images/used.png",
            used: true,
          }),
        ])
      )
    );
    const { context } = renderTab();
    await seedLibrary(context);
    await screen.findByTestId("content-images-list");

    expect(
      screen.getByTestId("content-image-usage-images/placed.png")
    ).toHaveTextContent("contentImages.autoPlaced");
    expect(
      screen.getByTestId("content-image-auto-placed-images/placed.png")
    ).toHaveTextContent("contentImages.autoPlacedNote");
    expect(
      screen.getByTestId("content-image-syntax-images/placed.png")
    ).toHaveTextContent("[CORE-PLACED-INLINE]{width=50% .page-break}");
    expect(screen.getByTestId("content-image-row-images/placed.png")).toHaveAttribute(
      "data-used",
      "false"
    );
    expect(
      screen.getByTestId("content-image-usage-images/used.png")
    ).toHaveTextContent("contentImages.used");
    expect(
      screen.queryByTestId("content-image-auto-placed-images/used.png")
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByTestId("content-image-copy-images/placed.png"));
    await waitFor(() =>
      expect(vi.mocked(navigator.clipboard.writeText)).toHaveBeenCalledWith(
        "[CORE-PLACED-INLINE]{width=50% .page-break}"
      )
    );
  });
});
