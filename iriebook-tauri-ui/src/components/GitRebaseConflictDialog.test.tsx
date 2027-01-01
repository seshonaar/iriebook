import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import type { GitRebaseConflict } from "../bindings";
import { GitRebaseConflictDialog } from "./GitRebaseConflictDialog";

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

const conflict: GitRebaseConflict = {
  repository_path: "/library/My Book",
  branch: "master",
  remote_ref: "origin/master",
  files: ["manuscript.md"],
  instructions:
    "Resolve the Git rebase conflict in /library/My Book:\ngit -C '/library/My Book' rebase 'origin/master'",
};

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("GitRebaseConflictDialog", () => {
  it("shows the core recovery instructions and copies them with the icon button", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });
    const onClose = vi.fn();
    render(<GitRebaseConflictDialog conflict={conflict} onClose={onClose} />);

    expect(screen.getByTestId("git-conflict-dialog")).toBeInTheDocument();
    expect(screen.getByTestId("git-conflict-instructions").textContent).toBe(
      conflict.instructions,
    );

    await userEvent.click(screen.getByTestId("git-conflict-copy"));
    expect(writeText).toHaveBeenCalledWith(conflict.instructions);
    expect(toast.success).toHaveBeenCalled();
  });

  it("reports a clipboard failure and closes from the close button", async () => {
    const writeText = vi.fn().mockRejectedValue(new Error("clipboard unavailable"));
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });
    const onClose = vi.fn();
    render(<GitRebaseConflictDialog conflict={conflict} onClose={onClose} />);

    await userEvent.click(screen.getByTestId("git-conflict-copy"));
    expect(toast.error).toHaveBeenCalled();

    await userEvent.click(screen.getByTestId("git-conflict-close"));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("renders nothing while there is no conflict", () => {
    render(<GitRebaseConflictDialog conflict={null} onClose={vi.fn()} />);
    expect(screen.queryByTestId("git-conflict-dialog")).not.toBeInTheDocument();
  });
});
