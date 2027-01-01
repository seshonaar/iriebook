import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { fireEvent, render, waitFor, cleanup, screen } from "@testing-library/react";
import { GitHistoryPanel } from "./GitHistoryPanel";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { setFolder, setGitSyncStatus } from "../contexts/actions";
import { commands, type DiffComparison } from "../bindings";
import React, { useEffect } from "react";
import { chooseOption } from "../test/select";

function mockComparison(): DiffComparison {
  return {
    left_display_name: "Previous (abc1234)",
    right_display_name: "Current (abc1234)",
    diff: {
      segments: [
        { segment_type: "added", text: "Changed", context_header: null },
      ],
      stats: { added: 1, removed: 0, unchanged: 0 },
    },
  };
}

const commit = {
  hash: "abc1234",
  message: "Translate story",
  author: "Writer",
  timestamp: "1700000000",
};

const mockedCommands = vi.mocked(commands);

function GitHistoryPanelHarness() {
  const { state, dispatch } = useAppContext();

  useEffect(() => {
    dispatch(setFolder("/tmp/book-repo"));
    dispatch(setGitSyncStatus({ status: "Clean" }));
  }, [dispatch]);

  return (
    <>
      <GitHistoryPanel />
      <div data-testid="open-tabs">
        {state.openDiffTabs.map((tab) => tab.title).join("|")}
      </div>
    </>
  );
}

describe("GitHistoryPanel", () => {
  beforeEach(() => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    vi.setSystemTime(new Date("2025-04-15T12:00:00"));
    vi.resetAllMocks();
    mockedCommands.gitGetLog.mockResolvedValue({ status: "ok", data: [] });
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("loads commit history from the last three months by default", async () => {
    render(
      <AppProvider>
        <GitHistoryPanelHarness />
      </AppProvider>
    );

    const expectedSinceTimestamp = Math.floor(
      new Date("2025-01-15T00:00:00").getTime() / 1000
    );

    await waitFor(() => {
      expect(mockedCommands.gitGetLog).toHaveBeenCalledWith(
        "/tmp/book-repo",
        1000,
        expectedSinceTimestamp
      );
    });

    expect(screen.getByRole("combobox", { name: "git.history.range.label" })).toHaveTextContent(
      "git.history.range.threeMonths"
    );
  });

  it("loads all commit history when beginning is selected", async () => {
    render(
      <AppProvider>
        <GitHistoryPanelHarness />
      </AppProvider>
    );

    await waitFor(() => {
      expect(mockedCommands.gitGetLog).toHaveBeenCalled();
    });

    await chooseOption(
      screen.getByRole("combobox", { name: "git.history.range.label" }),
      "git.history.range.beginning"
    );

    await waitFor(() => {
      expect(mockedCommands.gitGetLog).toHaveBeenLastCalledWith(
        "/tmp/book-repo",
        1000,
        null
      );
    });
  });

  it("opens one tab per virtual book using its display name", async () => {
    mockedCommands.gitGetLog.mockResolvedValue({ status: "ok", data: [commit] });
    mockedCommands.gitGetRevisionDiffs.mockResolvedValue({
      status: "ok",
      data: [
        {
          file_path: "library/story/translations/en/manuscript.md",
          display_name: "English",
          comparison: mockComparison(),
        },
      ],
    });

    render(
      <AppProvider>
        <GitHistoryPanelHarness />
      </AppProvider>
    );

    const item = await screen.findByTestId("revision-item");
    fireEvent.mouseEnter(item);
    fireEvent.click(screen.getByText("git.history.showChanges"));
    await waitFor(() => {
      expect(screen.getByTestId("open-tabs")).toHaveTextContent("English");
    });
    expect(mockedCommands.gitGetRevisionDiffs).toHaveBeenCalledWith(
      "/tmp/book-repo",
      "abc1234"
    );
  });

  it("surfaces an error when revision changes cannot be loaded", async () => {
    mockedCommands.gitGetLog.mockResolvedValue({ status: "ok", data: [commit] });
    mockedCommands.gitGetRevisionDiffs.mockResolvedValue({
      status: "error",
      error: "snapshot missing",
    });

    render(
      <AppProvider>
        <GitHistoryPanelHarness />
      </AppProvider>
    );

    const item = await screen.findByTestId("revision-item");
    fireEvent.mouseEnter(item);
    fireEvent.click(screen.getByText("git.history.showChanges"));
    await waitFor(() => {
      expect(screen.getByRole("alert")).toHaveTextContent("git.history.diffFailed");
    });
    expect(screen.getByTestId("open-tabs")).toHaveTextContent("");
  });

  it("reports an empty change set instead of logging only", async () => {
    mockedCommands.gitGetLog.mockResolvedValue({ status: "ok", data: [commit] });
    mockedCommands.gitGetRevisionDiffs.mockResolvedValue({ status: "ok", data: [] });

    render(
      <AppProvider>
        <GitHistoryPanelHarness />
      </AppProvider>
    );

    const item = await screen.findByTestId("revision-item");
    fireEvent.mouseEnter(item);
    fireEvent.click(screen.getByText("git.history.showChanges"));
    await waitFor(() => {
      expect(screen.getByRole("status")).toHaveTextContent("git.history.noChanges");
    });
  });
});
