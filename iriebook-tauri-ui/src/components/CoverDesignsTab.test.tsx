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

async function openMenu(user: ReturnType<typeof userEvent.setup>, name: string) {
  await user.click(await screen.findByTestId(`cover-design-menu-${name}`));
}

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

  it("creates a design from the in-app dialog", async () => {
    mockedCommands.coverDesignCreate.mockResolvedValue({
      status: "ok",
      data: { designs: [...state.designs] },
    });
    render(<CoverDesignsTab />);

    const user = userEvent.setup();
    await user.click(await screen.findByTestId("cover-design-create"));

    const input = await screen.findByTestId("prompt-dialog-input");
    expect(screen.getByTestId("prompt-dialog-submit")).toBeDisabled();
    await user.type(input, "fresh");
    await user.click(screen.getByTestId("prompt-dialog-submit"));

    await waitFor(() =>
      expect(mockedCommands.coverDesignCreate).toHaveBeenCalledWith("fresh")
    );
  });

  it("renames a design from a prefilled dialog", async () => {
    mockedCommands.coverDesignRename.mockResolvedValue({
      status: "ok",
      data: { designs: [...state.designs] },
    });
    render(<CoverDesignsTab />);

    const user = userEvent.setup();
    await openMenu(user, "noir");
    await user.click(await screen.findByTestId("cover-design-rename-noir"));

    const input = await screen.findByTestId("prompt-dialog-input");
    expect(input).toHaveValue("noir");
    await user.clear(input);
    await user.type(input, "noir-2");
    await user.click(screen.getByTestId("prompt-dialog-submit"));

    await waitFor(() =>
      expect(mockedCommands.coverDesignRename).toHaveBeenCalledWith("noir", "noir-2")
    );
  });

  it("names an imported design in the dialog", async () => {
    mockedCommands.selectFile.mockResolvedValue({
      status: "ok",
      data: "/tmp/pictures/noir.designcraft",
    });
    mockedCommands.coverDesignImport.mockResolvedValue({
      status: "ok",
      data: { designs: [...state.designs] },
    });
    render(<CoverDesignsTab />);

    const user = userEvent.setup();
    await user.click(await screen.findByTestId("cover-design-import"));

    const input = await screen.findByTestId("prompt-dialog-input");
    expect(input).toHaveValue("noir");
    await user.click(screen.getByTestId("prompt-dialog-submit"));

    await waitFor(() =>
      expect(mockedCommands.coverDesignImport).toHaveBeenCalledWith(
        "/tmp/pictures/noir.designcraft",
        "noir"
      )
    );
  });

  it("refuses to delete a design that a book uses", async () => {
    render(<CoverDesignsTab />);

    const user = userEvent.setup();
    await openMenu(user, "canonical");
    expect(await screen.findByTestId("cover-design-delete-canonical")).toHaveAttribute(
      "aria-disabled",
      "true"
    );

    await user.keyboard("{Escape}");
    await openMenu(user, "noir");
    expect(await screen.findByTestId("cover-design-delete-noir")).toBeEnabled();
  });

  it("resets a design from its menu after confirmation", async () => {
    mockedCommands.coverDesignResetToDefault.mockResolvedValue({
      status: "ok",
      data: { designs: [...state.designs] },
    });
    render(<CoverDesignsTab />);

    const user = userEvent.setup();
    await openMenu(user, "canonical");
    await user.click(await screen.findByTestId("cover-design-reset-canonical"));

    expect(await screen.findByTestId("confirm-dialog")).toBeInTheDocument();
    expect(screen.getByText(/cover\.designs\.resetConfirm/)).toBeInTheDocument();
    await user.click(screen.getByTestId("confirm-dialog-confirm"));

    await waitFor(() =>
      expect(mockedCommands.coverDesignResetToDefault).toHaveBeenCalledWith("canonical")
    );
  });

  it("surfaces a lifecycle failure without dropping the list", async () => {
    mockedCommands.coverDesignDelete.mockResolvedValue({
      status: "error",
      error: { code: "design_in_use", message: "design is used by 1 book" },
    });
    render(<CoverDesignsTab />);

    const user = userEvent.setup();
    await openMenu(user, "noir");
    await user.click(await screen.findByTestId("cover-design-delete-noir"));

    expect(await screen.findByTestId("confirm-dialog")).toBeInTheDocument();
    await user.click(screen.getByTestId("confirm-dialog-confirm"));

    expect(await screen.findByTestId("cover-designs-error")).toHaveTextContent(
      "design is used by 1 book"
    );
    expect(screen.getByTestId("cover-design-row-noir")).toBeInTheDocument();
  });
});
