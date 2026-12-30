//! Independent acceptance for Content images mutation interactions through the
//! real shared application context: multi-select import, per-conflict
//! overwrite/skip decisions with apply-to-all and cancel, replace in place,
//! rename/delete used warnings, errors, and busy behavior.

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

function row(
  relative: string,
  width: number,
  height: number,
  byteSize: number,
  revision: string,
  used: boolean
): ContentImageRow {
  return {
    relative_path: relative,
    path: `/library/alpha/${relative}`,
    width_px: width,
    height_px: height,
    byte_size: byteSize,
    revision,
    used,
    layout: {
      description: null,
      width: null,
      height: null,
      anchor: null,
      page_break: false,
      page_container: "printable-area" as const,
      page_fill: null,
      placement: null,
    },
    syntax: `[IMAGE: ${relative}]`,
  };
}

function catalog(): ContentImagesState {
  return {
    images: [
      row("images/map.png", 640, 320, 2048, "42", true),
      row("images/vector.svg", 0, 0, 512, "7", false),
    ],
    chapters: [],
    has_dedication: false,
  };
}

function withChart(revision = "90"): ContentImagesState {
  return {
    images: [
      ...catalog().images,
      row("images/chart.jpg", 320, 180, 1024, revision, false),
    ],
    chapters: [],
    has_dedication: false,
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

describe("Content images mutation acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    for (const command of [
      mockedCommands.contentImagesState,
      mockedCommands.contentImagesImport,
      mockedCommands.contentImagesReplace,
      mockedCommands.contentImagesRename,
      mockedCommands.contentImagesDelete,
      mockedCommands.selectFiles,
      mockedCommands.selectFile,
    ]) {
      command.mockReset();
    }
    mockedCommands.contentImagesState.mockResolvedValue(ok(catalog()));
  });

  afterEach(cleanup);

  it("imports multiple selected images with no conflicts and accepts uppercase JPEG names", async () => {
    const sources = ["/incoming/map.png", "/incoming/Chart.JPG"];
    const updated = withChart("91");
    mockedCommands.selectFiles.mockResolvedValue(ok(sources));
    mockedCommands.contentImagesImport.mockResolvedValue(
      ok({
        status: "completed" as const,
        state: updated,
        imported: 1,
        overwritten: 1,
        skipped: 0,
      })
    );
    const { context } = renderTab();
    await seedLibrary(context);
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
    expect(
      await screen.findByTestId("content-image-row-images/chart.jpg")
    ).toBeInTheDocument();
    expect(screen.queryByTestId("content-image-import-dialog")).not.toBeInTheDocument();
    expect(mockedToastSuccess).toHaveBeenCalledWith("contentImages.imported");

    mockedCommands.selectFiles.mockResolvedValue(ok([]));
    fireEvent.click(screen.getByTestId("content-images-import"));
    await waitFor(() =>
      expect(mockedCommands.selectFiles).toHaveBeenCalledTimes(2)
    );
    expect(mockedCommands.contentImagesImport).toHaveBeenCalledTimes(1);
    expect(mockedToastSuccess).toHaveBeenCalledTimes(1);
  });

  it("collects every conflict decision before sending them together and ignores cancel", async () => {
    const sources = ["/incoming/map.png", "/incoming/vector.svg"];
    const conflicts = [
      { source_path: sources[0], file_name: "map.png", relative_path: "images/map.png" },
      { source_path: sources[1], file_name: "vector.svg", relative_path: "images/vector.svg" },
    ];
    mockedCommands.selectFiles.mockResolvedValue(ok(sources));
    mockedCommands.contentImagesImport
      .mockResolvedValueOnce(
        ok({ status: "needs_decisions" as const, conflicts })
      )
      .mockResolvedValueOnce(
        ok({
          status: "completed" as const,
          state: catalog(),
          imported: 0,
          overwritten: 1,
          skipped: 1,
        })
      );
    const { context } = renderTab();
    await seedLibrary(context);
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-images-import"));
    const dialog = await screen.findByTestId("content-image-import-dialog");
    expect(dialog).toHaveAttribute("data-conflict", "images/map.png");
    expect(
      screen.getByTestId("content-image-import-conflict")
    ).toHaveTextContent("contentImages.importConflict.description");
    expect(
      screen.getByTestId("content-image-import-progress")
    ).toHaveTextContent("contentImages.importConflict.progress");
    expect(mockedCommands.contentImagesImport).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByTestId("content-image-import-skip"));
    await waitFor(() =>
      expect(screen.getByTestId("content-image-import-dialog")).toHaveAttribute(
        "data-conflict",
        "images/vector.svg"
      )
    );
    expect(
      mockedCommands.contentImagesImport
    ).toHaveBeenCalledTimes(1);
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
      expect(
        screen.queryByTestId("content-image-import-dialog")
      ).not.toBeInTheDocument()
    );
    expect(mockedToastSuccess).toHaveBeenCalledWith("contentImages.imported");
  });

  it("applies one conflict decision to all remaining conflicts and cancel writes nothing", async () => {
    const sources = ["/incoming/map.png", "/incoming/vector.svg"];
    const conflicts = [
      { source_path: sources[0], file_name: "map.png", relative_path: "images/map.png" },
      { source_path: sources[1], file_name: "vector.svg", relative_path: "images/vector.svg" },
    ];
    mockedCommands.selectFiles.mockResolvedValue(ok(sources));
    mockedCommands.contentImagesImport
      .mockResolvedValueOnce(ok({ status: "needs_decisions" as const, conflicts }))
      .mockResolvedValueOnce(
        ok({
          status: "completed" as const,
          state: catalog(),
          imported: 0,
          overwritten: 2,
          skipped: 0,
        })
      );
    const { context } = renderTab();
    await seedLibrary(context);
    await screen.findByTestId("content-images-list");

    fireEvent.click(screen.getByTestId("content-images-import"));
    await screen.findByTestId("content-image-import-dialog");
    const applyAll = screen.getByTestId(
      "content-image-import-apply-all"
    ) as HTMLInputElement;
    fireEvent.click(applyAll);
    expect(applyAll).toBeChecked();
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
    expect(mockedCommands.contentImagesImport).toHaveBeenCalledTimes(2);
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-import-dialog")
      ).not.toBeInTheDocument()
    );

    mockedCommands.contentImagesImport.mockReset();
    mockedCommands.contentImagesImport.mockResolvedValue(
      ok({ status: "needs_decisions" as const, conflicts: [conflicts[0]] })
    );
    fireEvent.click(screen.getByTestId("content-images-import"));
    await screen.findByTestId("content-image-import-dialog");
    expect(
      screen.getByTestId("content-image-import-apply-all")
    ).not.toBeChecked();
    fireEvent.click(screen.getByTestId("content-image-import-cancel"));
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-import-dialog")
      ).not.toBeInTheDocument()
    );
    expect(mockedCommands.contentImagesImport).toHaveBeenCalledTimes(1);
  });

  it("replaces image contents in place, sends picker filters, and skips cancelled picks", async () => {
    mockedCommands.selectFile.mockResolvedValue(ok("/incoming/replacement.png"));
    mockedCommands.contentImagesReplace.mockResolvedValue(
      ok({
        images: [
          {
            ...catalog().images[0],
            width_px: 800,
            height_px: 400,
            revision: "99",
          },
          catalog().images[1],
        ],
        chapters: [],
        has_dedication: false,
      })
    );
    const { context } = renderTab();
    await seedLibrary(context);
    await screen.findByTestId("content-images-list");

    fireEvent.click(
      screen.getByTestId("content-image-replace-images/map.png")
    );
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
      expect(
        screen.getByTestId("content-image-thumbnail-images/map.png")
      ).toHaveAttribute(
        "src",
        "file:///library/alpha/images/map.png?v=99"
      )
    );
    expect(
      screen.getByTestId("content-image-facts-images/map.png")
    ).toHaveTextContent("800 × 400 · 2 KB");
    expect(mockedToastSuccess).toHaveBeenCalledWith("contentImages.replaced");

    mockedCommands.selectFile.mockResolvedValue(ok(null));
    mockedCommands.contentImagesReplace.mockClear();
    fireEvent.click(
      screen.getByTestId("content-image-replace-images/vector.svg")
    );
    await waitFor(() =>
      expect(mockedCommands.selectFile).toHaveBeenCalledTimes(2)
    );
    expect(mockedCommands.contentImagesReplace).not.toHaveBeenCalled();

    mockedCommands.selectFile.mockResolvedValue(ok("/incoming/wrong.jpg"));
    mockedCommands.contentImagesReplace.mockResolvedValue({
      status: "error",
      error: "Replacement image format must match the existing image format for images/vector.svg",
    });
    fireEvent.click(
      screen.getByTestId("content-image-replace-images/vector.svg")
    );
    expect(await screen.findByTestId("content-images-error")).toHaveTextContent(
      "format must match"
    );
    expect(
      screen.getByTestId("content-image-row-images/vector.svg")
    ).toBeInTheDocument();
    expect(mockedToastError).toHaveBeenCalledWith(
      "Replacement image format must match the existing image format for images/vector.svg"
    );
  });

  it("renames used with a reference warning and unused without it, keeping the row on error", async () => {
    const renamed = {
      images: [
        {
          ...catalog().images[0],
          relative_path: "images/atlas.png",
          path: "/library/alpha/images/atlas.png",
          syntax: "[IMAGE: images/atlas.png]",
          used: false,
        },
        catalog().images[1],
      ],
      chapters: [],
      has_dedication: false,
    };
    mockedCommands.contentImagesRename.mockResolvedValue(ok(renamed));
    const { context } = renderTab();
    await seedLibrary(context);
    await screen.findByTestId("content-images-list");

    fireEvent.click(
      screen.getByTestId("content-image-rename-images/map.png")
    );
    const usedDialog = await screen.findByTestId("prompt-dialog");
    expect(usedDialog).toHaveTextContent("contentImages.renameDescription");
    expect(usedDialog).toHaveTextContent(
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
    expect(
      await screen.findByTestId("content-image-row-images/atlas.png")
    ).toBeInTheDocument();
    expect(
      screen.queryByTestId("content-image-row-images/map.png")
    ).not.toBeInTheDocument();
    expect(mockedToastSuccess).toHaveBeenCalledWith("contentImages.renamed");

    mockedCommands.contentImagesRename.mockResolvedValueOnce({
      status: "error",
      error: "An image named 'taken.png' already exists",
    });
    fireEvent.click(
      screen.getByTestId("content-image-rename-images/vector.svg")
    );
    const unusedDialog = await screen.findByTestId("prompt-dialog");
    expect(unusedDialog).toHaveTextContent("contentImages.renameDescription");
    expect(unusedDialog).not.toHaveTextContent(
      "contentImages.renameUsedWarning"
    );
    fireEvent.change(screen.getByTestId("prompt-dialog-input"), {
      target: { value: "taken.png" },
    });
    fireEvent.click(screen.getByTestId("prompt-dialog-submit"));
    await waitFor(() =>
      expect(mockedCommands.contentImagesRename).toHaveBeenLastCalledWith(
        "/library/alpha/manuscript.md",
        "images/vector.svg",
        "taken.png"
      )
    );
    expect(
      await screen.findByTestId("content-images-error")
    ).toHaveTextContent("already exists");
    expect(
      screen.getByTestId("content-image-row-images/vector.svg")
    ).toBeInTheDocument();
    expect(mockedToastError).toHaveBeenCalledWith(
      "An image named 'taken.png' already exists"
    );

    fireEvent.click(
      screen.getByTestId("content-image-rename-images/vector.svg")
    );
    await screen.findByTestId("prompt-dialog");
    fireEvent.change(screen.getByTestId("prompt-dialog-input"), {
      target: { value: "   " },
    });
    expect(screen.getByTestId("prompt-dialog-submit")).toBeDisabled();
  });

  it("confirms deletion with a used warning, supports cancel, and keeps rows on failure", async () => {
    mockedCommands.contentImagesDelete
      .mockResolvedValueOnce(ok({ images: [catalog().images[1]], chapters: [], has_dedication: false }))
      .mockResolvedValueOnce({
        status: "error",
        error: "Content image problem: permission denied",
      });
    const { context } = renderTab();
    await seedLibrary(context);
    await screen.findByTestId("content-images-list");

    fireEvent.click(
      screen.getByTestId("content-image-delete-images/map.png")
    );
    let dialog = await screen.findByTestId("confirm-dialog");
    expect(dialog).toHaveTextContent("contentImages.deleteUsedTitle");
    expect(dialog).toHaveTextContent(
      "contentImages.deleteUsedDescription"
    );
    fireEvent.click(screen.getByTestId("confirm-dialog-cancel"));
    await waitFor(() =>
      expect(screen.queryByTestId("confirm-dialog")).not.toBeInTheDocument()
    );
    expect(mockedCommands.contentImagesDelete).not.toHaveBeenCalled();

    fireEvent.click(
      screen.getByTestId("content-image-delete-images/map.png")
    );
    await screen.findByTestId("confirm-dialog");
    fireEvent.click(screen.getByTestId("confirm-dialog-confirm"));
    await waitFor(() =>
      expect(mockedCommands.contentImagesDelete).toHaveBeenCalledWith(
        "/library/alpha/manuscript.md",
        "images/map.png"
      )
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("content-image-row-images/map.png")
      ).not.toBeInTheDocument()
    );
    expect(mockedToastSuccess).toHaveBeenCalledWith("contentImages.deleted");

    fireEvent.click(
      screen.getByTestId("content-image-delete-images/vector.svg")
    );
    dialog = await screen.findByTestId("confirm-dialog");
    expect(dialog).toHaveTextContent("contentImages.deleteTitle");
    expect(dialog).toHaveTextContent("contentImages.deleteDescription");
    expect(dialog).not.toHaveTextContent("contentImages.deleteUsedTitle");
    fireEvent.click(screen.getByTestId("confirm-dialog-confirm"));
    await waitFor(() =>
      expect(mockedCommands.contentImagesDelete).toHaveBeenLastCalledWith(
        "/library/alpha/manuscript.md",
        "images/vector.svg"
      )
    );
    expect(
      await screen.findByTestId("content-images-error")
    ).toHaveTextContent("permission denied");
    expect(
      screen.getByTestId("content-image-row-images/vector.svg")
    ).toBeInTheDocument();
    expect(mockedToastError).toHaveBeenCalledWith(
      "Content image problem: permission denied"
    );
  });

  it("disables import and row mutation actions while an operation is in flight", async () => {
    let resolveImport!: (
      value: Awaited<ReturnType<typeof commands.contentImagesImport>>
    ) => void;
    mockedCommands.selectFiles.mockResolvedValue(
      ok(["/incoming/map.png"])
    );
    mockedCommands.contentImagesImport.mockReturnValueOnce(
      new Promise((resolve) => {
        resolveImport = resolve;
      })
    );
    const { context } = renderTab();
    await seedLibrary(context);
    await screen.findByTestId("content-images-list");

    const importButton = screen.getByTestId("content-images-import");
    fireEvent.click(importButton);
    await waitFor(() =>
      expect(mockedCommands.contentImagesImport).toHaveBeenCalledTimes(1)
    );
    expect(importButton).toBeDisabled();
    for (const action of ["rename", "replace", "delete"]) {
      expect(
        screen.getByTestId(`content-image-${action}-images/map.png`)
      ).toBeDisabled();
    }
    resolveImport(
      ok({
        status: "completed" as const,
        state: catalog(),
        imported: 1,
        overwritten: 0,
        skipped: 0,
      })
    );
    await waitFor(() =>
      expect(screen.getByTestId("content-images-import")).toBeEnabled()
    );
    for (const action of ["rename", "replace", "delete"]) {
      expect(
        screen.getByTestId(`content-image-${action}-images/map.png`)
      ).toBeEnabled();
    }
    expect(screen.getByTestId("content-image-row-images/map.png")).toBeInTheDocument();
    expect(within(screen.getByTestId("content-images-list")).getAllByRole("article")).toHaveLength(2);
  });
});
