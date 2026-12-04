import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { BookCoverTab } from "./BookCoverTab";

vi.mock("./CoverPanel", () => ({
  CoverPanel: ({
    bookPath,
    onAdopted,
  }: {
    bookPath: string;
    onAdopted?: (coverPath: string | null) => void;
  }) => (
    <div data-testid="cover-design-panel">
      <span>{bookPath}</span>
      <button type="button" onClick={() => onAdopted?.("/tmp/book/cover.jpg")}>
        adopt
      </button>
    </div>
  ),
}));

vi.mock("./ExistingCover", () => ({
  ExistingCover: ({
    coverImagePath,
    onReplaceCover,
  }: {
    coverImagePath: string | null;
    onReplaceCover: () => void | Promise<void>;
  }) => (
    <button type="button" data-testid="cover-existing-panel" onClick={onReplaceCover}>
      existing:{coverImagePath ?? "none"}
    </button>
  ),
}));

describe("BookCoverTab", () => {
  afterEach(cleanup);

  it("starts on Design here and switches between both cover paths", async () => {
    const user = userEvent.setup();
    const onReplaceCover = vi.fn();
    const onAdopted = vi.fn();

    render(
      <BookCoverTab
        bookPath="/tmp/book.md"
        coverImagePath="/tmp/book/cover.jpg"
        onReplaceCover={onReplaceCover}
        onAdopted={onAdopted}
      />
    );

    const design = screen.getByTestId("cover-source-design");
    const existing = screen.getByTestId("cover-source-existing");

    expect(design).toHaveAttribute("aria-pressed", "true");
    expect(existing).toHaveAttribute("aria-pressed", "false");
    expect(screen.getByTestId("cover-design-panel")).toHaveTextContent("/tmp/book.md");
    expect(screen.queryByTestId("cover-existing-panel")).not.toBeInTheDocument();

    await user.click(existing);

    expect(existing).toHaveAttribute("aria-pressed", "true");
    expect(design).toHaveAttribute("aria-pressed", "false");
    expect(screen.queryByTestId("cover-design-panel")).not.toBeInTheDocument();
    expect(screen.getByTestId("cover-existing-panel")).toHaveTextContent(
      "existing:/tmp/book/cover.jpg"
    );

    await user.click(screen.getByTestId("cover-existing-panel"));
    expect(onReplaceCover).toHaveBeenCalledTimes(1);

    await user.click(design);

    expect(design).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByTestId("cover-design-panel")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "adopt" }));
    expect(onAdopted).toHaveBeenCalledWith("/tmp/book/cover.jpg");
  });
});
