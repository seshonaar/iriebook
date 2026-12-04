//! Acceptance for the book Cover tab's source toggle.
//!
//! Complements `BookCoverTab.test.tsx` with the lifecycle behaviour the tab
//! relies on: the selected source is local state, so it survives a re-render
//! but resets when the Cover tab unmounts (Radix unmounts inactive tabs).

import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { BookCoverTab } from "./BookCoverTab";

vi.mock("./CoverPanel", () => ({
  CoverPanel: ({ bookPath }: { bookPath: string }) => (
    <div data-testid="cover-design-panel">{bookPath}</div>
  ),
}));

vi.mock("./ExistingCover", () => ({
  ExistingCover: ({ coverImagePath }: { coverImagePath: string | null }) => (
    <div data-testid="cover-existing-panel">{coverImagePath ?? "none"}</div>
  ),
}));

const props = {
  bookPath: "/tmp/book.md",
  coverImagePath: "/tmp/book/cover.jpg",
  onReplaceCover: vi.fn(),
};

describe("BookCoverTab source acceptance", () => {
  afterEach(cleanup);

  it("starts on Design here and keeps the chosen source while mounted", async () => {
    const user = userEvent.setup();
    const { rerender } = render(<BookCoverTab {...props} />);

    expect(screen.getByTestId("cover-source-design")).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    expect(screen.getByTestId("cover-design-panel")).toBeInTheDocument();

    await user.click(screen.getByTestId("cover-source-existing"));
    expect(screen.getByTestId("cover-source-existing")).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    expect(screen.queryByTestId("cover-design-panel")).not.toBeInTheDocument();
    expect(screen.getByTestId("cover-existing-panel")).toHaveTextContent(
      "/tmp/book/cover.jpg"
    );

    rerender(<BookCoverTab {...props} />);
    expect(screen.getByTestId("cover-source-existing")).toHaveAttribute(
      "aria-pressed",
      "true"
    );
  });

  it("returns to Design here when the Cover tab remounts", async () => {
    const user = userEvent.setup();
    const first = render(<BookCoverTab {...props} />);

    await user.click(screen.getByTestId("cover-source-existing"));
    expect(screen.getByTestId("cover-source-existing")).toHaveAttribute(
      "aria-pressed",
      "true"
    );

    first.unmount();
    render(<BookCoverTab {...props} />);

    expect(screen.getByTestId("cover-source-design")).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    expect(screen.getByTestId("cover-design-panel")).toBeInTheDocument();
    expect(screen.queryByTestId("cover-existing-panel")).not.toBeInTheDocument();
  });
});
