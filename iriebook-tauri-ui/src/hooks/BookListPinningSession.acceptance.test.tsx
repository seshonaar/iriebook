//! Acceptance for book-list pin session restoration and persistence.
//!
//! Exercises the real useSession hook, real collection adapter and real
//! BookList with the real English locale. Only Tauri commands are mocked.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
vi.unmock("react-i18next");

import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import i18n from "../i18n/config";
import { commands, type BookInfo, type SessionData } from "../bindings";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { BuildReportProvider } from "../contexts/BuildReportContext";
import { useSession } from "./useSession";
import { BookList } from "../components/BookList";

function book(path: string, title: string, author: string): BookInfo {
  return {
    identity: { type: "original", source_id: null, issues: [] },
    path: path as any,
    display_name: title,
    selected: false,
    pinned: false,
    cover_image_path: null,
    metadata: { title, author },
    google_docs_sync_info: null,
    git_changed_files: [],
  };
}

function SessionHarness() {
  useSession();
  const { state } = useAppContext();
  return (
    <>
      <BookList />
      <output data-testid="session-state">
        {JSON.stringify({
          viewedBookIndex: state.viewedBookIndex,
          books: state.books.map((item) => ({
            path: item.path,
            pinned: item.pinned === true,
            selected: item.selected,
          })),
        })}
      </output>
    </>
  );
}

function renderSession() {
  render(
    <I18nextProvider i18n={i18n}>
      <AppProvider>
        <BuildReportProvider>
          <SessionHarness />
        </BuildReportProvider>
      </AppProvider>
    </I18nextProvider>,
  );
}

function rowPaths() {
  return screen
    .getAllByTestId("book-item")
    .map((element) => element.getAttribute("data-book-path"));
}

function rowFor(path: string): HTMLElement {
  const element = screen
    .getAllByTestId("book-item")
    .find((row) => row.getAttribute("data-book-path") === path);
  if (!element) throw new Error(`missing row for ${path}`);
  return element;
}

function sessionState() {
  return JSON.parse(screen.getByTestId("session-state").textContent || "{}") as {
    viewedBookIndex: number | null;
    books: { path: string; pinned: boolean; selected: boolean }[];
  };
}

describe("Book-list pinning session acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.saveSession).mockResolvedValue({ status: "ok", data: null });
  });

  afterEach(() => {
    cleanup();
  });

  it("restores a legacy session without pinned_book_paths as no pins and saves an empty pin list", async () => {
    const alpha = book("/library/books/alpha/book.md", "Alpha", "Alice Author");
    const bravo = book("/library/books/bravo/book.md", "Bravo", "Bob Author");
    const legacySession = {
      folder_path: "/library",
      selected_book_paths: [],
      current_book_mode: true,
      publication_options: {
        embed_cover: true,
        epub: true,
        pdf: true,
        azw3: true,
      },
    } as SessionData;
    vi.mocked(commands.loadSession).mockResolvedValueOnce({ status: "ok", data: legacySession });
    vi.mocked(commands.scanBooks).mockResolvedValueOnce({ status: "ok", data: [alpha, bravo] });
    vi.mocked(commands.restoreBookCollection).mockResolvedValueOnce({
      books: [alpha, bravo],
      viewed_book_index: 0,
    });

    renderSession();

    await waitFor(() => expect(commands.restoreBookCollection).toHaveBeenCalledTimes(1));
    expect(commands.restoreBookCollection).toHaveBeenCalledWith([alpha, bravo], [], []);
    await waitFor(() => expect(rowPaths()).toEqual([alpha.path, bravo.path]));
    expect(sessionState().books.map((item) => item.pinned)).toEqual([false, false]);

    // Trigger a real user state change after initial restoration so the
    // debounced session save runs and carries the restored empty pin list.
    fireEvent.click(screen.getByTestId("current-book-mode-toggle"));

    await waitFor(
      () => {
        const calls = vi.mocked(commands.saveSession).mock.calls;
        expect(calls.length).toBeGreaterThan(0);
        expect(calls[calls.length - 1][0].pinned_book_paths).toEqual([]);
      },
      { timeout: 2000 },
    );
  });

  it("restores saved pins, allows pinning a second book, and saves all pinned paths", async () => {
    const alpha = book("/library/books/alpha/book.md", "Alpha", "Alice Author");
    const bravo = book("/library/books/bravo/book.md", "Bravo", "Bob Author");
    const charlie = book("/library/books/charlie/book.md", "Charlie", "Carol Author");
    const charliePinned = { ...charlie, pinned: true };
    const alphaPinned = { ...alpha, pinned: true };
    const session: SessionData = {
      folder_path: "/library" as any,
      selected_book_paths: [],
      pinned_book_paths: [charlie.path as any],
      current_book_mode: true,
      publication_options: {
        embed_cover: true,
        epub: true,
        pdf: true,
        azw3: true,
      },
    };
    vi.mocked(commands.loadSession).mockResolvedValueOnce({ status: "ok", data: session });
    vi.mocked(commands.scanBooks).mockResolvedValueOnce({
      status: "ok",
      data: [alpha, bravo, charlie],
    });
    vi.mocked(commands.restoreBookCollection).mockResolvedValueOnce({
      books: [charliePinned, alpha, bravo],
      viewed_book_index: 0,
    });
    vi.mocked(commands.toggleBookPin).mockResolvedValueOnce({
      status: "ok",
      data: {
        books: [alphaPinned, charliePinned, bravo],
        viewed_book_index: 1,
      },
    });

    renderSession();

    await waitFor(() => expect(commands.restoreBookCollection).toHaveBeenCalledTimes(1));
    expect(commands.restoreBookCollection).toHaveBeenCalledWith(
      [alpha, bravo, charlie],
      [],
      [charlie.path],
    );
    await waitFor(() => expect(rowPaths()).toEqual([
      charlie.path,
      alpha.path,
      bravo.path,
    ]));
    expect(sessionState()).toEqual({
      viewedBookIndex: 0,
      books: [
        { path: charlie.path, pinned: true, selected: false },
        { path: alpha.path, pinned: false, selected: false },
        { path: bravo.path, pinned: false, selected: false },
      ],
    });

    fireEvent.click(within(rowFor(alpha.path)).getByRole("button", { name: "Pin book to top" }));

    await waitFor(() => expect(commands.toggleBookPin).toHaveBeenCalledTimes(1));
    const [sentBooks, sentViewedIndex, sentPath] = vi.mocked(commands.toggleBookPin).mock.calls[0];
    expect(sentBooks.map((item) => item.path)).toEqual([
      charlie.path,
      alpha.path,
      bravo.path,
    ]);
    expect(sentViewedIndex).toBe(0);
    expect(sentPath).toBe(alpha.path);

    await waitFor(() => expect(rowPaths()).toEqual([
      alpha.path,
      charlie.path,
      bravo.path,
    ]));
    expect(sessionState()).toEqual({
      viewedBookIndex: 1,
      books: [
        { path: alpha.path, pinned: true, selected: false },
        { path: charlie.path, pinned: true, selected: false },
        { path: bravo.path, pinned: false, selected: false },
      ],
    });

    await waitFor(
      () => {
        const calls = vi.mocked(commands.saveSession).mock.calls;
        expect(calls.length).toBeGreaterThan(0);
        expect(calls[calls.length - 1][0].pinned_book_paths).toEqual([
          alpha.path,
          charlie.path,
        ]);
      },
      { timeout: 2000 },
    );
  });
});
