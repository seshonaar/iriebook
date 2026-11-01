import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { sourcePlan, sourceWorkspace } from "../test/editorialSourceFixtures";
import { useEditorialWorkspace } from "./useEditorialWorkspace";

describe("single-request explicit adoption transport", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: sourceWorkspace() } });
  });

  it("uses the confirmed plan revision without implicit preview, save, Refresh or acceptance", async () => {
    const adopted = sourceWorkspace(); adopted.review = null; adopted.revision = "adopted";
    vi.mocked(commands.editorialApply).mockResolvedValue({ status: "ok", data: adopted });
    const { result } = renderHook(() => useEditorialWorkspace("/edition/manuscript.md", true));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    await act(async () => { await result.current.adopt("reviewed", "review", sourcePlan().active); });
    expect(commands.editorialApply).toHaveBeenCalledWith({ edition_id: "edition", expected_revision: "reviewed",
      action: { type: "adopt", review_id: "review", assignments: sourcePlan().active } }, null);
    expect(commands.editorialSettle).not.toHaveBeenCalled();
    expect(commands.editorialSourcePreview).not.toHaveBeenCalled();
    expect(commands.editorialSourcePlan).not.toHaveBeenCalled();
    expect(result.current.view?.revision).toBe("adopted");
  });

  it("preserves the review and choices on a competing-manuscript refusal without retrying", async () => {
    vi.mocked(commands.editorialApply).mockResolvedValue({ status: "error", error: "Settle pending and competing translation edits before adopting source structure" });
    const { result } = renderHook(() => useEditorialWorkspace("/edition/manuscript.md", true));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    await act(async () => { await result.current.adopt("reviewed", "review", sourcePlan().active); });
    expect(result.current.error).toContain("competing translation");
    expect(result.current.view?.review?.id).toBe("review");
    expect(commands.editorialApply).toHaveBeenCalledTimes(1);
    expect(commands.editorialSettle).not.toHaveBeenCalled();
  });

  it("refuses to adopt over newer uncheckpointed typing", async () => {
    const { result } = renderHook(() => useEditorialWorkspace("/edition/manuscript.md", true));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("old-one", "Keep newest input"));
    await act(async () => { await result.current.adopt("reviewed", "review", sourcePlan().active); });
    expect(commands.editorialApply).not.toHaveBeenCalled();
    expect(result.current.input?.text).toBe("Keep newest input");
    expect(result.current.error).not.toBeNull();
  });
});
