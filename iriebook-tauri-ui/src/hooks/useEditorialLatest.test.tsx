import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorGitResult } from "../bindings";
import { getLatestEditorial, switchEditorialLibrary } from "../editorialGitTransport";
import { sourceWorkspace } from "../test/editorialSourceFixtures";
import { useEditorialWorkspace } from "./useEditorialWorkspace";

function acknowledged(text: string): EditorGitResult {
  const workspace = sourceWorkspace(); workspace.revision = "pull-acknowledged"; workspace.review = null;
  workspace.chapters[0].text = text; workspace.chapters[0].saved_text = text;
  return { settlements: [{ edition_id: "edition", settlement: { workspace, operation_error: null }, error: null }], message: "Pulled", error: null, conflict: null };
}

describe("settlement-gated Get Latest transport", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: sourceWorkspace() } });
  });

  it("submits the exact editor buffer in one batch before pulling", async () => {
    vi.mocked(commands.editorialGetLatest).mockResolvedValue({ status: "ok", data: acknowledged("Pending before pull") });
    const { result } = renderHook(() => useEditorialWorkspace("/library/book.md", true, "/library"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Pending before pull"));
    await act(async () => { expect(await getLatestEditorial("/library")).toEqual({ message: "Pulled", conflict: null }); });
    expect(commands.editorialGetLatest).toHaveBeenCalledWith({ workspace_path: "/library",
      editors: [{ edition_id: "edition", expected_revision: "reviewed", edit: { id: "old-one", text: "Pending before pull" } }] });
    expect(commands.gitSync).not.toHaveBeenCalled();
    expect(commands.editorialSettle).not.toHaveBeenCalled();
    expect(result.current.pending).toBe(false);
  });

  it("refuses to pull when the shared settlement fails and keeps the durable acknowledgment", async () => {
    const failure = acknowledged("Durable pending");
    vi.mocked(commands.editorialGetLatest).mockResolvedValue({ status: "ok", data: { ...failure,
      message: null, error: "Editor settlement failed; Get Latest was not started.",
      settlements: [{ ...failure.settlements[0], settlement: { ...failure.settlements[0].settlement!, operation_error: "External wording changed" } }] } });
    const { result } = renderHook(() => useEditorialWorkspace("/library/book.md", true, "/library"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Durable pending"));
    await act(async () => { await expect(getLatestEditorial("/library")).rejects.toThrow("Get Latest was not started"); });
    expect(result.current.view?.revision).toBe("pull-acknowledged");
    expect(result.current.error).toContain("External wording changed");
    expect(commands.editorialGetLatest).toHaveBeenCalledTimes(1);
  });

  it("reports the commit-first contract when settlement leaves the tree unpullable", async () => {
    const ack = acknowledged("Settled but uncommitted");
    vi.mocked(commands.editorialGetLatest).mockResolvedValue({ status: "ok", data: { ...ack, message: null,
      error: "Editorial work is now saved in this library but is not committed. Use Save to GitHub first, then Get Latest; the repository refuses to pull over uncommitted work." } });
    const { result } = renderHook(() => useEditorialWorkspace("/library/book.md", true, "/library"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Settled but uncommitted"));
    await act(async () => { await expect(getLatestEditorial("/library")).rejects.toThrow(/Use Save to GitHub first/); });
    // The settlement is still acknowledged durably; only the pull is deferred.
    expect(result.current.view?.revision).toBe("pull-acknowledged");
    expect(result.current.pending).toBe(false);
    expect(commands.editorialGetLatest).toHaveBeenCalledTimes(1);
    expect(commands.gitSync).not.toHaveBeenCalled();
  });

  it("preserves newer typing and suppresses automatic retry after the pull acknowledgment", async () => {
    let finish!: (value: Awaited<ReturnType<typeof commands.editorialGetLatest>>) => void;
    vi.mocked(commands.editorialGetLatest).mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    const { result } = renderHook(() => useEditorialWorkspace("/library/book.md", true, "/library"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Captured"));
    let pulling!: ReturnType<typeof getLatestEditorial>;
    act(() => { pulling = getLatestEditorial("/library"); });
    await waitFor(() => expect(commands.editorialGetLatest).toHaveBeenCalledTimes(1));
    act(() => result.current.change("old-one", "Captured plus newer"));
    await act(async () => { finish({ status: "ok", data: acknowledged("Captured") }); await pulling; });
    expect(result.current.input?.text).toBe("Captured plus newer");
    expect(result.current.view?.revision).toBe("pull-acknowledged");
    vi.useFakeTimers();
    try {
      await act(async () => { await vi.advanceTimersByTimeAsync(1200); });
      expect(commands.editorialSettle).not.toHaveBeenCalled();
    } finally { vi.useRealTimers(); }
  });

  it("shares the per-library exclusion with an in-flight switch", async () => {
    let finish!: (value: Awaited<ReturnType<typeof commands.editorialSwitchLibrary>>) => void;
    vi.mocked(commands.editorialSwitchLibrary).mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    const workspace = sourceWorkspace();
    const switching = switchEditorialLibrary("/library", "/other");
    await act(async () => { await expect(getLatestEditorial("/library")).rejects.toThrow(/already in progress/); });
    expect(commands.editorialGetLatest).not.toHaveBeenCalled();
    await act(async () => {
      finish({ status: "ok", data: { settlements: [], books: [], error: null } });
      await switching;
    });
    expect(workspace.revision).toBe("reviewed");
  });
});
