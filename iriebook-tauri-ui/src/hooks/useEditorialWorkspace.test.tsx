import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorWorkspace, type EditorWriteResult } from "../bindings";
import { useEditorialWorkspace } from "./useEditorialWorkspace";

export function workspace(text = "", revision = "r1"): EditorWorkspace {
  return { requires_reconnect: false, edition_id: "edition", checkpoint_id: "checkpoint", revision, saved_revision: revision,
    dirty: false, source_matches_at_last_refresh: null, review: null,
    chapters: [{ id: "chapter", kind: "chapter", heading: "One", source: "Source 🦇\r\n", text, saved_text: text,
      saved: true, accepted: false, edited_since_acceptance: false, retained: false, retired: false, observed_source_differs: false, acceptances: [] }] };
}

describe("editor-local debounce and response ownership", () => {
  beforeEach(() => { vi.clearAllMocks(); vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: workspace() } }); });
  afterEach(() => vi.useRealTimers());

  it("does not open inactive editions and coalesces input into one Rust settlement", async () => {
    const { result, rerender } = renderHook(({ active }) => useEditorialWorkspace("/edition/manuscript.md", active), { initialProps: { active: false } });
    expect(commands.editorialInspectOpen).not.toHaveBeenCalled();
    rerender({ active: true });
    await waitFor(() => expect(result.current.view).not.toBeNull());
    vi.useFakeTimers();
    vi.mocked(commands.editorialSettle).mockResolvedValue({ status: "ok", data: { workspace: workspace("Latest", "r2"), operation_error: null } });
    act(() => result.current.change("chapter", "First"));
    await act(async () => { await vi.advanceTimersByTimeAsync(400); });
    act(() => result.current.change("chapter", "Latest"));
    expect(result.current.pending).toBe(true);
    await act(async () => { await vi.advanceTimersByTimeAsync(499); });
    expect(commands.editorialSettle).not.toHaveBeenCalled();
    await act(async () => { await vi.advanceTimersByTimeAsync(1); });
    expect(commands.editorialSettle).toHaveBeenCalledTimes(1);
    expect(commands.editorialSettle).toHaveBeenCalledWith({ edition_id: "edition", expected_revision: "r1", edit: { id: "chapter", text: "Latest" }, intent: { type: "save" } }, null);
    expect(result.current.pending).toBe(false);
  });

  it("gives newer typing a full debounce even when an older autosave is queued", async () => {
    let finish!: (value: { status: "ok"; data: EditorWriteResult }) => void;
    vi.mocked(commands.editorialSettle)
      .mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }))
      .mockResolvedValue({ status: "ok", data: { workspace: workspace("Latest", "r3"), operation_error: null } });
    const { result } = renderHook(() => useEditorialWorkspace("/edition/manuscript.md", true));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    vi.useFakeTimers();

    act(() => result.current.change("chapter", "First"));
    await act(async () => { await vi.advanceTimersByTimeAsync(500); });
    act(() => result.current.change("chapter", "Queued"));
    await act(async () => { await vi.advanceTimersByTimeAsync(500); });
    act(() => result.current.change("chapter", "Latest"));
    await act(async () => { finish({ status: "ok", data: { workspace: workspace("First", "r2"), operation_error: null } }); });

    await act(async () => { await vi.advanceTimersByTimeAsync(499); });
    expect(commands.editorialSettle).toHaveBeenCalledTimes(1);
    expect(result.current.input?.text).toBe("Latest");
    await act(async () => { await vi.advanceTimersByTimeAsync(1); });
    expect(commands.editorialSettle).toHaveBeenCalledTimes(2);
    expect(commands.editorialSettle).toHaveBeenLastCalledWith({
      edition_id: "edition", expected_revision: "r2", edit: { id: "chapter", text: "Latest" }, intent: { type: "save" },
    }, null);
  });

  it("applies an unchanged acknowledgment without resetting the revision or input", async () => {
    vi.mocked(commands.editorialSettle).mockResolvedValue({ status: "ok", data: { workspace: workspace("Idle", "r1"), operation_error: null } });
    const { result } = renderHook(() => useEditorialWorkspace("/edition/manuscript.md", true));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("chapter", "Idle"));
    await act(async () => { await result.current.write({ type: "save" }); });
    expect(result.current.view?.revision).toBe("r1");
    expect(result.current.view?.chapters[0].text).toBe("Idle");
    expect(result.current.pending).toBe(false);
    expect(result.current.error).toBeNull();
  });

  it("never erases newer typing when an older write acknowledges, and serializes revisions", async () => {
    let finish!: (value: { status: "ok"; data: EditorWriteResult }) => void;
    vi.mocked(commands.editorialSettle).mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
    const { result } = renderHook(() => useEditorialWorkspace("/edition/manuscript.md", true));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("chapter", "First"));
    act(() => { void result.current.write({ type: "save" }); });
    await waitFor(() => expect(commands.editorialSettle).toHaveBeenCalledTimes(1));
    act(() => result.current.change("chapter", "Newer"));
    await act(async () => { finish({ status: "ok", data: { workspace: workspace("First", "r2"), operation_error: null } }); });
    expect(result.current.input?.text).toBe("Newer");
    expect(result.current.pending).toBe(true);
    vi.mocked(commands.editorialSettle).mockResolvedValue({ status: "ok", data: { workspace: workspace("Newer", "r3"), operation_error: null } });
    await act(async () => { await result.current.write({ type: "accept", chapter_id: "chapter" }); });
    expect(commands.editorialSettle).toHaveBeenLastCalledWith({ edition_id: "edition", expected_revision: "r2", edit: { id: "chapter", text: "Newer" }, intent: { type: "accept", chapter_id: "chapter" } }, null);
    expect(result.current.pending).toBe(false);
  });

  it("adopts a failed publication's checkpoint revision, retains input, and never retries silently", async () => {
    const failed = workspace("Durable pending", "r2"); failed.dirty = true; failed.chapters[0].saved = false;
    vi.mocked(commands.editorialSettle).mockResolvedValue({ status: "ok", data: { workspace: failed, operation_error: "External revision; Refresh required" } });
    const { result } = renderHook(() => useEditorialWorkspace("/edition/manuscript.md", true));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("chapter", "Durable pending"));
    await act(async () => { await result.current.write({ type: "save" }); });
    expect(result.current.view?.revision).toBe("r2");
    expect(result.current.error).toContain("External revision");
    vi.useFakeTimers();
    act(() => result.current.change("chapter", "Still editable"));
    await act(async () => { await vi.advanceTimersByTimeAsync(2000); });
    expect(commands.editorialSettle).toHaveBeenCalledTimes(1);
    expect(result.current.input?.text).toBe("Still editable");
    vi.mocked(commands.editorialSettle).mockResolvedValue({ status: "ok", data: { workspace: workspace("Still editable", "r3"), operation_error: null } });
    await act(async () => { await result.current.write({ type: "refresh" }); });
    expect(commands.editorialSettle).toHaveBeenLastCalledWith(expect.objectContaining({ expected_revision: "r2", intent: { type: "refresh" } }), null);
  });

  it("retains transient input and the pending flag after transport failure", async () => {
    vi.mocked(commands.editorialSettle).mockResolvedValue({ status: "error", error: "Disk unavailable" });
    const { result } = renderHook(() => useEditorialWorkspace("/edition/manuscript.md", true));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("chapter", "Do not lose 🦇\r\n"));
    await act(async () => { await result.current.write({ type: "save" }); });
    expect(result.current.input?.text).toBe("Do not lose 🦇\r\n");
    expect(result.current.pending).toBe(true);
    expect(result.current.view?.revision).toBe("r1");
  });
});
