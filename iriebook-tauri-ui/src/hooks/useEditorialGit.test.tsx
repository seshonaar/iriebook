import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorGitResult } from "../bindings";
import { useEditorialWorkspace } from "./useEditorialWorkspace";
import { saveEditorialGit } from "../editorialGitTransport";
import { sourceWorkspace } from "../test/editorialSourceFixtures";

function acknowledged(text: string, error: string | null = null): EditorGitResult {
  const workspace = sourceWorkspace(); workspace.revision = "acknowledged"; workspace.review = null;
  workspace.chapters[0].text = text; workspace.chapters[0].saved_text = error ? "Old saved" : text;
  return { settlements: [{ edition_id: "edition", settlement: { workspace, operation_error: error }, error: null }],
    message: error ? null : "Published", error: error ? "Editor settlement failed; Git was not started" : null, conflict: null };
}

describe("workspace-wide input capture and Git acknowledgments", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: sourceWorkspace() } });
  });

  it("captures hidden editor input in one Git request instead of separately calling Save", async () => {
    vi.mocked(commands.editorialGitSave).mockResolvedValue({ status: "ok", data: acknowledged("Exact 🦇\r\n") });
    const { result } = renderHook(() => useEditorialWorkspace("/library/book.md", true, "/library"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Exact 🦇\r\n"));
    await act(async () => { await saveEditorialGit("/library", "Publish"); });
    expect(commands.editorialGitSave).toHaveBeenCalledWith({ workspace_path: "/library", message: "Publish", editors: [{ edition_id: "edition",
      expected_revision: "reviewed", edit: { id: "old-one", text: "Exact 🦇\r\n" } }] });
    expect(commands.editorialSettle).not.toHaveBeenCalled();
    expect(result.current.pending).toBe(false);
    expect(result.current.view?.revision).toBe("acknowledged");
  });

  it("drains in-flight editor IPC before capturing the Git request revision", async () => {
    let finish!: (value: Awaited<ReturnType<typeof commands.editorialSettle>>) => void;
    vi.mocked(commands.editorialSettle).mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    vi.mocked(commands.editorialGitSave).mockResolvedValue({ status: "ok", data: acknowledged("After IPC") });
    const { result } = renderHook(() => useEditorialWorkspace("/library/book.md", true, "/library"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => { void result.current.write({ type: "save" }); });
    await waitFor(() => expect(commands.editorialSettle).toHaveBeenCalledTimes(1));
    let saving!: ReturnType<typeof saveEditorialGit>;
    act(() => { saving = saveEditorialGit("/library", "Publish"); });
    expect(commands.editorialGitSave).not.toHaveBeenCalled();
    const workspace = sourceWorkspace(); workspace.revision = "after-ipc";
    await act(async () => { finish({ status: "ok", data: { workspace, operation_error: null } }); await saving; });
    expect(commands.editorialGitSave).toHaveBeenCalledWith(expect.objectContaining({ editors: [expect.objectContaining({ expected_revision: "after-ipc" })] }));
  });

  it("preserves newer typing through a Git acknowledgment", async () => {
    let finish!: (value: Awaited<ReturnType<typeof commands.editorialGitSave>>) => void;
    vi.mocked(commands.editorialGitSave).mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    const { result } = renderHook(() => useEditorialWorkspace("/library/book.md", true, "/library"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Captured"));
    let saving!: ReturnType<typeof saveEditorialGit>;
    act(() => { saving = saveEditorialGit("/library", "Publish"); });
    await waitFor(() => expect(commands.editorialGitSave).toHaveBeenCalledTimes(1));
    act(() => result.current.change("old-one", "Captured plus newer"));
    await act(async () => { finish({ status: "ok", data: acknowledged("Captured") }); await saving; });
    expect(result.current.input?.text).toBe("Captured plus newer");
    expect(result.current.view?.revision).toBe("acknowledged");
    expect(result.current.busy).toBe(false);
  });

  it("acknowledges checkpoint success even when canonical publication blocks Git", async () => {
    vi.mocked(commands.editorialGitSave).mockResolvedValue({ status: "ok", data: acknowledged("Durable pending", "External wording changed") });
    const { result } = renderHook(() => useEditorialWorkspace("/library/book.md", true, "/library"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Durable pending"));
    await act(async () => { await expect(saveEditorialGit("/library", "Publish")).rejects.toThrow("Git was not started"); });
    expect(result.current.view?.revision).toBe("acknowledged");
    expect(result.current.error).toContain("External wording changed");
    expect(result.current.busy).toBe(false);
  });

  it("never sends another library's mounted buffers", async () => {
    vi.mocked(commands.editorialGitSave).mockResolvedValue({ status: "ok", data: { settlements: [], message: "Published", error: null, conflict: null } });
    const { result } = renderHook(() => useEditorialWorkspace("/old/book.md", true, "/old"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Old library buffer"));
    await act(async () => { await saveEditorialGit("/new", "Publish"); });
    expect(commands.editorialGitSave).toHaveBeenCalledWith({ workspace_path: "/new", message: "Publish", editors: [] });
    expect(result.current.input?.text).toBe("Old library buffer");
  });

  it("keeps transient input and releases controls after a transport failure without automatic retry", async () => {
    vi.mocked(commands.editorialGitSave).mockRejectedValue(new Error("Disconnected"));
    const { result } = renderHook(() => useEditorialWorkspace("/library/book.md", true, "/library"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    vi.useFakeTimers();
    try {
      act(() => result.current.change("old-one", "Still here"));
      await act(async () => { await expect(saveEditorialGit("/library", "Publish")).rejects.toThrow("Disconnected"); });
      expect(result.current.input?.text).toBe("Still here");
      expect(result.current.busy).toBe(false);
      await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
      expect(commands.editorialSettle).not.toHaveBeenCalled();
      expect(commands.editorialGitSave).toHaveBeenCalledTimes(1);
    } finally { vi.useRealTimers(); }
  });

  it("delivers separate partial acknowledgments to multiple mounted editions", async () => {
    vi.mocked(commands.editorialInspectOpen).mockImplementation(async path => {
      const workspace = sourceWorkspace();
      if (path.endsWith("second.md")) workspace.edition_id = "second";
      return { status: "ok", data: { type: "opened", workspace } };
    });
    const success = acknowledged("First buffer");
    vi.mocked(commands.editorialGitSave).mockResolvedValue({ status: "ok", data: { ...success,
      error: "Editor settlement failed; Git was not started", settlements: [...success.settlements,
        { edition_id: "second", settlement: null, error: "Second revision is stale" }] } });
    const first = renderHook(() => useEditorialWorkspace("/library/first.md", true, "/library"));
    const second = renderHook(() => useEditorialWorkspace("/library/second.md", true, "/library"));
    await waitFor(() => expect(first.result.current.view && second.result.current.view).not.toBeNull());
    act(() => { first.result.current.change("old-one", "First buffer"); second.result.current.change("old-one", "Second buffer"); });
    await act(async () => { await expect(saveEditorialGit("/library", "Publish")).rejects.toThrow("Git was not started"); });
    expect(first.result.current.pending).toBe(false);
    expect(second.result.current.input?.text).toBe("Second buffer");
    expect(second.result.current.error).toContain("stale");
    expect(first.result.current.busy || second.result.current.busy).toBe(false);
    expect(commands.editorialGitSave).toHaveBeenCalledWith(expect.objectContaining({ editors: [expect.objectContaining({ edition_id: "edition" }), expect.objectContaining({ edition_id: "second" })] }));
  });
});
