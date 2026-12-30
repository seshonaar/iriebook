import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { BookInfo } from "../bindings";
import { AppProvider } from "../contexts/AppContext";
import { BuildReportProvider } from "../contexts/BuildReportContext";
import { BookItem } from "./BookItem";

const baseBook: BookInfo = {
  path: "/library/story/book.md" as any,
  display_name: "Story",
  selected: false,
  cover_image_path: null,
  metadata: null,
  google_docs_sync_info: null,
  git_changed_files: [],
};

function renderBook(book: BookInfo, onTogglePin = vi.fn(), onView = vi.fn()) {
  render(
    <AppProvider>
      <BuildReportProvider>
        <ul>
          <BookItem
            book={book}
            index={0}
            workspaceRoot="/library"
            isViewed={false}
            onToggle={() => {}}
            onTogglePin={onTogglePin}
            onView={onView}
            onBookDeleted={() => {}}
            onBookUpdated={() => {}}
          />
        </ul>
      </BuildReportProvider>
    </AppProvider>
  );
  return { onTogglePin, onView };
}

describe("BookItem pinning", () => {
  afterEach(cleanup);

  it("toggles the pin without opening the book", () => {
    const { onTogglePin, onView } = renderBook(baseBook);
    const pin = screen.getByRole("button", { name: "books.list.pinBook" });
    expect(pin).toHaveAttribute("aria-pressed", "false");

    fireEvent.click(pin);

    expect(onTogglePin).toHaveBeenCalledWith(baseBook.path);
    expect(onView).not.toHaveBeenCalled();
  });

  it("shows a filled indicator and unpin action while pinned", () => {
    renderBook({ ...baseBook, pinned: true });
    const pin = screen.getByRole("button", { name: "books.list.unpinBook" });
    expect(pin).toHaveAttribute("aria-pressed", "true");
    expect(pin.className).toContain("opacity-100");
    expect(pin.querySelector("svg")).toHaveAttribute("fill", "currentColor");
  });
});
