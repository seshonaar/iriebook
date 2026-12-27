import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useEffect } from "react";
import { GitHistoryPanel } from "./GitHistoryPanel";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { setFolder, setGitSyncStatus } from "../contexts/actions";
import { commands, type DiffComparison } from "../bindings";

function mockComparison(): DiffComparison {
  return {
    left_display_name: "Previous (abc1234)",
    right_display_name: "Current (abc1234)",
    diff: {
      segments: [{ segment_type: "added", text: "Changed", context_header: null }],
      stats: { added: 1, removed: 0, unchanged: 0 },
    },
  };
}

const commit = {
  hash: "abc1234",
  message: "Revise book and editions",
  author: "Writer",
  timestamp: "1700000000",
};

const mockedCommands = vi.mocked(commands);

function Harness() {
  const { state, dispatch } = useAppContext();
  useEffect(() => {
    dispatch(setFolder("/tmp/library-repo"));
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

async function openRevisionChanges() {
  const item = await screen.findByTestId("revision-item");
  fireEvent.mouseEnter(item);
  fireEvent.click(screen.getByText("git.history.showChanges"));
}

describe("GitHistoryPanel virtual-book acceptance", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mockedCommands.gitGetLog.mockResolvedValue({ status: "ok", data: [commit] });
  });

  afterEach(cleanup);

  it("opens one tab per virtual book, naming editions by display name and originals by manuscript file", async () => {
    mockedCommands.gitGetRevisionDiffs.mockResolvedValue({
      status: "ok",
      data: [
        {
          file_path: "library/story/translations/english/manuscript.md",
          display_name: "English",
          comparison: mockComparison(),
        },
        {
          file_path: "library/story/story.md",
          display_name: null,
          comparison: mockComparison(),
        },
      ],
    });

    render(
      <AppProvider>
        <Harness />
      </AppProvider>,
    );

    await openRevisionChanges();

    await waitFor(() => {
      expect(screen.getByTestId("open-tabs")).toHaveTextContent("English|story.md");
    });
    expect(mockedCommands.gitGetRevisionDiffs).toHaveBeenCalledTimes(1);
    expect(mockedCommands.gitGetRevisionDiffs).toHaveBeenCalledWith(
      "/tmp/library-repo",
      "abc1234",
    );
    expect(screen.getByTestId("open-tabs")).not.toHaveTextContent(".iriebook");
  });

  it("renders inline error feedback and opens no tabs when revision changes fail", async () => {
    mockedCommands.gitGetRevisionDiffs.mockResolvedValue({
      status: "error",
      error: "Invalid edition manifest library/story/translations/english/.iriebook/translation/edition.json",
    });

    render(
      <AppProvider>
        <Harness />
      </AppProvider>,
    );

    await openRevisionChanges();

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("git.history.diffFailed");
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    expect(screen.getByTestId("open-tabs")).toHaveTextContent("");
  });

  it("renders inline empty feedback and opens no tabs when a revision has no displayed changes", async () => {
    mockedCommands.gitGetRevisionDiffs.mockResolvedValue({ status: "ok", data: [] });

    render(
      <AppProvider>
        <Harness />
      </AppProvider>,
    );

    await openRevisionChanges();

    const status = await screen.findByRole("status");
    expect(status).toHaveTextContent("git.history.noChanges");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByTestId("open-tabs")).toHaveTextContent("");
  });
});
