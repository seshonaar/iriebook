import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { useAppContext, type AppState } from "../contexts/AppContext";
import { useGitOperations } from "./useGitOperations";

vi.mock("../contexts/AppContext", () => ({ useAppContext: vi.fn() }));

describe("existing Save to GitHub uses settlement-gated transport", () => {
  const dispatch = vi.fn();
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(useAppContext).mockReturnValue({ state: { selectedFolder: "/library" } as AppState, dispatch });
  });

  it("sends the existing commit dialog through one combined request", async () => {
    vi.mocked(commands.editorialGitSave).mockResolvedValue({ status: "ok", data: { settlements: [], message: "Published", error: null, conflict: null } });
    const { result } = renderHook(() => useGitOperations());
    act(() => { result.current.setCommitMessage("Exact input"); result.current.openCommitDialog(); });
    await act(async () => { await result.current.handleSave(); });
    expect(commands.editorialGitSave).toHaveBeenCalledWith({ workspace_path: "/library", message: "Exact input", editors: [] });
    expect(commands.gitSave).not.toHaveBeenCalled();
    expect(result.current.showCommitDialog).toBe(false);
    expect(result.current.commitMessage).toBe("");
  });

  it("retains the message/dialog and displays settlement failure without a legacy Git fallback", async () => {
    vi.mocked(commands.editorialGitSave).mockResolvedValue({ status: "ok", data: { settlements: [], message: null, error: "Settlement failed; Git was not started", conflict: null } });
    const { result } = renderHook(() => useGitOperations());
    act(() => { result.current.setCommitMessage("Keep message"); result.current.openCommitDialog(); });
    await act(async () => { await result.current.handleSave(); });
    expect(result.current.syncStatusMessage).toContain("Git was not started");
    expect(result.current.showCommitDialog).toBe(true);
    expect(result.current.commitMessage).toBe("Keep message");
    expect(commands.gitSave).not.toHaveBeenCalled();
    expect(commands.gitSync).not.toHaveBeenCalled();
  });

  it("Get Latest settles editor buffers through the shared batch instead of pulling directly", async () => {
    vi.mocked(commands.editorialGetLatest).mockResolvedValue({ status: "ok", data: { settlements: [], message: "Pulled", error: null, conflict: null } });
    const { result } = renderHook(() => useGitOperations());
    await act(async () => { await result.current.handleGetLatest(); });
    expect(commands.editorialGetLatest).toHaveBeenCalledWith({ workspace_path: "/library", editors: [] });
    expect(commands.gitSync).not.toHaveBeenCalled();
    expect(result.current.syncStatusMessage).toBe("Pulled");
  });

  it("a refused Get Latest settlement never pulls and reports the preserved input", async () => {
    vi.mocked(commands.editorialGetLatest).mockResolvedValue({ status: "ok", data: { settlements: [], message: null,
      error: "Editor settlement failed; Get Latest was not started.", conflict: null } });
    const { result } = renderHook(() => useGitOperations());
    await act(async () => { await result.current.handleGetLatest(); });
    expect(result.current.syncStatusMessage).toContain("Get Latest was not started");
    expect(commands.gitSync).not.toHaveBeenCalled();
  });

  it("initialized sync-or-clone also uses the settlement-gated pull", async () => {
    vi.mocked(commands.gitCheckInitialized).mockResolvedValue({ status: "ok", data: true });
    vi.mocked(commands.editorialGetLatest).mockResolvedValue({ status: "ok", data: { settlements: [], message: "Pulled", error: null, conflict: null } });
    const { result } = renderHook(() => useGitOperations());
    await act(async () => { await result.current.handleSyncOrClone(); });
    expect(commands.editorialGetLatest).toHaveBeenCalledTimes(1);
    expect(commands.gitSync).not.toHaveBeenCalled();
  });

  const conflict = {
    repository_path: "/library",
    branch: "master",
    remote_ref: "origin/master",
    files: ["manuscript.md"],
    instructions: "Resolve the conflict in /library",
  };

  it("opens conflict recovery after Save commits and the rebase is canceled", async () => {
    vi.mocked(commands.editorialGitSave).mockResolvedValue({
      status: "ok",
      data: { settlements: [], message: null, error: null, conflict },
    });
    const { result } = renderHook(() => useGitOperations());
    act(() => { result.current.setCommitMessage("Save local work"); result.current.openCommitDialog(); });
    await act(async () => { await result.current.handleSave(); });
    expect(result.current.conflict).toEqual(conflict);
    expect(result.current.showCommitDialog).toBe(false);
    expect(result.current.commitMessage).toBe("");
    expect(result.current.syncStatusMessage).toBeNull();
    act(() => { result.current.dismissConflict(); });
    expect(result.current.conflict).toBeNull();
  });

  it("shows conflict recovery from Get Latest and sync-or-clone", async () => {
    vi.mocked(commands.editorialGetLatest).mockResolvedValue({
      status: "ok",
      data: { settlements: [], message: null, error: null, conflict },
    });
    const { result } = renderHook(() => useGitOperations());
    await act(async () => { await result.current.handleGetLatest(); });
    expect(result.current.conflict).toEqual(conflict);
    act(() => { result.current.dismissConflict(); });
    vi.mocked(commands.gitCheckInitialized).mockResolvedValue({ status: "ok", data: true });
    await act(async () => { await result.current.handleSyncOrClone(); });
    expect(result.current.conflict).toEqual(conflict);
  });
});
