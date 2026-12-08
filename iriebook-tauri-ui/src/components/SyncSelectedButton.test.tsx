import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, waitFor, cleanup, act, fireEvent } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import * as React from "react";
import { SyncSelectedButton } from "./SyncSelectedButton";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { BuildReportProvider } from "../contexts/BuildReportContext";
import { setBooks, setCurrentBookMode } from "../contexts/actions";
import { commands, events } from "../bindings";
import type { BookInfo, BuildReportView, GoogleDocsBatchSyncEvent } from "../bindings";

vi.mock("sonner", () => ({
  toast: {
    success: vi.fn(),
    warning: vi.fn(),
    error: vi.fn(),
  },
}));

const mockedCommands = vi.mocked(commands);
const mockedEvents = vi.mocked(events);

function createLinkedBook(name: string): BookInfo {
  return {
    path: `/books/${name}.md` as any,
    display_name: name,
    selected: true,
    cover_image_path: null,
    metadata: null,
    google_docs_sync_info: {
      "google-doc-id": `doc-${name}`,
      "sync-status": "synced",
    },
    git_changed_files: [],
  };
}

function blockedReport(bookName: string): BuildReportView {
  return {
    book_path: `/books/${bookName}.md`,
    book_name: bookName,
    source: "google_docs",
    requested: { embed_cover: true, epub: true, pdf: false, azw3: false },
    produced: [],
    outcome: {
      status: "blocked",
      findings: [
        {
          kind: "unmatched_double_quote",
          role: "opening",
          line: 4,
          column: 10,
          context: `She said "wait`,
          context_mark_offset: 9,
          mark: '"',
        },
      ],
    },
    message: "Ebook not generated",
    word_stats: null,
    output_path: null,
  };
}

// Wrapper that seeds the AppContext with books in multi-select mode
function TestHarness({ books }: { books: BookInfo[] }) {
  const { dispatch } = useAppContext();
  React.useEffect(() => {
    dispatch(setCurrentBookMode(false));
    dispatch(setBooks(books));
  }, [books, dispatch]);
  return null;
}

function renderSyncSelected(books: BookInfo[]) {
  const onBookUpdated = vi.fn();
  render(
    <AppProvider>
      <BuildReportProvider>
        <TestHarness books={books} />
        <SyncSelectedButton books={books} onBookUpdated={onBookUpdated} />
      </BuildReportProvider>
    </AppProvider>
  );
  return { onBookUpdated };
}

describe("SyncSelectedButton", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    vi.useFakeTimers({ shouldAdvanceTime: true });
  });

  afterEach(() => {
    vi.useRealTimers();
    cleanup();
  });

  describe("batch sync auth check", () => {
    it("triggers auth wizard instead of batch sync when not authenticated", async () => {
      // Reproduce the bug: token lost after system change, books still linked.
      // googleCheckAuth returns false => must show the auth wizard, not fail silently.
      mockedCommands.googleCheckAuth.mockResolvedValueOnce({
        status: "ok",
        data: false,
      });
      // Simulate the user not completing auth yet (cancelled) so the wizard
      // gates the sync: auth must be attempted before any sync runs.
      mockedCommands.googleAuthStart.mockResolvedValueOnce({
        status: "error",
        error: "Authentication cancelled",
      });

      const linkedBooks = [createLinkedBook("Alpha"), createLinkedBook("Beta")];
      renderSyncSelected(linkedBooks);

      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });

      // Wait for books to be seeded into context, then click the sync button
      const syncButton = await screen.findByTestId("sync-selected-button");
      await user.click(syncButton);

      // Auth wizard dialog should appear
      await waitFor(() => {
        expect(screen.getByTestId("google-auth-dialog")).toBeInTheDocument();
      });

      // The auth flow must have been triggered (the bug never called it)
      await waitFor(() => {
        expect(mockedCommands.googleAuthStart).toHaveBeenCalledTimes(1);
      });

      // ...and the batch sync must NOT run until auth completes
      expect(mockedCommands.googleSyncSelected).not.toHaveBeenCalled();
    });

    it("proceeds with batch sync when already authenticated", async () => {
      mockedCommands.googleCheckAuth.mockResolvedValueOnce({
        status: "ok",
        data: true,
      });
      mockedCommands.googleSyncSelected.mockResolvedValueOnce({
        status: "ok",
        data: null,
      });

      const linkedBooks = [createLinkedBook("Alpha"), createLinkedBook("Beta")];
      renderSyncSelected(linkedBooks);

      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });

      const syncButton = await screen.findByTestId("sync-selected-button");
      await user.click(syncButton);

      await waitFor(() => {
        expect(mockedCommands.googleSyncSelected).toHaveBeenCalledTimes(1);
      });

      // Auth wizard must not appear when already authenticated
      expect(screen.queryByTestId("google-auth-dialog")).not.toBeInTheDocument();
      expect(mockedCommands.googleAuthStart).not.toHaveBeenCalled();
    });

    it("triggers auth wizard when auth check throws", async () => {
      // Defensive: if the auth check itself errors, fall back to the wizard.
      mockedCommands.googleCheckAuth.mockRejectedValueOnce(new Error("network"));
      mockedCommands.googleAuthStart.mockResolvedValueOnce({
        status: "error",
        error: "Authentication cancelled",
      });

      const linkedBooks = [createLinkedBook("Alpha")];
      renderSyncSelected(linkedBooks);

      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });

      const syncButton = await screen.findByTestId("sync-selected-button");
      await user.click(syncButton);

      await waitFor(() => {
        expect(mockedCommands.googleAuthStart).toHaveBeenCalledTimes(1);
      });
      expect(mockedCommands.googleSyncSelected).not.toHaveBeenCalled();
    });

    it("resumes batch sync after auth completes successfully", async () => {
      // The full happy path: token expired -> wizard -> user authenticates -> sync runs.
      mockedCommands.googleCheckAuth.mockResolvedValueOnce({
        status: "ok",
        data: false,
      });
      mockedCommands.googleAuthStart.mockResolvedValueOnce({
        status: "ok",
        data: null,
      });
      mockedCommands.googleSyncSelected.mockResolvedValueOnce({
        status: "ok",
        data: null,
      });

      const linkedBooks = [createLinkedBook("Alpha")];
      renderSyncSelected(linkedBooks);

      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });

      const syncButton = await screen.findByTestId("sync-selected-button");
      await user.click(syncButton);

      // Auth runs first, then sync resumes after success
      await waitFor(() => {
        expect(mockedCommands.googleAuthStart).toHaveBeenCalledTimes(1);
      });
      await waitFor(() => {
        expect(mockedCommands.googleSyncSelected).toHaveBeenCalledTimes(1);
      });
    });
  });

  // Keep the act() import meaningful for future async state assertions
  it("renders without crashing", async () => {
    mockedCommands.googleCheckAuth.mockResolvedValue({
      status: "ok",
      data: true,
    });
    renderSyncSelected([createLinkedBook("Solo")]);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(await screen.findByTestId("sync-selected-button")).toBeInTheDocument();
  });

  it("keeps one batch subscription so the second blocked report is not lost", async () => {
    const books = [createLinkedBook("First"), createLinkedBook("Second")];
    let listener: ((event: { payload: GoogleDocsBatchSyncEvent }) => void) | null =
      null;
    mockedEvents.googleDocsBatchSyncUpdateEvent.listen = vi.fn(
      (callback: any) => {
        listener = callback;
        return Promise.resolve(() => {
          listener = null;
        });
      }
    ) as any;

    const tree = (onBookUpdated: () => void) => (
      <AppProvider>
        <BuildReportProvider>
          <TestHarness books={books} />
          <SyncSelectedButton books={books} onBookUpdated={onBookUpdated} />
        </BuildReportProvider>
      </AppProvider>
    );

    const { rerender } = render(tree(vi.fn()));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });

    const emitBlocked = async (bookName: string) => {
      await act(async () => {
        listener?.({
          payload: {
            type: "completed",
            book_index: 0,
            book_name: bookName,
            outcome: {
              status: "downloaded",
              report: blockedReport(bookName),
            },
          },
        });
      });
    };

    await emitBlocked("First");
    expect(screen.getByTestId("build-report-dialog")).toHaveTextContent("First");

    // Showing a report re-renders the panel through context. A fresh callback
    // identity must not tear down the event subscription between completed events.
    rerender(tree(vi.fn()));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });

    await emitBlocked("Second");

    fireEvent.click(screen.getByTestId("build-report-close"));
    expect(screen.getByTestId("build-report-dialog")).toHaveTextContent("Second");
    expect(
      mockedEvents.googleDocsBatchSyncUpdateEvent.listen
    ).toHaveBeenCalledTimes(1);
  });
});
