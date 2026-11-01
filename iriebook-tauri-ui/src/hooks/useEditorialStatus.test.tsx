import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { sourceWorkspace } from "../test/editorialSourceFixtures";
import { useEditorialWorkspace } from "./useEditorialWorkspace";

describe("explicit editor-status reconciliation", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: sourceWorkspace() } });
  });
  it("reviews a lost acknowledgment revision without adopting it until confirmation; preserves newer input", async () => {
    const observed = sourceWorkspace(); observed.revision = "lost-ack-revision";
    const status = { workspace: observed, requires_resume: false, recovery_required: false };
    vi.mocked(commands.editorialInspectStatus).mockResolvedValue({ status: "ok", data: status });
    vi.mocked(commands.editorialConfirmStatus).mockResolvedValue({ status: "ok", data: status });
    const { result } = renderHook(() => useEditorialWorkspace("/library/book.md", true, "/library"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Newer local wording"));
    await act(async () => { await result.current.inspectStatus(); });
    expect(result.current.view?.revision).toBe("reviewed");
    expect(result.current.observedStatus?.workspace.revision).toBe("lost-ack-revision");
    expect(result.current.statusPaused).toBe(true);
    act(() => result.current.change("old-one", "Even newer typing"));
    await act(async () => { await result.current.confirmStatus(); });
    expect(commands.editorialConfirmStatus).toHaveBeenCalledWith("/library", { edition_id: "edition", checkpoint_id: "checkpoint", expected_revision: "lost-ack-revision" });
    expect(result.current.view?.revision).toBe("lost-ack-revision");
    expect(result.current.input?.text).toBe("Even newer typing");
    expect(result.current.loadedDocuments).toEqual({});
    expect(result.current.statusPaused).toBe(false);
    expect(commands.editorialSettle).not.toHaveBeenCalled();
    expect(commands.editorialResume).not.toHaveBeenCalled();
  });
  it("does not adopt an unreviewed revision on failed confirmation", async () => {
    const observed = sourceWorkspace(); observed.revision = "observed";
    vi.mocked(commands.editorialInspectStatus).mockResolvedValue({ status: "ok", data: { workspace: observed, requires_resume: false, recovery_required: false } });
    vi.mocked(commands.editorialConfirmStatus).mockResolvedValue({ status: "error", error: "Changed after inspection" });
    const { result } = renderHook(() => useEditorialWorkspace("/library/book.md", true, "/library"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Preserve"));
    await act(async () => { await result.current.inspectStatus(); await result.current.confirmStatus(); });
    expect(result.current.view?.revision).toBe("reviewed");
    expect(result.current.input?.text).toBe("Preserve");
    expect(result.current.statusPaused).toBe(true);
    expect(result.current.error).toContain("Changed");
    expect(commands.editorialInspectStatus).toHaveBeenCalledTimes(1);
  });

  it("reattaches after an actual lost save reply without acknowledging newer input or retrying automatically", async () => {
    const observed = sourceWorkspace(); observed.revision = "save-completed-reply-lost";
    const status = { workspace: observed, requires_resume: false, recovery_required: false };
    vi.mocked(commands.editorialSettle).mockRejectedValue(new Error("Response lost"));
    vi.mocked(commands.editorialInspectStatus).mockResolvedValue({ status: "ok", data: status });
    vi.mocked(commands.editorialConfirmStatus).mockResolvedValue({ status: "ok", data: status });
    const { result } = renderHook(() => useEditorialWorkspace("/library/book.md", true, "/library"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Captured save"));
    await act(async () => { await result.current.write({ type: "save" }); });
    expect(result.current.error).toContain("Response lost");
    act(() => result.current.change("old-one", "Newer after lost response"));
    await act(async () => { await result.current.inspectStatus(); });
    await act(async () => { await result.current.confirmStatus(); });
    expect(result.current.input?.text).toBe("Newer after lost response");
    vi.useFakeTimers();
    try {
      await act(async () => { await vi.advanceTimersByTimeAsync(1500); });
      expect(commands.editorialSettle).toHaveBeenCalledTimes(1);
      vi.mocked(commands.editorialSettle).mockResolvedValue({ status: "ok", data: { workspace: observed, operation_error: null } });
      await act(async () => { await result.current.write({ type: "save" }); });
      expect(commands.editorialSettle).toHaveBeenLastCalledWith(expect.objectContaining({
        expected_revision: "save-completed-reply-lost", edit: { id: "old-one", text: "Newer after lost response" },
      }), "/library");
    } finally { vi.useRealTimers(); }
  });

  it("confirmation retains required recovery and allows only the separate explicit recovery inspection", async () => {
    const observed = sourceWorkspace(); observed.revision = "recovered-owner";
    const status = { workspace: observed, requires_resume: true, recovery_required: false };
    vi.mocked(commands.editorialInspectStatus).mockResolvedValue({ status: "ok", data: status });
    vi.mocked(commands.editorialConfirmStatus).mockResolvedValue({ status: "ok", data: status });
    vi.mocked(commands.editorialLiveRecovery).mockResolvedValue({ status: "ok", data: { type: "resume_required", after_recovery: true, checkpoints: [] } });
    const { result } = renderHook(() => useEditorialWorkspace("/library/book.md", true, "/library"));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    await act(async () => { await result.current.inspectStatus(); });
    await act(async () => { await result.current.inspectLive(); });
    expect(commands.editorialLiveRecovery).not.toHaveBeenCalled();
    await act(async () => { await result.current.confirmStatus(); });
    expect(result.current.recoveryPaused).toBe(true);
    await act(async () => { await result.current.write({ type: "save" }); });
    expect(commands.editorialSettle).not.toHaveBeenCalled();
    await act(async () => { await result.current.inspectLive(); });
    expect(commands.editorialLiveRecovery).toHaveBeenCalledWith("/library", {
      edition_id: "edition", expected_revision: "recovered-owner", action: { type: "inspect" },
    });
  });
});
