import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorWorkspace } from "../bindings";
import { useEditorialWorkspace } from "./useEditorialWorkspace";

const workspace: EditorWorkspace = { requires_reconnect: false, edition_id: "edition", checkpoint_id: "branch", revision: "r1", saved_revision: "s1",
  dirty: true, source_matches_at_last_refresh: null, chapters: [], review: null };
const checkpoint = { id: "branch", revision: "r1", edition_id: "edition", dirty: true };

describe("explicit editorial opening prompts", () => {
  beforeEach(() => vi.clearAllMocks());

  it("clean opens have no prompt, while dirty branches are never auto-resumed", async () => {
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "resume_required", checkpoints: [checkpoint], after_recovery: false } });
    vi.mocked(commands.editorialResume).mockResolvedValue({ status: "ok", data: workspace });
    const { result } = renderHook(() => useEditorialWorkspace("/edition/manuscript.md", true));
    await waitFor(() => expect(result.current.opening?.type).toBe("resume_required"));
    expect(result.current.view).toBeNull();
    expect(commands.editorialResume).not.toHaveBeenCalled();
    expect(commands.editorialSettle).not.toHaveBeenCalled();
    await act(async () => { await result.current.resume("branch"); });
    expect(commands.editorialResume).toHaveBeenCalledWith("/edition/manuscript.md", "branch");
    expect(result.current.view?.checkpoint_id).toBe("branch");
    expect(result.current.opening).toBeNull();
    expect(commands.editorialSettle).not.toHaveBeenCalled();
  });

  it("recovery is a separate request and returns choices without calling resume or Refresh", async () => {
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "recovery_required" } });
    vi.mocked(commands.editorialRecoverOpen).mockResolvedValue({ status: "ok", data: { type: "resume_required", checkpoints: [checkpoint], after_recovery: true } });
    const { result } = renderHook(() => useEditorialWorkspace("/edition/manuscript.md", true));
    await waitFor(() => expect(result.current.opening?.type).toBe("recovery_required"));
    expect(commands.editorialRecoverOpen).not.toHaveBeenCalled();
    await act(async () => { await result.current.recover(); });
    expect(result.current.opening).toEqual({ type: "resume_required", checkpoints: [checkpoint], after_recovery: true });
    expect(commands.editorialResume).not.toHaveBeenCalled();
    expect(commands.editorialSettle).not.toHaveBeenCalled();
  });

  it("failed recovery keeps its prompt and never guesses a branch", async () => {
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "recovery_required" } });
    vi.mocked(commands.editorialRecoverOpen).mockResolvedValue({ status: "error", error: "External manuscript changed; preserve evidence" });
    const { result } = renderHook(() => useEditorialWorkspace("/edition/manuscript.md", true));
    await waitFor(() => expect(result.current.opening?.type).toBe("recovery_required"));
    await act(async () => { await result.current.recover(); });
    expect(result.current.opening?.type).toBe("recovery_required");
    expect(result.current.error).toContain("preserve evidence");
    expect(commands.editorialResume).not.toHaveBeenCalled();
  });

  it("transport errors are errors, not parsed into a guessed recovery state", async () => {
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "error", error: "recovery resume dirty corrupt" });
    const { result } = renderHook(() => useEditorialWorkspace("/edition/manuscript.md", true));
    await waitFor(() => expect(result.current.error).toBe("recovery resume dirty corrupt"));
    expect(result.current.opening).toBeNull();
    expect(commands.editorialRecoverOpen).not.toHaveBeenCalled();
    expect(commands.editorialResume).not.toHaveBeenCalled();
  });
});
