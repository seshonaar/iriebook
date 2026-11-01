import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { sourceWorkspace } from "../test/editorialSourceFixtures";
import { useEditorialWorkspace } from "./useEditorialWorkspace";
import { switchEditorialLibrary } from "../editorialGitTransport";

describe("live recovery transport ownership", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: sourceWorkspace() } });
  });

  it("preserves transient input during a slow recovery and never saves it implicitly", async () => {
    const workspace = sourceWorkspace();
    const checkpoint = { id: workspace.checkpoint_id, edition_id: workspace.edition_id, revision: workspace.revision, dirty: false };
    let finish!: (value: Awaited<ReturnType<typeof commands.editorialLiveRecovery>>) => void;
    vi.mocked(commands.editorialLiveRecovery)
      .mockResolvedValueOnce({ status: "ok", data: { type: "recovery_required" } })
      .mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }))
      .mockResolvedValueOnce({ status: "ok", data: { type: "opened", workspace } });
    const { result } = renderHook(() => useEditorialWorkspace("/library/book.md", true, "/library"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    vi.useFakeTimers();
    try {
      act(() => result.current.change("old-one", "Before inspect"));
      await act(async () => { await result.current.inspectLive(); });
      expect(result.current.recoveryPaused).toBe(true);
      let recovering!: Promise<void>;
      act(() => { recovering = result.current.recoverLive(); });
      await act(async () => { await Promise.resolve(); });
      act(() => result.current.change("old-one", "Newer during recovery 🦇\r\n"));
      await act(async () => { await vi.advanceTimersByTimeAsync(1500); });
      expect(commands.editorialSettle).not.toHaveBeenCalled();
      await act(async () => {
        finish({ status: "ok", data: { type: "resume_required", checkpoints: [checkpoint], after_recovery: true } });
        await recovering;
      });
      await act(async () => { await expect(switchEditorialLibrary("/library", "/other")).rejects.toThrow("editor.live.paused"); });
      expect(commands.editorialSwitchLibrary).not.toHaveBeenCalled();
      await act(async () => { await result.current.resumeLive(checkpoint.id); });
      expect(result.current.input?.text).toBe("Newer during recovery 🦇\r\n");
      expect(result.current.loadedDocuments).toEqual({});
      expect(result.current.recoveryPaused).toBe(false);
      await act(async () => { await vi.advanceTimersByTimeAsync(1500); });
      expect(commands.editorialSettle).not.toHaveBeenCalled();
      vi.mocked(commands.editorialSettle).mockResolvedValue({ status: "ok", data: { workspace, operation_error: null } });
      await act(async () => { await result.current.write({ type: "refresh" }); });
      expect(commands.editorialSettle).toHaveBeenCalledWith({ edition_id: workspace.edition_id, expected_revision: workspace.revision,
        edit: { id: "old-one", text: "Newer during recovery 🦇\r\n" }, intent: { type: "refresh" } }, "/library");
    } finally { vi.useRealTimers(); }
  });

  it("does not guess recovery from errors; stale status refusal leaves pending input fenced", async () => {
    vi.mocked(commands.editorialLiveRecovery).mockResolvedValue({ status: "error", error: "Editor action is stale" });
    const { result } = renderHook(() => useEditorialWorkspace("/library/book.md", true, "/library"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Do not replace"));
    await act(async () => { await result.current.inspectLive(); });
    expect(result.current.input?.text).toBe("Do not replace");
    expect(result.current.recoveryPaused).toBe(true);
    expect(result.current.opening).toBeNull();
    expect(result.current.error).toContain("stale");
    await act(async () => { await result.current.write({ type: "save" }); });
    expect(commands.editorialSettle).not.toHaveBeenCalled();
    expect(commands.editorialResume).not.toHaveBeenCalled();
  });
});
