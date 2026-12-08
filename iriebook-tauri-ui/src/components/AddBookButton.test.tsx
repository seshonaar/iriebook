import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, waitFor, cleanup } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { AddBookButton } from "./AddBookButton";
import { commands } from "../bindings";
import { BuildReportProvider } from "../contexts/BuildReportContext";

vi.mock("sonner", () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
  },
}));

const mockedCommands = vi.mocked(commands);
const mockedToastSuccess = vi.mocked(toast.success);
const mockedToastError = vi.mocked(toast.error);

function renderAddBookButton(onBookAdded = vi.fn()) {
  render(
    <BuildReportProvider>
      <AddBookButton workspaceRoot="/books" onBookAdded={onBookAdded} />
    </BuildReportProvider>
  );
  return onBookAdded;
}

describe("AddBookButton", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    vi.useFakeTimers({ shouldAdvanceTime: true });
  });

  afterEach(() => {
    vi.useRealTimers();
    cleanup();
  });

  it("starts the Google auth wizard before opening the doc picker when not authenticated", async () => {
    mockedCommands.googleCheckAuth.mockResolvedValueOnce({
      status: "ok",
      data: false,
    });
    mockedCommands.googleAuthStart.mockResolvedValueOnce({
      status: "error",
      error: "Authentication cancelled",
    });

    renderAddBookButton();

    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    await user.click(screen.getByRole("button", { name: /books\.list\.addBookFrom/i }));
    await user.click(screen.getByText("books.list.addFromGoogleDocs"));

    await waitFor(() => {
      expect(screen.getByTestId("google-auth-dialog")).toBeInTheDocument();
    });
    await waitFor(() => {
      expect(mockedCommands.googleAuthStart).toHaveBeenCalledTimes(1);
    });

    expect(mockedCommands.googleListDocs).not.toHaveBeenCalled();
  });

  it("imports an EPUB without the Markdown duplicate dialog", async () => {
    mockedCommands.selectFile.mockResolvedValueOnce({
      status: "ok",
      data: "/books/new-book.epub",
    });
    mockedCommands.addBook.mockResolvedValueOnce({
      status: "ok",
      data: {
        book_path: "/books/new-book/new-book.md",
        is_duplicate: false,
        books: [],
        new_book_index: 0,
        import_summary: {
          chapter_count: 2,
          image_count: 1,
          dropped_pages: [],
          warnings: [],
        },
      },
    });
    const onBookAdded = renderAddBookButton();

    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    await user.click(screen.getByRole("button", { name: /books\.list\.addBookFrom/i }));
    await user.click(screen.getByText("books.list.addFromLocalFile"));

    await waitFor(() => {
      expect(mockedCommands.addBook).toHaveBeenCalledWith(
        "/books",
        "/books/new-book.epub"
      );
    });
    expect(mockedCommands.checkDuplicate).not.toHaveBeenCalled();
    expect(onBookAdded).toHaveBeenCalledTimes(1);
    expect(mockedToastSuccess.mock.calls[0][0]).toBe("books.import.success");
  });

  it("shows the localized duplicate error for an EPUB import", async () => {
    mockedCommands.selectFile.mockResolvedValueOnce({
      status: "ok",
      data: "/books/existing.epub",
    });
    mockedCommands.addBook.mockResolvedValueOnce({
      status: "error",
      error: {
        code: "duplicate",
        message: "Book folder already exists",
      },
    });
    renderAddBookButton();

    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    await user.click(screen.getByRole("button", { name: /books\.list\.addBookFrom/i }));
    await user.click(screen.getByText("books.list.addFromLocalFile"));

    await waitFor(() => {
      expect(mockedToastError).toHaveBeenCalledWith("books.import.failed", {
        description: "books.import.errors.duplicate",
      });
    });
    expect(mockedCommands.checkDuplicate).not.toHaveBeenCalled();
  });

  it("keeps the Markdown duplicate replacement dialog", async () => {
    mockedCommands.selectFile.mockResolvedValueOnce({
      status: "ok",
      data: "/books/existing.md",
    });
    mockedCommands.checkDuplicate.mockResolvedValueOnce({
      status: "ok",
      data: "existing",
    });
    renderAddBookButton();

    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    await user.click(screen.getByRole("button", { name: /books\.list\.addBookFrom/i }));
    await user.click(screen.getByText("books.list.addFromLocalFile"));

    await waitFor(() => {
      expect(mockedCommands.checkDuplicate).toHaveBeenCalledWith(
        "/books",
        "existing.md"
      );
    });
    expect(mockedCommands.addBook).not.toHaveBeenCalled();
    expect(screen.getByText("books.duplicate.title")).toBeInTheDocument();
  });

  it("opens the doc picker after successful authentication", async () => {
    mockedCommands.googleCheckAuth.mockResolvedValueOnce({
      status: "ok",
      data: false,
    });
    mockedCommands.googleAuthStart.mockResolvedValueOnce({
      status: "ok",
      data: null,
    });

    renderAddBookButton();

    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    await user.click(screen.getByRole("button", { name: /books\.list\.addBookFrom/i }));
    await user.click(screen.getByText("books.list.addFromGoogleDocs"));

    await waitFor(() => {
      expect(mockedCommands.googleAuthStart).toHaveBeenCalledTimes(1);
    });
    await waitFor(() => {
      expect(screen.getByTestId("google-doc-picker-dialog")).toBeInTheDocument();
    });
    await waitFor(() => {
      expect(mockedCommands.googleListDocs).toHaveBeenCalledTimes(1);
    });
  });
});
