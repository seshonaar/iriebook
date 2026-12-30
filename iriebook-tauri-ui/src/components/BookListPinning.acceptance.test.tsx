//! Acceptance for the book-list pinning gesture and row presentation.
//!
//! Uses the real English locale, real reducer/collection adapter and real
//! BookList/BookItem components. Only the Tauri command boundary is mocked.

import { afterEach, describe, expect, it, vi } from "vitest";
vi.unmock("react-i18next");

import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useEffect } from "react";
import { I18nextProvider } from "react-i18next";
import i18n from "../i18n/config";
import { commands, type BookInfo, type ReconciledBooks } from "../bindings";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { BuildReportProvider } from "../contexts/BuildReportContext";
import { setLibraryView } from "../contexts/actions";
import { BookList } from "./BookList";

function book(
  path: string,
  title: string,
  author: string,
  selected = false,
  pinned = false,
): BookInfo {
  return {
    identity: { type: "original", source_id: null, issues: [] },
    path: path as any,
    display_name: title,
    selected,
    pinned,
    cover_image_path: null,
    metadata: {
      title,
      author,
      "belongs-to-collection": null,
      "group-position": null,
    },
    google_docs_sync_info: null,
    git_changed_files: [],
  };
}

function Harness({ books, viewedBookIndex }: { books: BookInfo[]; viewedBookIndex: number | null }) {
  const { state, dispatch } = useAppContext();

  useEffect(() => {
    dispatch(setLibraryView("/library", books, viewedBookIndex));
  }, [dispatch, books, viewedBookIndex]);

  return (
    <>
      <BookList />
      <output data-testid="pin-state">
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

function renderList(books: BookInfo[], viewedBookIndex: number | null) {
  render(
    <I18nextProvider i18n={i18n}>
      <AppProvider>
        <BuildReportProvider>
          <Harness books={books} viewedBookIndex={viewedBookIndex} />
        </BuildReportProvider>
      </AppProvider>
    </I18nextProvider>,
  );
}

async function rows() {
  return screen.findAllByTestId("book-item");
}

function rowPaths(elements: HTMLElement[]) {
  return elements.map((element) => element.getAttribute("data-book-path"));
}

function rowFor(path: string): HTMLElement {
  const element = screen
    .getAllByTestId("book-item")
    .find((row) => row.getAttribute("data-book-path") === path);
  if (!element) throw new Error(`missing row for ${path}`);
  return element;
}

function pinState() {
  return JSON.parse(screen.getByTestId("pin-state").textContent || "{}") as {
    viewedBookIndex: number | null;
    books: { path: string; pinned: boolean; selected: boolean }[];
  };
}

describe("Book-list pinning gesture acceptance", () => {
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it("pins through the core command, reorders immediately, keeps the viewed book, and never opens or selects the clicked book", async () => {
    const alpha = book("/library/books/alpha/book.md", "Alpha", "Alice Author");
    const bravo = book("/library/books/bravo/book.md", "Bravo", "Bob Author", true);
    const charlie = book("/library/books/charlie/book.md", "Charlie", "Carol Author");
    const charliePinned = { ...charlie, pinned: true };
    const reconciled: ReconciledBooks = {
      books: [charliePinned, alpha, bravo],
      viewed_book_index: 1,
    };
    vi.mocked(commands.toggleBookPin).mockResolvedValueOnce({
      status: "ok",
      data: reconciled,
    });

    renderList([alpha, bravo, charlie], 0);
    await waitFor(() => expect(rowPaths(screen.getAllByTestId("book-item"))).toEqual([
      alpha.path,
      bravo.path,
      charlie.path,
    ]));
    expect(screen.getByText("Current book: Alpha")).toBeInTheDocument();

    fireEvent.click(within(rowFor(charlie.path)).getByRole("button", { name: "Pin book to top" }));

    await waitFor(() => expect(commands.toggleBookPin).toHaveBeenCalledTimes(1));
    const [sentBooks, sentViewedIndex, sentPath] = vi.mocked(commands.toggleBookPin).mock.calls[0];
    expect(sentBooks.map((item) => item.path)).toEqual([alpha.path, bravo.path, charlie.path]);
    expect(sentViewedIndex).toBe(0);
    expect(sentPath).toBe(charlie.path);

    await waitFor(() => expect(rowPaths(screen.getAllByTestId("book-item"))).toEqual([
      charlie.path,
      alpha.path,
      bravo.path,
    ]));

    const state = pinState();
    expect(state.viewedBookIndex).toBe(1);
    expect(state.books).toEqual([
      { path: charlie.path, pinned: true, selected: false },
      { path: alpha.path, pinned: false, selected: false },
      { path: bravo.path, pinned: false, selected: true },
    ]);
    expect(screen.getByText("Current book: Alpha")).toBeInTheDocument();
    expect(within(rowFor(charlie.path)).getByRole("button", { name: "Unpin book" }))
      .toHaveAttribute("aria-pressed", "true");
  });

  it("shows the filled pinned marker always, reveals unpinned pins on hover/focus, and unpins while keeping the viewed book", async () => {
    const alpha = book("/library/books/alpha/book.md", "Alpha", "Alice Author");
    const bravo = book("/library/books/bravo/book.md", "Bravo", "Bob Author");
    const charlie = book("/library/books/charlie/book.md", "Charlie", "Carol Author", false, true);
    const charlieUnpinned = { ...charlie, pinned: false };
    vi.mocked(commands.toggleBookPin).mockResolvedValueOnce({
      status: "ok",
      data: { books: [alpha, bravo, charlieUnpinned], viewed_book_index: 2 },
    });

    renderList([charlie, alpha, bravo], 0);
    await waitFor(() => expect(rowPaths(screen.getAllByTestId("book-item"))).toEqual([
      charlie.path,
      alpha.path,
      bravo.path,
    ]));

    const pinnedButton = within(rowFor(charlie.path)).getByRole("button", { name: "Unpin book" });
    expect(pinnedButton).toHaveAttribute("aria-pressed", "true");
    expect(pinnedButton.className).toContain("opacity-100");
    expect(pinnedButton.querySelector("svg")).toHaveAttribute("fill", "currentColor");

    const unpinnedButton = within(rowFor(alpha.path)).getByRole("button", { name: "Pin book to top" });
    expect(unpinnedButton).toHaveAttribute("aria-pressed", "false");
    expect(unpinnedButton.className).toContain("opacity-0");
    expect(unpinnedButton.className).toContain("group-hover:opacity-100");
    expect(unpinnedButton.className).toContain("group-focus-within:opacity-100");
    expect(unpinnedButton.querySelector("svg")).toHaveAttribute("fill", "none");

    fireEvent.click(pinnedButton);

    await waitFor(() => expect(commands.toggleBookPin).toHaveBeenCalledTimes(1));
    const [sentBooks, sentViewedIndex, sentPath] = vi.mocked(commands.toggleBookPin).mock.calls[0];
    expect(sentBooks.map((item) => item.path)).toEqual([charlie.path, alpha.path, bravo.path]);
    expect(sentViewedIndex).toBe(0);
    expect(sentPath).toBe(charlie.path);

    await waitFor(() => expect(rowPaths(screen.getAllByTestId("book-item"))).toEqual([
      alpha.path,
      bravo.path,
      charlie.path,
    ]));
    expect(pinState().viewedBookIndex).toBe(2);
    expect(screen.getByText("Current book: Charlie")).toBeInTheDocument();
    const unpinnedAgain = within(rowFor(charlie.path)).getByRole("button", { name: "Pin book to top" });
    expect(unpinnedAgain).toHaveAttribute("aria-pressed", "false");
    expect(unpinnedAgain.querySelector("svg")).toHaveAttribute("fill", "none");
  });
});
