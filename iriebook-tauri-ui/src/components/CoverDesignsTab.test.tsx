import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CoverDesignsTab } from "./CoverDesignsTab";
import { commands } from "../bindings";

const mockedCommands = vi.mocked(commands);

const state = {
  designs: [
    {
      name: "canonical",
      sha256: "a".repeat(64),
      thumbnail_path: "/workspace/.iriebook/design-thumbnails/canonical.png",
      used_by: ["book-a"],
      problem: null,
    },
    {
      name: "noir",
      sha256: "c".repeat(64),
      thumbnail_path: null,
      used_by: [],
      problem: null,
    },
  ],
};

describe("CoverDesignsTab", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mockedCommands.coverDesignsState.mockResolvedValue({ status: "ok", data: state });
  });

  afterEach(() => {
    cleanup();
  });

  it("lists workspace designs with usage and thumbnails", async () => {
    render(<CoverDesignsTab />);

    expect(await screen.findByTestId("cover-design-row-canonical")).toHaveAttribute(
      "data-used-by",
      "1"
    );
    expect(screen.getByTestId("cover-design-usage-canonical")).toHaveTextContent(
      "cover.designs.usedBy"
    );
    expect(screen.getByTestId("cover-design-usage-noir")).toHaveTextContent(
      "cover.designs.unused"
    );
    expect(screen.getByTestId("cover-design-thumbnail-canonical")).toHaveAttribute(
      "src",
      "file:///workspace/.iriebook/design-thumbnails/canonical.png"
    );
  });

  it("creates a design from a name prompt", async () => {
    vi.spyOn(window, "prompt").mockReturnValue("fresh");
    mockedCommands.coverDesignCreate.mockResolvedValue({
      status: "ok",
      data: { designs: [...state.designs] },
    });
    render(<CoverDesignsTab />);

    const user = userEvent.setup();
    await user.click(await screen.findByTestId("cover-design-create"));
    await waitFor(() =>
      expect(mockedCommands.coverDesignCreate).toHaveBeenCalledWith("fresh")
    );
  });

  it("refuses to delete a design that a book uses", async () => {
    render(<CoverDesignsTab />);

    expect(await screen.findByTestId("cover-design-delete-canonical")).toBeDisabled();
    expect(screen.getByTestId("cover-design-delete-noir")).toBeEnabled();
  });

  it("surfaces a lifecycle failure without dropping the list", async () => {
    vi.spyOn(window, "confirm").mockReturnValue(true);
    mockedCommands.coverDesignDelete.mockResolvedValue({
      status: "error",
      error: { code: "design_in_use", message: "design is used by 1 book" },
    });
    render(<CoverDesignsTab />);

    const user = userEvent.setup();
    await user.click(await screen.findByTestId("cover-design-delete-noir"));

    expect(await screen.findByTestId("cover-designs-error")).toHaveTextContent(
      "design is used by 1 book"
    );
    expect(screen.getByTestId("cover-design-row-noir")).toBeInTheDocument();
  });
});
