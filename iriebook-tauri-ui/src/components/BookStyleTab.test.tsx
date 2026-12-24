import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { commands, type BookStyleOptions } from "../bindings";
import { BookStyleTab } from "./BookStyleTab";

const defaults: BookStyleOptions = {
  title_page_series_star: "✦",
  scene_break: "❦",
  previous_books_enabled: true,
  previous_books_heading: "Cărțile anterioare",
};

async function renderTab() {
  await act(async () => {
    render(<BookStyleTab bookPath="/tmp/book.md" />);
  });
}

describe("BookStyleTab", () => {
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it("renders the resolved style options from the backend", async () => {
    vi.mocked(commands.getBookStyleOptions).mockResolvedValueOnce({
      status: "ok",
      data: defaults,
    });

    await renderTab();

    expect(await screen.findByTestId("style-options")).toBeInTheDocument();
    expect(screen.getByTestId("style-series-star-input")).toHaveValue("✦");
    expect(screen.getByTestId("style-scene-break-input")).toHaveValue("❦");
    expect(screen.getByTestId("style-previous-books-enabled")).toBeChecked();
    expect(screen.getByTestId("style-previous-books-heading-input")).toHaveValue(
      "Cărțile anterioare"
    );
  });

  it("hides the previous-books heading when previous books are disabled", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.getBookStyleOptions).mockResolvedValueOnce({
      status: "ok",
      data: defaults,
    });

    await renderTab();

    await user.click(screen.getByTestId("style-previous-books-enabled"));

    expect(screen.queryByTestId("style-previous-books-heading-input")).not.toBeInTheDocument();
  });

  it("saves explicit operator choices through the backend command", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.getBookStyleOptions)
      .mockResolvedValueOnce({ status: "ok", data: defaults })
      .mockResolvedValueOnce({
        status: "ok",
        data: {
          ...defaults,
          title_page_series_star: "★",
          scene_break: "✽",
          previous_books_enabled: false,
        },
      });

    await renderTab();

    const star = await screen.findByTestId("style-series-star-input");
    await user.clear(star);
    await user.type(star, "★");
    const sceneBreak = screen.getByTestId("style-scene-break-input");
    await user.clear(sceneBreak);
    await user.type(sceneBreak, "✽");
    await user.click(screen.getByTestId("style-previous-books-enabled"));
    await user.click(screen.getByTestId("style-save"));

    expect(commands.saveBookStyleOptions).toHaveBeenCalledWith("/tmp/book.md", {
      title_page_series_star: "★",
      scene_break: "✽",
      previous_books_enabled: false,
      previous_books_heading: "Cărțile anterioare",
    });
    expect(await screen.findByTestId("style-options")).toBeInTheDocument();
  });

  it("shows the load error when style options cannot be read", async () => {
    vi.mocked(commands.getBookStyleOptions).mockResolvedValueOnce({
      status: "error",
      error: "metadata missing",
    });

    await renderTab();

    expect(await screen.findByTestId("style-load-error")).toHaveTextContent("metadata missing");
  });
});
