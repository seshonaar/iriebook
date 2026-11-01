import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { useEditorialWorkspace } from "./useEditorialWorkspace";
import type { EditorWorkspace } from "../bindings";

function reviewedWorkspace(): EditorWorkspace {
  return { requires_reconnect: false, edition_id: "edition", checkpoint_id: "checkpoint", revision: "review-revision", saved_revision: "saved", dirty: true,
    source_matches_at_last_refresh: true, chapters: [], review: { id: "review", source_changed: false,
      translation_changed: true, saved_state_changed: false, observed_revision: "saved", observed_chapters: [], external_source: "Source", external_translation: "External" } };
}

describe("serialized explicit resolution transport", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: reviewedWorkspace() } });
  });

  it("sends one revision-pinned request with no implicit settlement or acceptance", async () => {
    const resolved = reviewedWorkspace(); resolved.review = null; resolved.revision = "resolved";
    vi.mocked(commands.editorialApply).mockResolvedValue({ status: "ok", data: resolved });
    const { result } = renderHook(() => useEditorialWorkspace("/edition/manuscript.md", true));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    await act(async () => { await result.current.resolve("review-revision", "review", []); });
    expect(commands.editorialApply).toHaveBeenCalledWith({ edition_id: "edition", expected_revision: "review-revision",
      action: { type: "resolve", review_id: "review", chapters: [] } }, null);
    expect(commands.editorialSettle).not.toHaveBeenCalled();
    expect(result.current.view?.revision).toBe("resolved");
  });

  it("refuses resolution with uncheckpointed input and preserves that input", async () => {
    const { result } = renderHook(() => useEditorialWorkspace("/edition/manuscript.md", true));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    act(() => result.current.change("one", "New typing"));
    await act(async () => { await result.current.resolve("review-revision", "review", []); });
    expect(commands.editorialApply).not.toHaveBeenCalled();
    expect(result.current.input?.text).toBe("New typing");
    expect(result.current.error).not.toBeNull();
  });

  it("keeps review evidence on stale-review errors without automatic retry", async () => {
    vi.mocked(commands.editorialApply).mockResolvedValue({ status: "error", error: "Review is stale; Refresh explicitly" });
    const { result } = renderHook(() => useEditorialWorkspace("/edition/manuscript.md", true));
    await waitFor(() => expect(result.current.view).not.toBeNull());
    await act(async () => { await result.current.resolve("review-revision", "review", []); });
    expect(result.current.view?.review?.id).toBe("review");
    expect(result.current.error).toContain("Review is stale");
    expect(commands.editorialApply).toHaveBeenCalledTimes(1);
    expect(commands.editorialSettle).not.toHaveBeenCalled();
  });
});
