import { useEffect } from "react";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { setFolder } from "../contexts/actions";
import { GitSyncPanel } from "./GitSyncPanel";

const mockedCommands = vi.mocked(commands);

function SelectedFolder({ children }: { children: React.ReactNode }) {
  const { dispatch } = useAppContext();
  useEffect(() => {
    dispatch(setFolder("/tmp/library"));
  }, [dispatch]);
  return <>{children}</>;
}

function renderWithFolder() {
  return render(
    <AppProvider>
      <SelectedFolder>
        <GitSyncPanel />
      </SelectedFolder>
    </AppProvider>
  );
}

function mockRepository(status: "Clean" | "Uninitialized", mode: "LocalRevision" | "RemoteSync", authenticated: boolean) {
  mockedCommands.githubCheckAuth.mockResolvedValue({ status: "ok", data: authenticated });
  mockedCommands.gitCheckInitialized.mockResolvedValue({ status: "ok", data: status !== "Uninitialized" });
  mockedCommands.gitGetStatus.mockResolvedValue({ status: "ok", data: { status } });
  mockedCommands.gitGetWorkspaceMode.mockResolvedValue({ status: "ok", data: mode });
  mockedCommands.gitGetLog.mockResolvedValue({ status: "ok", data: [] });
}

describe("GitSyncPanel local revision mode", () => {
  beforeEach(() => {
    vi.resetAllMocks();
  });

  afterEach(() => {
    cleanup();
  });

  it("keeps local save and reset available when disconnected while disabling get latest", async () => {
    mockRepository("Clean", "LocalRevision", false);
    renderWithFolder();

    await waitFor(() => {
      expect(screen.getByText("git.sync.actions.saveRevision")).toBeInTheDocument();
    });
    expect(screen.getByText("git.auth.notConnected")).toBeInTheDocument();
    expect(screen.queryByText("git.sync.actions.saveToCloud")).not.toBeInTheDocument();
    expect(screen.getByText("git.sync.actions.reset")).toBeInTheDocument();
    const latest = screen.getByText("git.sync.actions.sync").closest("button")!;
    expect(latest).toBeDisabled();
    expect(latest).toHaveAttribute("title", "git.sync.actions.getLatestUnavailable");
  });

  it("offers Save revision and Clone Repository before the first local save", async () => {
    mockRepository("Uninitialized", "LocalRevision", false);
    renderWithFolder();

    await waitFor(() => {
      expect(screen.getByText("git.sync.actions.saveRevision")).toBeInTheDocument();
    });
    expect(screen.getByText("git.sync.actions.clone")).toBeInTheDocument();
    expect(screen.queryByText("git.sync.actions.reset")).not.toBeInTheDocument();
  });

  it("keeps Clone Repository enabled for an authenticated but uninitialized folder", async () => {
    mockRepository("Uninitialized", "LocalRevision", true);
    renderWithFolder();

    await waitFor(() => {
      expect(screen.getByText("git.sync.actions.clone")).toBeInTheDocument();
    });
    expect(screen.getByText("git.sync.actions.clone").closest("button")).not.toBeDisabled();
    expect(screen.getByText("git.auth.disconnect")).toBeInTheDocument();
  });

  it("uses the local label for the commit dialog confirmation", async () => {
    const user = userEvent.setup();
    mockRepository("Clean", "LocalRevision", false);
    renderWithFolder();

    await waitFor(() => {
      expect(screen.getByText("git.sync.actions.saveRevision")).toBeInTheDocument();
    });
    await user.click(screen.getByText("git.sync.actions.saveRevision").closest("button")!);
    expect(screen.getAllByText("git.sync.actions.saveRevision")).toHaveLength(2);
  });

  it("keeps GitHub labels and enables get latest when remote sync is available", async () => {
    const user = userEvent.setup();
    mockRepository("Clean", "RemoteSync", true);
    renderWithFolder();

    await waitFor(() => {
      expect(screen.getByText("git.sync.actions.saveToCloud")).toBeInTheDocument();
    });
    expect(screen.queryByText("git.sync.actions.saveRevision")).not.toBeInTheDocument();
    const latest = screen.getByText("git.sync.actions.sync").closest("button")!;
    expect(latest).not.toBeDisabled();
    expect(latest).not.toHaveAttribute("title");

    await user.click(screen.getByText("git.sync.actions.saveToCloud").closest("button")!);
    expect(screen.getByText("git.sync.actions.saveToCloudGithub")).toBeInTheDocument();
  });
});
