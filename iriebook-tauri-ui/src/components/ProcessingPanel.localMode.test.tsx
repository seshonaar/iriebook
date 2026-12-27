import { useEffect } from "react";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { setFolder } from "../contexts/actions";
import { BuildReportProvider } from "../contexts/BuildReportContext";
import { ProcessingPanel } from "./ProcessingPanel";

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
      <BuildReportProvider>
        <SelectedFolder>
          <ProcessingPanel />
        </SelectedFolder>
      </BuildReportProvider>
    </AppProvider>
  );
}

describe("ProcessingPanel local revision labels", () => {
  beforeEach(() => {
    vi.resetAllMocks();
  });

  afterEach(() => {
    cleanup();
  });

  it("shows Save revision and disables get latest in local mode", async () => {
    mockedCommands.gitGetWorkspaceMode.mockResolvedValue({ status: "ok", data: "LocalRevision" });
    renderWithFolder();

    await waitFor(() => {
      expect(screen.getByText("git.sync.actions.saveRevision")).toBeInTheDocument();
    });
    expect(screen.queryByText("git.sync.actions.saveToCloud")).not.toBeInTheDocument();
    const latest = screen.getByText("git.sync.actions.sync").closest("button")!;
    expect(latest).toBeDisabled();
    expect(latest).toHaveAttribute("title", "git.sync.actions.getLatestUnavailable");
  });

  it("keeps GitHub labels and enables get latest when remote sync is available", async () => {
    mockedCommands.gitGetWorkspaceMode.mockResolvedValue({ status: "ok", data: "RemoteSync" });
    renderWithFolder();

    await waitFor(() => {
      expect(screen.getByText("git.sync.actions.saveToCloud")).toBeInTheDocument();
    });
    expect(screen.queryByText("git.sync.actions.saveRevision")).not.toBeInTheDocument();
    expect(screen.getByText("git.sync.actions.sync").closest("button")).not.toBeDisabled();
  });
});
