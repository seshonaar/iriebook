import { describe, expect, it, vi } from "vitest";
import { commands, type ReconciledBooks } from "../bindings";
import { appReducer, initialState } from "./AppContext";
import { restoreBooks, setBooks, setLoading, setViewedBook, toggleBook, toggleBookPin } from "./actions";
import { createCollectionDispatch } from "./collectionDispatch";

const book = { path: "/book.md", display_name: "Book", selected: false, cover_image_path: null, metadata: null, google_docs_sync_info: null, git_changed_files: [] };

function harness() {
  let state = initialState;
  const dispatch = createCollectionDispatch(() => state, action => { state = appReducer(state, action); });
  return { dispatch, state: () => state };
}

describe("collection command adapter", () => {
  it("renders the Rust result without re-sorting or re-matching it", async () => {
    const collection = { books: [{ ...book, selected: true }], viewed_book_index: 0 };
    vi.mocked(commands.reconcileBookCollection).mockResolvedValueOnce(collection);
    const h = harness();
    await h.dispatch(setBooks([book]));
    expect(commands.reconcileBookCollection).toHaveBeenLastCalledWith([], [book], null);
    expect(h.state().books).toBe(collection.books);
    expect(h.state().viewedBookIndex).toBe(0);
  });

  it("opens a newly created book by path after reconciliation changes its index", async () => {
    const created = { ...book, path: "/edition.md" };
    vi.mocked(commands.reconcileBookCollection).mockResolvedValueOnce({
      books: [created, { ...book, selected: true }], viewed_book_index: 1,
    });
    const h = harness();
    await h.dispatch(setBooks([book, created], created.path));
    expect(h.state().viewedBookIndex).toBe(0);
    expect(h.state().books[1].selected).toBe(true);
  });

  it("queues row actions and later rescans behind an in-flight command", async () => {
    let resolve!: (value: ReconciledBooks) => void;
    vi.mocked(commands.reconcileBookCollection).mockImplementationOnce(() => new Promise(r => { resolve = r; }));
    const h = harness();
    const pending = h.dispatch(setBooks([book]));
    const view = h.dispatch(setViewedBook(0));
    const toggle = h.dispatch(toggleBook(0));
    expect(h.state().viewedBookIndex).toBeNull();
    resolve({ books: [book], viewed_book_index: null });
    await Promise.all([pending, view, toggle]);
    expect(h.state().viewedBookIndex).toBe(0);
    expect(h.state().books[0].selected).toBe(true);
    vi.mocked(commands.reconcileBookCollection).mockResolvedValueOnce({ books: [book], viewed_book_index: 0 });
    await h.dispatch(setBooks([book]));
    expect(commands.reconcileBookCollection).toHaveBeenLastCalledWith(h.state().books.map(b => ({ ...b, selected: true })), [book], 0);
  });

  it("preserves the existing collection and reports transport errors", async () => {
    const h = harness();
    vi.mocked(commands.reconcileBookCollection).mockRejectedValueOnce(new Error("IPC unavailable"));
    await h.dispatch(setBooks([book]));
    expect(h.state().books).toEqual([]);
    expect(h.state().error).toContain("IPC unavailable");
    vi.mocked(commands.reconcileBookCollection).mockResolvedValueOnce({ books: [book], viewed_book_index: null });
    await h.dispatch(setBooks([book]));
    expect(h.state().books).toEqual([book]);
  });

  it("serializes overlapping rescans using the latest applied collection", async () => {
    let resolve!: (value: ReconciledBooks) => void;
    vi.mocked(commands.reconcileBookCollection)
      .mockImplementationOnce(() => new Promise(r => { resolve = r; }))
      .mockResolvedValueOnce({ books: [book], viewed_book_index: 0 });
    const h = harness();
    const first = h.dispatch(setBooks([book]));
    const selected = h.dispatch(setViewedBook(0));
    const second = h.dispatch(setBooks([book]));
    resolve({ books: [{ ...book, selected: true }], viewed_book_index: null });
    await Promise.all([first, selected, second]);
    expect(commands.reconcileBookCollection).toHaveBeenLastCalledWith([{ ...book, selected: true }], [book], 0);
  });

  it("does not apply queued row actions after a failed rescan", async () => {
    let reject!: (reason: Error) => void;
    vi.mocked(commands.reconcileBookCollection).mockImplementationOnce(() => new Promise((_resolve, r) => { reject = r; }));
    const h = harness();
    const first = h.dispatch(setBooks([book]));
    const rowAction = h.dispatch(setViewedBook(0));
    const loading = h.dispatch(setLoading(false));
    reject(new Error("IPC failed"));
    await Promise.all([first, rowAction, loading]);
    expect(h.state().viewedBookIndex).toBeNull();
    expect(h.state().books).toEqual([]);
    expect(h.state().loading).toBe(false);
  });

  it("delegates session restoration without duplicating path-selection rules", async () => {
    vi.mocked(commands.restoreBookCollection).mockResolvedValueOnce({ books: [{ ...book, selected: true }], viewed_book_index: 0 });
    const h = harness();
    await h.dispatch(restoreBooks([book], [book.path]));
    expect(commands.restoreBookCollection).toHaveBeenLastCalledWith([book], [book.path], []);
    expect(h.state().viewedBookIndex).toBe(0);
    expect(h.state().books[0].selected).toBe(true);
  });

  it("passes pinned paths through restoration and delegates pin toggles to the core", async () => {
    const pinned = { ...book, path: "/pinned.md", pinned: true };
    vi.mocked(commands.reconcileBookCollection).mockResolvedValueOnce({ books: [book], viewed_book_index: 0 });
    vi.mocked(commands.toggleBookPin).mockResolvedValueOnce({
      status: "ok",
      data: { books: [pinned, book], viewed_book_index: 1 },
    });
    const h = harness();
    await h.dispatch(setBooks([book, { ...book, path: "/pinned.md" }]));
    await h.dispatch(toggleBookPin("/pinned.md"));
    expect(commands.toggleBookPin).toHaveBeenLastCalledWith([book], 0, "/pinned.md");
    expect(h.state().books).toEqual([pinned, book]);
    expect(h.state().viewedBookIndex).toBe(1);

    vi.mocked(commands.restoreBookCollection).mockResolvedValueOnce({ books: [pinned], viewed_book_index: 0 });
    await h.dispatch(restoreBooks([book, pinned], [], [pinned.path]));
    expect(commands.restoreBookCollection).toHaveBeenLastCalledWith([book, pinned], [], [pinned.path]);
    expect(h.state().books).toEqual([pinned]);
  });
});
