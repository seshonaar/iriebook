import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { toast } from "sonner";
import { commands, type BookInfo, type DiffComparison } from "../bindings";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { BuildReportProvider } from "../contexts/BuildReportContext";
import { BookItem } from "./BookItem";

vi.mock("sonner", () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
    info: vi.fn(),
  },
}));

const mockedCommands = vi.mocked(commands);
const mockedToastError = vi.mocked(toast.error);
const mockedToastInfo = vi.mocked(toast.info);

function mockComparison(): DiffComparison {
  return {
    left_display_name: "HEAD",
    right_display_name: "Working Directory",
    diff: {
      segments: [{ segment_type: "added", text: "Changed", context_header: null }],
      stats: { added: 1, removed: 0, unchanged: 0 },
    },
  };
}

const changedEdition: BookInfo = {
  identity: {
    type: "translation",
    edition_id: "edition-1",
    source_id: "source-1",
    name: "English",
    source_language: "ro",
    target_language: "en",
    source_path: "/library/story/story.md",
    issues: [],
  },
  path: "/library/story/translations/english/manuscript.md" as any,
  display_name: "English",
  selected: false,
  cover_image_path: null,
  metadata: null,
  google_docs_sync_info: null,
  git_changed_files: ["chapters.json", ".iriebook/translation/snapshots/abc.md"],
};

const changedOriginal: BookInfo = {
  identity: { type: "original", source_id: "source-1", issues: [] },
  path: "/library/story/story.md" as any,
  display_name: "Story",
  selected: false,
  cover_image_path: null,
  metadata: null,
  google_docs_sync_info: null,
  git_changed_files: ["metadata.yaml"],
};

function Harness({ books }: { books: BookInfo[] }) {
  const { state } = useAppContext();
  return (
    <>
      <ul>
        {books.map((book, index) => (
          <BookItem
            key={book.path}
            book={book}
            index={index}
            workspaceRoot="/library"
            isViewed={false}
            onToggle={() => {}}
            onTogglePin={() => {}}
            onView={() => {}}
            onBookDeleted={() => {}}
            onBookUpdated={() => {}}
          />
        ))}
      </ul>
      <div data-testid="open-tabs">
        {state.openDiffTabs.map((tab) => `${tab.title}:${tab.filePath}`).join("|")}
      </div>
    </>
  );
}

describe("BookItem local virtual-book acceptance", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mockedCommands.gitGetLocalDiffs = vi.fn().mockResolvedValue({
      status: "ok",
      data: [
        {
          file_path: "library/story/translations/english/manuscript.md",
          display_name: "English",
          comparison: mockComparison(),
        },
      ],
    }) as any;
  });

  afterEach(cleanup);

  it("shows the pencil for snapshot-only edition changes and opens only its virtual tab", async () => {
    render(
      <AppProvider>
        <BuildReportProvider>
          <Harness books={[changedEdition]} />
        </BuildReportProvider>
      </AppProvider>,
    );

    const pencil = screen.getByRole("button", { name: "books.list.viewLocalChanges" });
    expect(pencil).toBeEnabled();
    fireEvent.click(pencil);

    await waitFor(() => {
      expect(screen.getByTestId("open-tabs")).toHaveTextContent(
        "English (Local):library/story/translations/english/manuscript.md",
      );
    });
    expect(mockedCommands.gitGetLocalDiffs).toHaveBeenCalledWith("/library");
    expect(screen.getByTestId("open-tabs")).not.toHaveTextContent(".iriebook");
    expect(screen.getByTestId("open-tabs")).not.toHaveTextContent("snapshots");
    expect(mockedToastInfo).not.toHaveBeenCalled();
    expect(mockedToastError).not.toHaveBeenCalled();
  });

  it("opens one local tab per affected edition and book from one command result", async () => {
    mockedCommands.gitGetLocalDiffs = vi.fn().mockResolvedValue({
      status: "ok",
      data: [
        {
          file_path: "library/story/translations/english/manuscript.md",
          display_name: "English",
          comparison: mockComparison(),
        },
        {
          file_path: "library/story/story.md",
          display_name: null,
          comparison: mockComparison(),
        },
      ],
    }) as any;

    render(
      <AppProvider>
        <BuildReportProvider>
          <Harness books={[changedEdition, changedOriginal]} />
        </BuildReportProvider>
      </AppProvider>,
    );

    const pencils = screen.getAllByRole("button", { name: "books.list.viewLocalChanges" });
    expect(pencils).toHaveLength(2);
    fireEvent.click(pencils[1]);

    await waitFor(() => {
      expect(screen.getByTestId("open-tabs")).toHaveTextContent(
        "English (Local):library/story/translations/english/manuscript.md|story.md (Local):library/story/story.md",
      );
    });
    expect(mockedCommands.gitGetLocalDiffs).toHaveBeenCalledTimes(1);
  });

  it("reports an empty local diff result as an info toast and opens no tabs", async () => {
    mockedCommands.gitGetLocalDiffs = vi.fn().mockResolvedValue({
      status: "ok",
      data: [],
    }) as any;

    render(
      <AppProvider>
        <BuildReportProvider>
          <Harness books={[changedEdition]} />
        </BuildReportProvider>
      </AppProvider>,
    );

    fireEvent.click(screen.getByRole("button", { name: "books.list.viewLocalChanges" }));

    await waitFor(() => {
      expect(mockedToastInfo).toHaveBeenCalledWith("books.list.noManuscriptChanges");
    });
    expect(screen.getByTestId("open-tabs")).toHaveTextContent("");
    expect(mockedToastError).not.toHaveBeenCalled();
  });

  it("reports a local diff failure as an error toast and opens no tabs", async () => {
    mockedCommands.gitGetLocalDiffs = vi.fn().mockResolvedValue({
      status: "error",
      error: "Invalid editorial state chapters.json",
    }) as any;

    render(
      <AppProvider>
        <BuildReportProvider>
          <Harness books={[changedEdition]} />
        </BuildReportProvider>
      </AppProvider>,
    );

    fireEvent.click(screen.getByRole("button", { name: "books.list.viewLocalChanges" }));

    await waitFor(() => {
      expect(mockedToastError).toHaveBeenCalledWith(
        "books.list.localDiffFailed",
        expect.objectContaining({ description: "Invalid editorial state chapters.json" }),
      );
    });
    expect(screen.getByTestId("open-tabs")).toHaveTextContent("");
    expect(mockedToastInfo).not.toHaveBeenCalled();
  });
});
