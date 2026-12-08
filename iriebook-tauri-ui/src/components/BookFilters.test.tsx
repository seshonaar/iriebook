import { useEffect } from "react";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { commands, type BookInfo } from "../bindings";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { BuildReportProvider } from "../contexts/BuildReportContext";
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
    <output data-testid="active-tab">{state.activeTab}</output>
  </>;
}

it("keeps the filter out of the Books toolbar and shows all books", async () => {
  vi.mocked(commands.getBookListView).mockImplementation(async (books, filter) => ({
    status: "ok", data: { indices: books.length ? filter === "translations" ? [1] : [0, 1] : [], languages: ["en"] },
  }));
  render(<AppProvider><BuildReportProvider><Harness /></BuildReportProvider></AppProvider>);
  await waitFor(() => expect(screen.getAllByTestId("book-item")).toHaveLength(2));
  expect(screen.queryByRole("combobox", { name: "books.filters.label" })).not.toBeInTheDocument();
  expect(screen.queryByText("books.filters.selectionNote")).not.toBeInTheDocument();
  expect(commands.getBookListView).toHaveBeenLastCalledWith(expect.any(Array), "all");
  expect(screen.getByTestId("current")).toHaveTextContent(original.path);
  expect(screen.getByTestId("selected")).toHaveTextContent("yes");
});

it("opens the chosen edition in Translations from its row menu without changing processing selection", async () => {
  const user = userEvent.setup();
  render(<AppProvider><BuildReportProvider><Harness /></BuildReportProvider></AppProvider>);
  await waitFor(() => expect(screen.getAllByTestId("book-item")).toHaveLength(2));
  const rows = screen.getAllByTestId("book-item");
  const originalRow = rows.find(row => row.dataset.bookPath === original.path)!;
  const editionRow = rows.find(row => row.dataset.bookPath === edition.path)!;

  await user.click(within(originalRow).getByRole("button", { name: "Open menu" }));
  expect(screen.queryByRole("menuitem", { name: "books.edition.openTools" })).not.toBeInTheDocument();
  await user.keyboard("{Escape}");
  await user.click(within(editionRow).getByRole("button", { name: "Open menu" }));
  await user.click(screen.getByRole("menuitem", { name: "books.edition.openTools" }));

  expect(screen.getByTestId("active-tab")).toHaveTextContent("translations");
  expect(screen.getByTestId("current")).toHaveTextContent(edition.path);
  expect(screen.getByTestId("selected")).toHaveTextContent("yes");
});
