import { useEffect } from "react";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { toast } from "sonner";
import { commands, type GitRebaseConflict } from "../bindings";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { BuildReportProvider } from "../contexts/BuildReportContext";
import { setFolder } from "../contexts/actions";
import { GitSyncPanel } from "./GitSyncPanel";
import { ProcessingPanel } from "./ProcessingPanel";

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

const mockedCommands = vi.mocked(commands);
const FOLDER = "/library/rebase-recovery";

const conflict: GitRebaseConflict = {
  repository_path: FOLDER,
  branch: "main",
  remote_ref: "origin/main",
  files: ["manuscript.md", "chapters/one.md"],
  instructions:
    "IrieBook aborted the automatic Git rebase and restored the repository to its previous local state. Please resolve the rebase conflict in this repository so IrieBook can continue.\n\n" +
    "Repository: /library/rebase-recovery\nBranch: main\nRemote branch: origin/main\n\n" +
    "Run:\n" +
    "git -C '/library/rebase-recovery' fetch origin\n" +
    "git -C '/library/rebase-recovery' rebase 'origin/main'\n\n" +
    "Resolve the conflicts, stage each resolved file, then continue:\n" +
    "git -C '/library/rebase-recovery' add <resolved-file>\n" +
    "git -C '/library/rebase-recovery' rebase --continue\n\n" +
    "When the rebase finishes, return to IrieBook and retry Save to GitHub or Get latest.\n\n" +
    "Conflicted files from the canceled attempt:\n- manuscript.md\n- chapters/one.md",
};

const originalClipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");

function installClipboard(writeText: ReturnType<typeof vi.fn>) {
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText },
  });
}

function SelectedFolder({ children }: { children: React.ReactNode }) {
  const { dispatch } = useAppContext();
  useEffect(() => {
    dispatch(setFolder(FOLDER));
  }, [dispatch]);
  return <>{children}</>;
}

function renderSyncPanel() {
  return render(
    <AppProvider>
      <SelectedFolder>
        <GitSyncPanel />
      </SelectedFolder>
    </AppProvider>,
  );
}

function renderProcessingPanel() {
  return render(
    <AppProvider>
      <BuildReportProvider>
        <SelectedFolder>
          <ProcessingPanel />
        </SelectedFolder>
      </BuildReportProvider>
    </AppProvider>,
  );
}

function mockRemoteGitState() {
  mockedCommands.githubCheckAuth.mockResolvedValue({ status: "ok", data: true });
  mockedCommands.gitCheckInitialized.mockResolvedValue({ status: "ok", data: true });
  mockedCommands.gitGetStatus.mockResolvedValue({ status: "ok", data: { status: "Clean" } });
  mockedCommands.gitGetWorkspaceMode.mockResolvedValue({ status: "ok", data: "RemoteSync" });
  mockedCommands.gitGetLog.mockResolvedValue({ status: "ok", data: [] });
  mockedCommands.openBrowser.mockResolvedValue({ status: "ok", data: null });
  mockedCommands.githubStoreToken.mockResolvedValue({ status: "ok", data: null });
  mockedCommands.githubLogout.mockResolvedValue({ status: "ok", data: null });
}

function expectRecoveryDialogWithExactInstructions() {
  const instructions = screen.getByTestId("git-conflict-instructions");
  expect(instructions.textContent).toBe(conflict.instructions);
  expect(instructions).toHaveAttribute("aria-label", "git.conflict.instructionsLabel");
  expect(instructions).toHaveClass("select-text");
  expect(screen.getByTestId("git-conflict-dialog")).toBeInTheDocument();

  const copy = screen.getByRole("button", { name: "git.conflict.copy" });
  expect(copy.querySelector("svg")).not.toBeNull();
  return copy;
}

describe("Git rebase conflict dialog acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockRemoteGitState();
  });

  afterEach(() => {
    cleanup();
    if (originalClipboard) {
      Object.defineProperty(navigator, "clipboard", originalClipboard);
    } else {
      delete (navigator as { clipboard?: unknown }).clipboard;
    }
  });

  it("Save conflict opens the core recovery prompt and the copy icon copies the exact instructions", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    const user = userEvent.setup();
    installClipboard(writeText);
    mockedCommands.editorialGitSave.mockResolvedValue({
      status: "ok",
      data: { settlements: [], message: null, error: null, conflict },
    });
    renderSyncPanel();

    await waitFor(() => {
      expect(screen.getByText("git.sync.actions.saveToCloud").closest("button")).toBeEnabled();
    });
    await user.click(screen.getByText("git.sync.actions.saveToCloud").closest("button")!);
    const input = await screen.findByPlaceholderText("git.sync.actions.enterRevision");
    await user.type(input, "Save conflicting local edit");
    const dialog = input.parentElement as HTMLElement;
    await user.click(
      within(dialog).getByRole("button", { name: "git.sync.actions.saveToCloudGithub" }),
    );

    await waitFor(() => {
      expect(mockedCommands.editorialGitSave).toHaveBeenCalledWith({
        workspace_path: FOLDER,
        message: "Save conflicting local edit",
        editors: [],
      });
    });
    const copy = await screen.findByRole("button", { name: "git.conflict.copy" });
    expect(copy).toBe(screen.getByTestId("git-conflict-copy"));
    expect(expectRecoveryDialogWithExactInstructions()).toBe(copy);
    expect(screen.queryByPlaceholderText("git.sync.actions.enterRevision")).not.toBeInTheDocument();
    expect(screen.queryByText("Save successful")).not.toBeInTheDocument();

    await user.click(copy);
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledTimes(1);
    });
    expect(writeText).toHaveBeenCalledWith(conflict.instructions);
    expect(toast.success).toHaveBeenCalled();

    await user.click(screen.getByTestId("git-conflict-close"));
    await waitFor(() => {
      expect(screen.queryByTestId("git-conflict-dialog")).not.toBeInTheDocument();
    });
  });

  it("Get latest conflict from the processing panel shows the same copyable recovery prompt", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    const user = userEvent.setup();
    installClipboard(writeText);
    mockedCommands.editorialGetLatest.mockResolvedValue({
      status: "ok",
      data: { settlements: [], message: null, error: null, conflict },
    });
    renderProcessingPanel();

    await waitFor(() => {
      expect(screen.getByText("git.sync.actions.sync").closest("button")).toBeEnabled();
    });
    await user.click(screen.getByText("git.sync.actions.sync").closest("button")!);

    await waitFor(() => {
      expect(mockedCommands.editorialGetLatest).toHaveBeenCalledWith({
        workspace_path: FOLDER,
        editors: [],
      });
    });
    const copy = await screen.findByRole("button", { name: "git.conflict.copy" });
    expectRecoveryDialogWithExactInstructions();

    await user.click(copy);
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith(conflict.instructions);
    });
    expect(toast.error).not.toHaveBeenCalled();
  });
});
