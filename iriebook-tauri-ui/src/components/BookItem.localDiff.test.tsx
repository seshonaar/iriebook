import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { toast } from "sonner";
import { commands, type BookInfo, type DiffComparison } from "../bindings";
import { AppProvider, useAppContext } from "../contexts/AppContext";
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

function mockComparison(): DiffComparison {
  return {
    left_display_name: "HEAD",
    right_display_name: "Working Directory",
    diff: {
      segments: [
        { segment_type: "added", text: "Changed", context_header: null },
      ],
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
  git_changed_files: [".iriebook/translation/snapshots/abc.md"],
};

function Harness() {
  const { state } = useAppContext();
  return (
    <>
      <ul>
        <BookItem
          book={changedEdition}
          index={0}
          workspaceRoot="/library"
          isViewed={false}
          onToggle={() => {}}
          onTogglePin={() => {}}
          onView={() => {}}
          onBookDeleted={() => {}}
          onBookUpdated={() => {}}
        />
      </ul>
      <div data-testid="open-tabs">
        {state.openDiffTabs.map((tab) => tab.title).join("|")}
      </div>
    </>
  );
}

describe("BookItem local changes", () => {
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

  it("enables the pencil for snapshot-only changes and opens the virtual book", async () => {
    render(
      <AppProvider>
        <Harness />
      </AppProvider>
    );

    const pencil = screen.getByRole("button", { name: "books.list.viewLocalChanges" });
    expect(pencil).not.toBeDisabled();
    fireEvent.click(pencil);
    await waitFor(() => {
      expect(screen.getByTestId("open-tabs")).toHaveTextContent("English (Local)");
    });
  });

  it("reports local diff failures as a toast", async () => {
    mockedCommands.gitGetLocalDiffs = vi.fn().mockResolvedValue({
      status: "error",
      error: "snapshot missing",
    }) as any;

    render(
      <AppProvider>
        <Harness />
      </AppProvider>
    );

    fireEvent.click(
      screen.getByRole("button", { name: "books.list.viewLocalChanges" })
    );
    await waitFor(() => {
      expect(mockedToastError).toHaveBeenCalledWith(
        "books.list.localDiffFailed",
        expect.objectContaining({ description: "snapshot missing" })
      );
    });
  });
});
