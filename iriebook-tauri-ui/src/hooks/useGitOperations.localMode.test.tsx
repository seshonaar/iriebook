import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { useAppContext, type AppState } from "../contexts/AppContext";
import { useGitOperations } from "./useGitOperations";

vi.mock("../contexts/AppContext", () => ({ useAppContext: vi.fn() }));

describe("useGitOperations workspace mode", () => {
  const dispatch = vi.fn();
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(useAppContext).mockReturnValue({
      state: { selectedFolder: "/library", gitAuthStatus: { status: "NotAuthenticated" } } as AppState,
      dispatch,
    });
  });

  it("reflects the core-owned remote sync mode", async () => {
    vi.mocked(commands.gitGetWorkspaceMode).mockResolvedValue({ status: "ok", data: "RemoteSync" });
    const { result } = renderHook(() => useGitOperations());

    await waitFor(() => {
      expect(result.current.isLocalRevision).toBe(false);
    });
    expect(commands.gitGetWorkspaceMode).toHaveBeenCalledWith("/library");
  });

  it("defaults to local revision behavior when mode loading fails", async () => {
    vi.mocked(commands.gitGetWorkspaceMode).mockResolvedValue({ status: "error", error: "unavailable" });
    const { result } = renderHook(() => useGitOperations());

    await act(async () => {
      await Promise.resolve();
    });
    expect(result.current.isLocalRevision).toBe(true);
  });
});
