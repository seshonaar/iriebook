import { act, renderHook, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { commands, type BookInfo } from "../bindings";
import { useBookListView } from "./useBookListView";

describe("book catalog view", () => {
  it("uses backend row indices without replacing the list or batch selection", async () => {
    vi.mocked(commands.getBookListView).mockResolvedValue({ status: "ok", data: { indices: [2], languages: ["en"] } });
    const books: BookInfo[] = [];
    const { result } = renderHook(() => useBookListView(books));
    await waitFor(() => expect(result.current.view?.indices).toEqual([2]));
    act(() => result.current.setFilter("language:en"));
    await waitFor(() => expect(commands.getBookListView).toHaveBeenLastCalledWith(books, "language:en"));
    expect(books).toEqual([]);
  });
  it("ignores an old async view after the book list changes", async () => {
    type Response = Awaited<ReturnType<typeof commands.getBookListView>>;
    let resolveOld!: (response: Response) => void;
    vi.mocked(commands.getBookListView)
      .mockImplementationOnce(() => new Promise(resolve => { resolveOld = resolve; }))
      .mockResolvedValueOnce({ status: "ok", data: { indices: [1], languages: ["en"] } });
    const oldBooks: BookInfo[] = [];
    const newBooks: BookInfo[] = [];
    const { result, rerender } = renderHook(({ books }) => useBookListView(books), { initialProps: { books: oldBooks } });
    rerender({ books: newBooks });
    await waitFor(() => expect(result.current.view?.indices).toEqual([1]));
    await act(async () => resolveOld({ status: "ok", data: { indices: [99], languages: [] } }));
    expect(result.current.view?.indices).toEqual([1]);
  });
});
