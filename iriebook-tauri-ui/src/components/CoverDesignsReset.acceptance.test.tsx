import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CoverDesignsTab } from "./CoverDesignsTab";
import { commands, type CoverDesignsState } from "../bindings";

const mockedCommands = vi.mocked(commands);

const OLD_DIGEST = "a".repeat(64);
const NEW_DIGEST = "b".repeat(64);

function designs(state: Partial<Record<string, unknown>> = {}): CoverDesignsState {
  const canonical = {
    name: "canonical",
    sha256: OLD_DIGEST,
    thumbnail_path: `/workspace/.iriebook/design-thumbnails/canonical-${OLD_DIGEST}.png`,
    used_by: ["book-a"],
    problem: null,
    ...(state.canonical as object),
  };
  const noir = {
    name: "noir",
    sha256: "c".repeat(64),
    thumbnail_path: null,
    used_by: [],
    problem: null,
    ...(state.noir as object),
  };
  return { designs: [canonical, noir] };
}

async function openMenu(user: ReturnType<typeof userEvent.setup>, name: string) {
  await user.click(await screen.findByTestId(`cover-design-menu-${name}`));
}

describe("Cover designs reset-to-default acceptance", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mockedCommands.coverDesignsState.mockResolvedValue({
      status: "ok",
      data: designs(),
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("offers reset in the per-design actions menu and confirms before replacing", async () => {
    render(<CoverDesignsTab />);

    const user = userEvent.setup();
    expect(await screen.findByTestId("cover-design-menu-canonical")).toBeInTheDocument();
    await openMenu(user, "canonical");

    // The menu carries the design's actions, including reset.
    expect(await screen.findByTestId("cover-design-open-canonical")).toBeInTheDocument();
    expect(screen.getByTestId("cover-design-duplicate-canonical")).toBeInTheDocument();
    expect(screen.getByTestId("cover-design-rename-canonical")).toBeInTheDocument();
    expect(screen.getByTestId("cover-design-delete-canonical")).toBeInTheDocument();
    const reset = screen.getByTestId("cover-design-reset-canonical");
    // Resetting is an edit, so it stays available for a design that a book uses.
    expect(reset).toBeEnabled();

    await user.click(reset);
    expect(await screen.findByTestId("confirm-dialog")).toBeInTheDocument();
    expect(screen.getByText("cover.designs.resetTitle")).toBeInTheDocument();
    expect(screen.getByText("cover.designs.resetConfirm")).toBeInTheDocument();

    // Cancelling does not touch the design.
    await user.click(screen.getByTestId("confirm-dialog-cancel"));
    await waitFor(() =>
      expect(screen.queryByTestId("confirm-dialog")).not.toBeInTheDocument()
    );
    expect(mockedCommands.coverDesignResetToDefault).not.toHaveBeenCalled();
  });

  it("replaces the design after confirmation and refreshes its thumbnail", async () => {
    mockedCommands.coverDesignResetToDefault.mockResolvedValue({
      status: "ok",
      data: designs({
        canonical: {
          sha256: NEW_DIGEST,
          thumbnail_path: `/workspace/.iriebook/design-thumbnails/canonical-${NEW_DIGEST}.png`,
        },
      }),
    });
    render(<CoverDesignsTab />);

    const user = userEvent.setup();
    await openMenu(user, "canonical");
    await user.click(await screen.findByTestId("cover-design-reset-canonical"));
    await user.click(await screen.findByTestId("confirm-dialog-confirm"));

    await waitFor(() =>
      expect(mockedCommands.coverDesignResetToDefault).toHaveBeenCalledWith("canonical")
    );
    // The returned state is applied: the row keeps its usage and shows the
    // thumbnail keyed by the new digest.
    await waitFor(() =>
      expect(screen.getByTestId("cover-design-thumbnail-canonical")).toHaveAttribute(
        "src",
        `file:///workspace/.iriebook/design-thumbnails/canonical-${NEW_DIGEST}.png`
      )
    );
    expect(screen.getByTestId("cover-design-row-canonical")).toHaveAttribute(
      "data-used-by",
      "1"
    );
    expect(screen.queryByTestId("confirm-dialog")).not.toBeInTheDocument();
  });

  it("surfaces a missing-design refusal and keeps the list", async () => {
    mockedCommands.coverDesignsState.mockResolvedValue({
      status: "ok",
      data: {
        designs: [
          ...designs().designs,
          {
            name: "gone",
            sha256: "d".repeat(64),
            thumbnail_path: null,
            used_by: [],
            problem: null,
          },
        ],
      },
    });
    mockedCommands.coverDesignResetToDefault.mockResolvedValue({
      status: "error",
      error: { code: "missing_design", message: 'design "gone" does not exist' },
    });
    render(<CoverDesignsTab />);

    const user = userEvent.setup();
    await openMenu(user, "gone");
    await user.click(await screen.findByTestId("cover-design-reset-gone"));
    await user.click(await screen.findByTestId("confirm-dialog-confirm"));

    expect(await screen.findByTestId("cover-designs-error")).toHaveTextContent(
      'design "gone" does not exist'
    );
    expect(screen.getByTestId("cover-design-row-gone")).toBeInTheDocument();
  });
});
