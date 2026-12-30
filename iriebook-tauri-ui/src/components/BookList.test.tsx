import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import * as React from "react";
import { describe, expect, it } from "vitest";
import { commands, type BookInfo } from "../bindings";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { BuildReportProvider } from "../contexts/BuildReportContext";
import { setBooks, setFolder } from "../contexts/actions";
import { BookList } from "./BookList";

function TestHarness() {
  const { dispatch } = useAppContext();

  React.useEffect(() => {
    dispatch(setFolder("/workspace/books"));
    dispatch(setBooks([]));
  }, [dispatch]);

  return <BookList />;
}

const book: BookInfo = {
  identity: { type: "original", source_id: null, issues: [] },
  path: "/workspace/books/story/book.md" as any,
  display_name: "Story",
  selected: false,
  cover_image_path: null,
  metadata: null,
  google_docs_sync_info: null,
  git_changed_files: [],
};

function BooksHarness() {
  const { dispatch } = useAppContext();

  React.useEffect(() => {
    dispatch(setFolder("/workspace/books"));
    dispatch(setBooks([book]));
  }, [dispatch]);

  return <BookList />;
}

describe("BookList", () => {
  it("shows the add book action when the selected workspace is empty", async () => {
    render(
      <AppProvider>
        <BuildReportProvider>
          <TestHarness />
        </BuildReportProvider>
      </AppProvider>
    );

    expect(await screen.findByText("books.list.noBooks")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /books\.list\.addBookFrom/i })
    ).toBeInTheDocument();
  });

  it("dispatches the pin intent for the clicked book", async () => {
    render(
      <AppProvider>
        <BuildReportProvider>
          <BooksHarness />
        </BuildReportProvider>
      </AppProvider>
    );

    const pin = await screen.findByRole("button", { name: "books.list.pinBook" });
    fireEvent.click(pin);
    await waitFor(() => {
      expect(commands.toggleBookPin).toHaveBeenCalledWith([expect.objectContaining({ path: book.path })], null, book.path);
    });
  });
});
