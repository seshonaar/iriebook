import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, events, type AssessmentOperationView, type AssessmentStartView } from "../bindings";
import { useTranslationAssessment } from "./useTranslationAssessment";

function operation(): AssessmentOperationView {
  return {
    id: "operation-1", chapter: "chapter-1", attempt: 1, status: "planned",
    provider: "fake", model: "stub", created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:00:00Z", total_batches: 1, completed_batches: 0,
    failed_batches: [], rejected_batches: [], unknown_batches: [], acknowledged_batches: [],
  };
}

describe("assessment start recovery", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.translationAssessmentView).mockResolvedValue({
      status: "ok",
      data: { chapter: "chapter-1", operations: [], report: null, uninterpretable: null },
    });
  });

  it("shows the real failed-event reason and does not re-lock the start control", async () => {
    let finishStart!: (value: { status: "ok"; data: AssessmentStartView }) => void;
    vi.mocked(commands.translationAssessmentStart).mockImplementation(() =>
      new Promise(resolve => { finishStart = resolve; }),
    );
    let fail!: Parameters<typeof events.translationAssessmentFailedEvent.listen>[0];
    vi.mocked(events.translationAssessmentFailedEvent.listen).mockImplementation(callback => {
      fail = callback;
      return Promise.resolve(() => {});
    });

    const { result } = renderHook(() => useTranslationAssessment(
      "/library/edition/manuscript.md", "/library", "chapter-1", "Text", "r1", true,
    ));
    await waitFor(() => expect(commands.translationAssessmentView).toHaveBeenCalled());

    await act(async () => {
      const starting = result.current.start();
      fail({
        payload: "Translation state is being written by another operation",
        event: "translation-assessment-failed-event",
        id: 0,
      });
      finishStart({
        status: "ok",
        data: { state: "planned", operation: operation(), message: null, reason: null,
          source_passages: null, translation_passages: null },
      });
      await starting;
    });

    await waitFor(() => expect(result.current.error).toContain("being written"));
    expect(result.current.running).toBeNull();
    expect(result.current.busy).toBe(false);
  });
});
