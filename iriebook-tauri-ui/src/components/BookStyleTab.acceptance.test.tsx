//! Headless acceptance for the Style tab's load/save and disabled-section flow.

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

async function renderTab(bookPath = "/tmp/synthetic-book.md") {
  await act(async () => {
    render(<BookStyleTab bookPath={bookPath} />);
  });
  await screen.findByTestId("style-options");
}

describe("BookStyleTab acceptance", () => {
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it("loads stored options with the heading hidden, reveals it when enabled, and saves all four choices", async () => {
    const user = userEvent.setup();
    const stored: BookStyleOptions = {
      title_page_series_star: "★",
      scene_break: "✽",
      previous_books_enabled: false,
      previous_books_heading: "Volumele anterioare",
    };
    const reloaded: BookStyleOptions = {
      title_page_series_star: "★",
      scene_break: "✽",
      previous_books_enabled: true,
      previous_books_heading: "Cărțile anterioare",
    };
    vi.mocked(commands.getBookStyleOptions)
      .mockResolvedValueOnce({ status: "ok", data: stored })
      .mockResolvedValueOnce({ status: "ok", data: reloaded });
    vi.mocked(commands.saveBookStyleOptions).mockResolvedValueOnce({
      status: "ok",
      data: null,
    });

    await renderTab();

    expect(screen.getByTestId("style-series-star-input")).toHaveValue("★");
    expect(screen.getByTestId("style-scene-break-input")).toHaveValue("✽");
    expect(screen.getByTestId("style-previous-books-enabled")).not.toBeChecked();
    expect(
      screen.queryByTestId("style-previous-books-heading-input")
    ).not.toBeInTheDocument();
    expect(screen.getByTestId("style-save")).toBeDisabled();

    await user.click(screen.getByTestId("style-previous-books-enabled"));
    const heading = screen.getByTestId("style-previous-books-heading-input");
    expect(heading).toHaveValue("Volumele anterioare");
    await user.clear(heading);
    await user.type(heading, "Cărțile anterioare");

    expect(screen.getByTestId("style-save")).toBeEnabled();
    await user.click(screen.getByTestId("style-save"));

    expect(commands.saveBookStyleOptions).toHaveBeenCalledWith(
      "/tmp/synthetic-book.md",
      {
        title_page_series_star: "★",
        scene_break: "✽",
        previous_books_enabled: true,
        previous_books_heading: "Cărțile anterioare",
      }
    );
    expect(commands.getBookStyleOptions).toHaveBeenCalledTimes(2);
    expect(screen.getByTestId("style-previous-books-heading-input")).toHaveValue(
      "Cărțile anterioare"
    );
    expect(screen.getByTestId("style-save")).toBeDisabled();
  });

  it("saves the disabled switch, keeps the heading hidden after reload, and sends the explicit resolved options", async () => {
    const user = userEvent.setup();
    const savedDisabled: BookStyleOptions = {
      title_page_series_star: "★",
      scene_break: "✽",
      previous_books_enabled: false,
      previous_books_heading: "Cărțile anterioare",
    };
    vi.mocked(commands.getBookStyleOptions)
      .mockResolvedValueOnce({ status: "ok", data: defaults })
      .mockResolvedValueOnce({ status: "ok", data: savedDisabled });
    vi.mocked(commands.saveBookStyleOptions).mockResolvedValueOnce({
      status: "ok",
      data: null,
    });

    await renderTab();

    const star = screen.getByTestId("style-series-star-input");
    await user.clear(star);
    await user.type(star, "★");
    const sceneBreak = screen.getByTestId("style-scene-break-input");
    await user.clear(sceneBreak);
    await user.type(sceneBreak, "✽");
    await user.click(screen.getByTestId("style-previous-books-enabled"));

    expect(
      screen.queryByTestId("style-previous-books-heading-input")
    ).not.toBeInTheDocument();
    await user.click(screen.getByTestId("style-save"));

    expect(commands.saveBookStyleOptions).toHaveBeenCalledWith(
      "/tmp/synthetic-book.md",
      savedDisabled
    );
    expect(
      screen.queryByTestId("style-previous-books-heading-input")
    ).not.toBeInTheDocument();
    expect(screen.getByTestId("style-previous-books-enabled")).not.toBeChecked();
    expect(screen.getByTestId("style-series-star-input")).toHaveValue("★");
    expect(screen.getByTestId("style-scene-break-input")).toHaveValue("✽");
    expect(screen.getByTestId("style-save")).toBeDisabled();
  });
});
