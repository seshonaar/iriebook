import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { renderHook, act, cleanup, screen } from "@testing-library/react";
import { useProcessingEvents } from "./useProcessingEvents";
import { useAppContext } from "../contexts/AppContext";
import { setCoverStatus } from "../contexts/actions";
import { AppProvider } from "../contexts/AppContext";
import { BuildReportProvider } from "../contexts/BuildReportContext";
import { commands, events, type BuildReportView } from "../bindings";
import React from "react";

const mockedCommands = vi.mocked(commands);
const mockedEvents = vi.mocked(events);

function buildReport(outcome: BuildReportView["outcome"]): BuildReportView {
  return {
    book_path: "/books/book.md",
    book_name: "Book",
    source: "local",
    requested: { embed_cover: true, epub: true, pdf: false, azw3: false },
    produced: outcome.status === "built" ? ["epub"] : [],
    outcome,
    message: "Ebook not generated: Unbalanced quotes",
    word_stats: null,
    output_path: null,
  };
}

describe("useProcessingEvents - Cover Cache Invalidation", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    cleanup();
  });

  it("clears context cover status when BookListChangedEvent is received", async () => {
    // Set up mock to capture event callback
    let bookListChangedCallback: any;
    mockedEvents.bookListChangedEvent.listen = vi.fn((callback: any) => {
      bookListChangedCallback = callback;
      return Promise.resolve(() => {});
    }) as any;

    // Mock the cover reload event listener
    mockedEvents.coverReloadEvent = {
      listen: vi.fn(() => Promise.resolve(() => {})),
    } as any;

    // Mock scanBooks to avoid network calls
    mockedCommands.scanBooks.mockResolvedValueOnce({
      status: "ok",
      data: [],
    });

    // Combined hook that uses both context and events
    function useCombinedHook() {
      const context = useAppContext();
      useProcessingEvents();
      return context;
    }

    const wrapper = ({ children }: { children: React.ReactNode }) => (
      <AppProvider>
        <BuildReportProvider>{children}</BuildReportProvider>
      </AppProvider>
    );

    const { result } = renderHook(() => useCombinedHook(), { wrapper });

    // Set a cover status in context
    act(() => {
      result.current.dispatch(
        setCoverStatus("/books/book1/cover.jpg", {
          type: "ready",
          data_url: "data:image/png;base64,test",
          width: 100,
          height: 150,
        })
      );
    });

    // Verify cover is in context
    expect(result.current.state.coverStatus["/books/book1/cover.jpg"]).toBeDefined();

    // Trigger BookListChangedEvent
    await act(async () => {
      if (bookListChangedCallback) {
        await bookListChangedCallback({ payload: {} });
      }
    });

    // Assertion: Cover status should be cleared after BookListChangedEvent
    expect(result.current.state.coverStatus["/books/book1/cover.jpg"]).toBeUndefined();
  });
});

describe("useProcessingEvents - batch outcome", () => {
  afterEach(() => {
    cleanup();
  });

  function renderWithProcessingListener() {
    let processingCallback: any;
    mockedEvents.processingUpdateEvent.listen = vi.fn((callback: any) => {
      processingCallback = callback;
      return Promise.resolve(() => {});
    }) as any;
    mockedEvents.bookListChangedEvent.listen = vi.fn(() =>
      Promise.resolve(() => {})
    ) as any;
    mockedEvents.coverReloadEvent = {
      listen: vi.fn(() => Promise.resolve(() => {})),
    } as any;

    function useCombinedHook() {
      const context = useAppContext();
      useProcessingEvents();
      return context;
    }

    const wrapper = ({ children }: { children: React.ReactNode }) => (
      <AppProvider>
        <BuildReportProvider>{children}</BuildReportProvider>
      </AppProvider>
    );

    const { result } = renderHook(() => useCombinedHook(), { wrapper });
    return { result, emit: (payload: any) => processingCallback({ payload }) };
  }

  it("does not report success when the batch finished with failed books", async () => {
    const { result, emit } = renderWithProcessingListener();

    await act(async () => {
      emit({
        type: "completed",
        book_index: 0,
        book_name: "Broken",
        report: buildReport({
          status: "blocked",
          findings: [
            {
              kind: "unmatched_double_quote",
              role: "opening",
              line: 7,
              column: 12,
              context: 'She said "wait',
              context_mark_offset: 9,
              mark: '"',
            },
          ],
        }),
      });
    });
    await act(async () => {
      emit({ type: "all_done", total_books: 1, failed_books: 1 });
    });

    const summary =
      result.current.state.resultsLog[result.current.state.resultsLog.length - 1];
    expect(summary.type).toBe("error");
    expect(summary.message).toContain("log.processing.allDoneWithFailures");
    expect(result.current.state.isProcessing).toBe(false);
    // A blocked build opens the honest result, not only a log line.
    expect(screen.getByTestId("build-report-dialog")).toBeInTheDocument();
    expect(screen.getAllByTestId("build-finding")).toHaveLength(1);
  });

  it("keeps the green summary when every book succeeded", async () => {
    const { result, emit } = renderWithProcessingListener();

    await act(async () => {
      emit({
        type: "completed",
        book_index: 0,
        book_name: "Good",
        report: buildReport({ status: "built" }),
      });
    });
    await act(async () => {
      emit({ type: "all_done", total_books: 1, failed_books: 0 });
    });

    const summary =
      result.current.state.resultsLog[result.current.state.resultsLog.length - 1];
    expect(summary.type).toBe("success");
    expect(summary.message).toContain("log.processing.allDone");
  });
});
