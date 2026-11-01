import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorLibrarySwitchResult } from "../bindings";
import { sourceWorkspace } from "../test/editorialSourceFixtures";
import { useEditorialWorkspace } from "./useEditorialWorkspace";
import { switchEditorialLibrary } from "../editorialGitTransport";

function ack(text: string, failure = false): EditorLibrarySwitchResult {
  const workspace = sourceWorkspace(); workspace.revision = "switch-ack";
  workspace.chapters[0].text = text;
  return { books: [], error: failure ? "Library was not switched" : null,
    settlements: [{ edition_id: workspace.edition_id, error: null,
      settlement: { workspace, operation_error: failure ? "Competing wording" : null } }] };
}

describe("settled library-switch widget transport and explicit reconnection", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: sourceWorkspace() } });
  });

  it("sends exact input once and delivers advanced acknowledgments even when switching fails", async () => {
    vi.mocked(commands.editorialSwitchLibrary).mockResolvedValue({ status: "ok", data: ack("Durable pending", true) });
    const { result } = renderHook(() => useEditorialWorkspace("/one/book.md", true, "/one", true));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Durable pending"));
    await act(async () => { await expect(switchEditorialLibrary("/one", "/two")).rejects.toThrow("Library was not switched"); });
    expect(commands.editorialSwitchLibrary).toHaveBeenCalledWith({ workspace_path: "/one", destination: "/two",
      editors: [{ edition_id: "edition", expected_revision: "reviewed", edit: { id: "old-one", text: "Durable pending" } }] });
    expect(result.current.view?.revision).toBe("switch-ack");
    expect(result.current.error).toContain("Competing wording");
    expect(commands.editorialSettle).not.toHaveBeenCalled();
  });

  it("retains newer typing while detached and reconnects explicitly without reopening documents", async () => {
    let finish!: (value: Awaited<ReturnType<typeof commands.editorialSwitchLibrary>>) => void;
    vi.mocked(commands.editorialSwitchLibrary).mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    const { result, rerender } = renderHook(({ attached }) => useEditorialWorkspace("/one/book.md", attached, "/one", attached), { initialProps: { attached: true } });
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Captured"));
    let switching!: ReturnType<typeof switchEditorialLibrary>;
    act(() => { switching = switchEditorialLibrary("/one", "/two"); });
    await waitFor(() => expect(commands.editorialSwitchLibrary).toHaveBeenCalledTimes(1));
    act(() => result.current.change("old-one", "Captured plus newer"));
    await act(async () => { finish({ status: "ok", data: ack("Captured") }); await switching; });
    rerender({ attached: false });
    vi.useFakeTimers();
    try {
      await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
      expect(commands.editorialSettle).not.toHaveBeenCalled();
      rerender({ attached: true });
      expect(result.current.needsReconnect).toBe(true);
      expect(result.current.input?.text).toBe("Captured plus newer");
      await act(async () => { await result.current.write({ type: "save" }); });
      expect(commands.editorialSettle).not.toHaveBeenCalled();
      expect(commands.editorialInspectOpen).toHaveBeenCalledTimes(1);
      vi.mocked(commands.editorialReconnect).mockResolvedValue({ status: "ok", data: ack("Captured").settlements[0].settlement!.workspace });
      await act(async () => { await result.current.reconnect(); });
      expect(commands.editorialReconnect).toHaveBeenCalledWith("/one", { edition_id: "edition", expected_revision: "switch-ack" });
      expect(result.current.needsReconnect).toBe(false);
      expect(result.current.input?.text).toBe("Captured plus newer");
      expect(result.current.loadedDocuments).toEqual({});
      expect(commands.editorialSettle).not.toHaveBeenCalled();
      vi.mocked(commands.editorialSettle).mockResolvedValue({ status: "ok", data: { workspace: ack("Captured plus newer").settlements[0].settlement!.workspace, operation_error: null } });
      await act(async () => { await result.current.write({ type: "save" }); });
      expect(commands.editorialSettle).toHaveBeenCalledWith(expect.objectContaining({ expected_revision: "switch-ack",
        edit: { id: "old-one", text: "Captured plus newer" } }), "/one");
    } finally { vi.useRealTimers(); }
  });

  it("failed reconnect preserves input and remains blocked without branch replay or retries", async () => {
    const { result, rerender } = renderHook(({ attached }) => useEditorialWorkspace("/one/book.md", attached, "/one", attached), { initialProps: { attached: true } });
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Keep this"));
    rerender({ attached: false }); rerender({ attached: true });
    vi.mocked(commands.editorialReconnect).mockResolvedValue({ status: "error", error: "Owner revision changed" });
    await act(async () => { await result.current.reconnect(); });
    expect(result.current.needsReconnect).toBe(true);
    expect(result.current.input?.text).toBe("Keep this");
    expect(result.current.error).toContain("Owner revision changed");
    expect(commands.editorialResume).not.toHaveBeenCalled();
    expect(commands.editorialSettle).not.toHaveBeenCalled();
  });

  it("honors server reconnect-required state when a retained widget is remounted", async () => {
    const workspace = sourceWorkspace(); workspace.requires_reconnect = true;
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace } });
    const { result } = renderHook(() => useEditorialWorkspace("/one/book.md", true, "/one", true));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    expect(result.current.needsReconnect).toBe(true);
    await act(async () => { await result.current.write({ type: "save" }); });
    expect(commands.editorialSettle).not.toHaveBeenCalled();
    expect(commands.editorialResume).not.toHaveBeenCalled();
  });
});
