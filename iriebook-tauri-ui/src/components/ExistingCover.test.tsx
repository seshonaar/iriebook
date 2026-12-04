import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ExistingCover } from "./ExistingCover";

vi.mock("./CoverImage", () => ({
  CoverImage: ({
    coverImagePath,
    onReplaceCover,
  }: {
    coverImagePath: string | null;
    onReplaceCover: () => void;
  }) => (
    <button type="button" data-testid="cover-image" onClick={onReplaceCover}>
      {coverImagePath ?? "none"}
    </button>
  ),
}));

describe("ExistingCover", () => {
  afterEach(cleanup);

  it("shows the current image and routes both replace affordances to the parent", async () => {
    const user = userEvent.setup();
    const onReplaceCover = vi.fn();

    render(
      <ExistingCover
        coverImagePath="/tmp/book/cover.jpg"
        onReplaceCover={onReplaceCover}
      />
    );

    expect(screen.getByTestId("cover-image")).toHaveTextContent("/tmp/book/cover.jpg");
    expect(screen.getByText("cover.existing.selected")).toBeInTheDocument();

    await user.click(screen.getByTestId("cover-change-image"));
    expect(onReplaceCover).toHaveBeenCalledTimes(1);

    await user.click(screen.getByTestId("cover-image"));
    expect(onReplaceCover).toHaveBeenCalledTimes(2);
  });

  it("explains when the book has no cover image yet", () => {
    render(<ExistingCover coverImagePath={null} onReplaceCover={vi.fn()} />);

    expect(screen.getByText("cover.existing.none")).toBeInTheDocument();
    expect(screen.getByTestId("cover-change-image")).toBeEnabled();
  });

  it("disables the change button while the replacement is in flight", async () => {
    const user = userEvent.setup();
    let finish: () => void = () => {};
    const pending = new Promise<void>((resolve) => {
      finish = resolve;
    });

    render(
      <ExistingCover
        coverImagePath="/tmp/book/cover.jpg"
        onReplaceCover={() => pending}
      />
    );

    const change = screen.getByTestId("cover-change-image");
    await user.click(change);

    expect(change).toBeDisabled();
    expect(change).toHaveTextContent("cover.existing.replacing");

    finish();
    await waitFor(() => expect(change).toBeEnabled());
    expect(change).toHaveTextContent("cover.existing.change");
  });
});
