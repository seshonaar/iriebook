import { useEffect } from "react";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { commands, type BookInfo } from "../bindings";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { setBooks, setViewedBook } from "../contexts/actions";
import { BookList } from "./BookList";

const original: BookInfo = { path: "/original.md", display_name: "Original", selected: true, cover_image_path: null, metadata: null, google_docs_sync_info: null, git_changed_files: [] };
const edition: BookInfo = { ...original, path: "/edition.md", display_name: "Translation", selected: false,
  identity: { type: "translation", edition_id: "edition-id", source_id: "source-id", source_language: "ro", target_language: "en", name: "English", source_path: original.path, issues: [] } };

function Harness() {
  const { state, dispatch } = useAppContext();
  useEffect(() => { dispatch(setBooks([original, edition])); dispatch(setViewedBook(0)); }, [dispatch]);
  return <>
    <BookList />
    <output data-testid="current">{state.viewedBookIndex === null ? "none" : state.books[state.viewedBookIndex]?.path}</output>
    <output data-testid="selected">{state.books.find(b => b.path === original.path)?.selected ? "yes" : "no"}</output>
  </>;
}

it("filters rendered rows without changing the hidden current book or batch checkboxes", async () => {
  vi.mocked(commands.getBookListView).mockImplementation(async (books, filter) => ({
    status: "ok", data: { indices: books.length ? filter === "translations" ? [1] : [0, 1] : [], languages: ["en"] },
  }));
  render(<AppProvider><Harness /></AppProvider>);
  await waitFor(() => expect(screen.getAllByTestId("book-item")).toHaveLength(2));
  fireEvent.change(screen.getByLabelText("books.filters.label"), { target: { value: "translations" } });
  await waitFor(() => expect(screen.getAllByTestId("book-item")).toHaveLength(1));
  expect(screen.getByTestId("book-item")).toHaveAttribute("data-book-path", edition.path);
  expect(screen.getByTestId("current")).toHaveTextContent(original.path);
  expect(screen.getByTestId("selected")).toHaveTextContent("yes");
});
