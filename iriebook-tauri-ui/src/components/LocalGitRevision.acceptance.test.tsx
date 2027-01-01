import { useEffect } from "react";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { BuildReportProvider } from "../contexts/BuildReportContext";
import { setFolder } from "../contexts/actions";
import { GitSyncPanel } from "./GitSyncPanel";
import { ProcessingPanel } from "./ProcessingPanel";

const mockedCommands = vi.mocked(commands);
const FOLDER = "/library/local-revision";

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

function mockGitState({
  mode = "LocalRevision" as "LocalRevision" | "RemoteSync",
  authenticated = false,
} = {}) {
  mockedCommands.githubCheckAuth.mockResolvedValue({ status: "ok", data: authenticated });
  mockedCommands.gitCheckInitialized.mockResolvedValue({ status: "ok", data: true });
  mockedCommands.gitGetStatus.mockResolvedValue({ status: "ok", data: { status: "Clean" } });
  mockedCommands.gitGetWorkspaceMode.mockResolvedValue({ status: "ok", data: mode });
  mockedCommands.gitGetLog.mockResolvedValue({ status: "ok", data: [] });
  mockedCommands.editorialGitSave.mockResolvedValue({
    status: "ok",
    data: {
      settlements: [],
      message: "Revision saved successfully",
      error: null,
      conflict: null,
    },
  });
  mockedCommands.openBrowser.mockResolvedValue({ status: "ok", data: null });
  mockedCommands.githubStoreToken.mockResolvedValue({ status: "ok", data: null });
  mockedCommands.githubLogout.mockResolvedValue({ status: "ok", data: null });
}

async function confirmSave(label: string, message: string) {
  const user = userEvent.setup();
  await user.click(screen.getByText(label).closest("button")!);
  const input = await screen.findByPlaceholderText("git.sync.actions.enterRevision");
  await user.type(input, message);
  const dialog = input.parentElement as HTMLElement;
  await user.click(within(dialog).getByRole("button", { name: label }));
  return input;
}

describe("Local Git revision acceptance", () => {
  beforeEach(() => {
    vi.resetAllMocks();
  });

  afterEach(() => {
    cleanup();
  });

  it("GitSyncPanel keeps local save available while disconnected and submits the editorial save intent", async () => {
    mockGitState({ mode: "LocalRevision", authenticated: false });
    renderSyncPanel();

    await waitFor(() => {
      expect(screen.getByText("git.sync.actions.saveRevision")).toBeInTheDocument();
    });
    expect(screen.getByText("git.auth.notConnected")).toBeInTheDocument();
    expect(screen.getByText("git.auth.connect").closest("button")).toBeEnabled();
    expect(screen.queryByText("git.sync.actions.saveToCloud")).not.toBeInTheDocument();
    expect(screen.queryByText("git.auth.disconnect")).not.toBeInTheDocument();
    const latest = screen.getByText("git.sync.actions.sync").closest("button")!;
    expect(latest).toBeDisabled();
    expect(latest).toHaveAttribute("title", "git.sync.actions.getLatestUnavailable");

    await confirmSave("git.sync.actions.saveRevision", "Local revision acceptance");
    await waitFor(() => {
      expect(mockedCommands.editorialGitSave).toHaveBeenCalledWith({
        workspace_path: FOLDER,
        message: "Local revision acceptance",
        editors: [],
      });
    });
    await waitFor(() => {
      expect(screen.getByText("Revision saved successfully")).toBeInTheDocument();
    });
    expect(mockedCommands.gitSave).not.toHaveBeenCalled();
    expect(mockedCommands.gitSync).not.toHaveBeenCalled();
    expect(screen.getByText("git.sync.actions.sync").closest("button")).toBeDisabled();
  });

  it("GitSyncPanel follows the core-owned local mode even when a GitHub connection is present", async () => {
    mockGitState({ mode: "LocalRevision", authenticated: true });
    renderSyncPanel();

    await waitFor(() => {
      expect(screen.getByText("git.sync.actions.saveRevision")).toBeInTheDocument();
    });
    expect(screen.getByText("git.auth.disconnect")).toBeInTheDocument();
    expect(screen.queryByText("git.sync.actions.saveToCloud")).not.toBeInTheDocument();
    const latest = screen.getByText("git.sync.actions.sync").closest("button")!;
    expect(latest).toBeDisabled();
    expect(latest).toHaveAttribute("title", "git.sync.actions.getLatestUnavailable");
  });

  it("ProcessingPanel uses local revision labels and disables Get latest in local mode", async () => {
    mockGitState({ mode: "LocalRevision", authenticated: false });
    renderProcessingPanel();

    await waitFor(() => {
      expect(screen.getByText("git.sync.actions.saveRevision")).toBeInTheDocument();
    });
    expect(screen.queryByText("git.sync.actions.saveToCloud")).not.toBeInTheDocument();
    const latest = screen.getByText("git.sync.actions.sync").closest("button")!;
    expect(latest).toBeDisabled();
    expect(latest).toHaveAttribute("title", "git.sync.actions.getLatestUnavailable");

    await confirmSave("git.sync.actions.saveRevision", "Processing panel local revision");
    await waitFor(() => {
      expect(mockedCommands.editorialGitSave).toHaveBeenCalledWith({
        workspace_path: FOLDER,
        message: "Processing panel local revision",
        editors: [],
      });
    });
    await waitFor(() => {
      expect(screen.queryByPlaceholderText("git.sync.actions.enterRevision")).not.toBeInTheDocument();
    });
    expect(mockedCommands.gitSync).not.toHaveBeenCalled();
  });

  it("restores GitHub labels and enabled Get latest in core-owned remote mode", async () => {
    mockGitState({ mode: "RemoteSync", authenticated: true });
    renderSyncPanel();

    await waitFor(() => {
      expect(screen.getByText("git.sync.actions.saveToCloud")).toBeInTheDocument();
    });
    expect(screen.queryByText("git.sync.actions.saveRevision")).not.toBeInTheDocument();
    const latest = screen.getByText("git.sync.actions.sync").closest("button")!;
    expect(latest).toBeEnabled();
    expect(latest).not.toHaveAttribute("title");

    const user = userEvent.setup();
    await user.click(screen.getByText("git.sync.actions.saveToCloud").closest("button")!);
    const input = await screen.findByPlaceholderText("git.sync.actions.enterRevision");
    expect(within(input.parentElement as HTMLElement)
      .getByRole("button", { name: "git.sync.actions.saveToCloudGithub" })).toBeInTheDocument();

    cleanup();
    renderProcessingPanel();
    await waitFor(() => {
      expect(screen.getByText("git.sync.actions.saveToCloud")).toBeInTheDocument();
    });
    expect(screen.queryByText("git.sync.actions.saveRevision")).not.toBeInTheDocument();
    const processingLatest = screen.getByText("git.sync.actions.sync").closest("button")!;
    expect(processingLatest).toBeEnabled();
    expect(processingLatest).not.toHaveAttribute("title");
  });
});
