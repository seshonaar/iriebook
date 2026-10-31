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
    vi.mocked(commands.editorialGitSave).mockResolvedValue({ status: "ok", data: { settlements: [], message: "Published", error: null } });
    const { result } = renderHook(() => useGitOperations());
    act(() => { result.current.setCommitMessage("Exact input"); result.current.openCommitDialog(); });
    await act(async () => { await result.current.handleSave(); });
    expect(commands.editorialGitSave).toHaveBeenCalledWith({ workspace_path: "/library", message: "Exact input", editors: [] });
    expect(commands.gitSave).not.toHaveBeenCalled();
    expect(result.current.showCommitDialog).toBe(false);
    expect(result.current.commitMessage).toBe("");
  });

  it("retains the message/dialog and displays settlement failure without a legacy Git fallback", async () => {
    vi.mocked(commands.editorialGitSave).mockResolvedValue({ status: "ok", data: { settlements: [], message: null, error: "Settlement failed; Git was not started" } });
    const { result } = renderHook(() => useGitOperations());
    act(() => { result.current.setCommitMessage("Keep message"); result.current.openCommitDialog(); });
    await act(async () => { await result.current.handleSave(); });
    expect(result.current.syncStatusMessage).toContain("Git was not started");
    expect(result.current.showCommitDialog).toBe(true);
    expect(result.current.commitMessage).toBe("Keep message");
    expect(commands.gitSave).not.toHaveBeenCalled();
    expect(commands.gitSync).not.toHaveBeenCalled();
  });
});
