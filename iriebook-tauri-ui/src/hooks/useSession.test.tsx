import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { act, renderHook, waitFor, cleanup } from "@testing-library/react";
import { useSession } from "./useSession";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { commands } from "../bindings";
import type { BookInfo, SessionData } from "../bindings";
import { setActiveTab, toggleBook } from "../contexts/actions";
import { readTranslationLocation, saveTranslationLocation } from "../translationLocation";
import React from "react";

// Get the mocked commands
const mockedCommands = vi.mocked(commands);

// Wrapper component for hooks that need AppContext
function createWrapper() {
  return function Wrapper({ children }: { children: React.ReactNode }) {
    return <AppProvider>{children}</AppProvider>;
  };
}

// Helper to create mock book info
function createMockBook(overrides: Partial<BookInfo> = {}): BookInfo {
  return {
    path: "/path/to/book" as any,
    display_name: "Test Book",
    selected: false,
    cover_image_path: null,
    metadata: null,
    google_docs_sync_info: null,
    git_changed_files: [],
    ...overrides,
  };
}

describe("useSession", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    // Mock saveSession to prevent the debounced effect from causing issues
    mockedCommands.saveSession.mockResolvedValue({
      status: "ok",
      data: null,
    });
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("reopens the last translation edition by path after the library is restored", async () => {
    const library = "/test/folder" as NonNullable<SessionData["folder_path"]>;
    const edition = createMockBook({
      path: "/test/folder/translation/manuscript.md" as BookInfo["path"],
      identity: { type: "translation", edition_id: "edition", source_id: "source", name: "English",
        source_language: "ro", target_language: "en", source_path: "/test/folder/original.md", issues: [] },
    });
    const other = createMockBook();
    const storage = new Map<string, string>();
    vi.stubGlobal("localStorage", {
      getItem: (key: string) => storage.get(key) ?? null,
      setItem: (key: string, value: string) => storage.set(key, value),
      removeItem: (key: string) => storage.delete(key),
    });
    saveTranslationLocation("edition", library, edition.path);
    mockedCommands.loadSession.mockResolvedValueOnce({
      status: "ok", data: { folder_path: library, selected_book_paths: [], current_book_mode: false },
    });
    mockedCommands.scanBooks.mockResolvedValueOnce({ status: "ok", data: [edition, other] });
    mockedCommands.restoreBookCollection.mockResolvedValueOnce({ books: [other, edition], viewed_book_index: 0 });

    const { result } = renderHook(() => {
      useSession();
      return useAppContext();
    }, { wrapper: createWrapper() });

    await waitFor(() => expect(result.current.state.activeTab).toBe("translations"));
    expect(result.current.state.viewedBookIndex).toBe(1);
    expect(result.current.state.books[1].selected).toBe(false);

    await act(async () => { await result.current.dispatch(setActiveTab("books")); });
    expect(readTranslationLocation("edition", library)).toBeNull();
    await act(async () => { await result.current.dispatch(setActiveTab("translations")); });
    expect(readTranslationLocation("edition", library)).toBe(edition.path);
  });

  it("should call loadSession on mount", async () => {
    // Return null session to avoid triggering book scan
    mockedCommands.loadSession.mockResolvedValueOnce({
      status: "ok",
      data: null,
    });

    const { unmount } = renderHook(() => useSession(), {
      wrapper: createWrapper(),
    });

    await waitFor(() => {
      expect(mockedCommands.loadSession).toHaveBeenCalledTimes(1);
    });

    unmount();
  });

  it("should handle null session gracefully", async () => {
    mockedCommands.loadSession.mockResolvedValueOnce({
      status: "ok",
      data: null,
    });

    const { result, unmount } = renderHook(
      () => {
        useSession();
        return useAppContext();
      },
      { wrapper: createWrapper() }
    );

    await waitFor(() => {
      expect(result.current.state.loading).toBe(false);
    });

    // State should remain in initial state
    expect(result.current.state.session).toBeNull();
    expect(result.current.state.selectedFolder).toBeNull();

    unmount();
  });

  it("should scan books when session has folder_path", async () => {
    const mockSession: SessionData = {
      folder_path: "/test/folder" as any,
      selected_book_paths: ["/test/folder/book1" as any],
      current_book_mode: false,
      publication_options: {
        embed_cover: true,
        epub: true,
        pdf: true,
        azw3: true,
      },
    };

    const mockBooks: BookInfo[] = [
      createMockBook({
        path: "/test/folder/book1" as any,
        display_name: "Book 1",
      }),
      createMockBook({
        path: "/test/folder/book2" as any,
        display_name: "Book 2",
      }),
    ];

    mockedCommands.loadSession.mockResolvedValueOnce({
      status: "ok",
      data: mockSession,
    });
    mockedCommands.scanBooks.mockResolvedValueOnce({
      status: "ok",
      data: mockBooks,
    });

    const { result, unmount } = renderHook(
      () => {
        useSession();
        return useAppContext();
      },
      { wrapper: createWrapper() }
    );

    await waitFor(() => {
      expect(mockedCommands.scanBooks).toHaveBeenCalledWith("/test/folder");
    });

    await waitFor(() => {
      expect(result.current.state.books).toHaveLength(2);
    });

    unmount();
  });

  it("delegates session selection restoration and renders the Rust result", async () => {
    const mockSession: SessionData = {
      folder_path: "/test/folder" as any,
      selected_book_paths: ["/test/folder/book1" as any],
      current_book_mode: true,
      publication_options: {
        embed_cover: true,
        epub: true,
        pdf: true,
        azw3: true,
      },
    };

    const mockBooks: BookInfo[] = [
      createMockBook({
        path: "/test/folder/book1" as any,
        display_name: "Book 1",
      }),
      createMockBook({
        path: "/test/folder/book2" as any,
        display_name: "Book 2",
      }),
    ];

    mockedCommands.loadSession.mockResolvedValueOnce({
      status: "ok",
      data: mockSession,
    });
    mockedCommands.scanBooks.mockResolvedValueOnce({
      status: "ok",
      data: mockBooks,
    });

    mockedCommands.restoreBookCollection.mockResolvedValueOnce({
      books: [{ ...mockBooks[0], selected: true }, mockBooks[1]],
      viewed_book_index: 0,
    });

    const { result, unmount } = renderHook(
      () => {
        useSession();
        return useAppContext();
      },
      { wrapper: createWrapper() }
    );

    await waitFor(() => {
      const book1 = result.current.state.books.find(
        (b) => b.path === "/test/folder/book1"
      );
      expect(book1?.selected).toBe(true);
    });

    // Book2 should not be selected
    const book2 = result.current.state.books.find(
      (b) => b.path === "/test/folder/book2"
    );
    expect(book2?.selected).toBe(false);
    expect(mockedCommands.restoreBookCollection).toHaveBeenCalledWith(
      mockBooks,
      mockSession.selected_book_paths,
      [],
    );

    unmount();
  });

  it("restores pinned books and saves pinned paths", async () => {
    const mockSession: SessionData = {
      folder_path: "/test/folder" as any,
      selected_book_paths: [],
      pinned_book_paths: ["/test/folder/book2" as any],
      current_book_mode: true,
      publication_options: {
        embed_cover: true,
        epub: true,
        pdf: true,
        azw3: true,
      },
    };
    const book1 = createMockBook({
      path: "/test/folder/book1" as any,
      display_name: "Book 1",
    });
    const book2 = createMockBook({
      path: "/test/folder/book2" as any,
      display_name: "Book 2",
      pinned: true,
    });

    mockedCommands.loadSession.mockResolvedValueOnce({ status: "ok", data: mockSession });
    mockedCommands.scanBooks.mockResolvedValueOnce({ status: "ok", data: [book1, book2] });
    mockedCommands.restoreBookCollection.mockResolvedValueOnce({
      books: [book2, book1],
      viewed_book_index: 0,
    });

    const { result, unmount } = renderHook(
      () => {
        useSession();
        return useAppContext();
      },
      { wrapper: createWrapper() }
    );

    await waitFor(() => {
      expect(result.current.state.books[0]?.path).toBe("/test/folder/book2");
    });
    expect(mockedCommands.restoreBookCollection).toHaveBeenCalledWith(
      [book1, book2],
      [],
      ["/test/folder/book2"],
    );
    await act(async () => { await result.current.dispatch(toggleBook(0)); });
    await waitFor(
      () => {
        expect(mockedCommands.saveSession).toHaveBeenCalledWith(
          expect.objectContaining({
            pinned_book_paths: ["/test/folder/book2"],
          })
        );
      },
      { timeout: 1500 }
    );

    unmount();
  });

  it("should handle loadSession error gracefully", async () => {
    mockedCommands.loadSession.mockResolvedValueOnce({
      status: "error",
      error: "Failed to load session",
    });

    const { result, unmount } = renderHook(
      () => {
        useSession();
        return useAppContext();
      },
      { wrapper: createWrapper() }
    );

    await waitFor(() => {
      expect(result.current.state.error).toContain(
        "errors.operations.loadSession"
      );
    });

    // Should set loading to false after error
    expect(result.current.state.loading).toBe(false);

    unmount();
  });
});
