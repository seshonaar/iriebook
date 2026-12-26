import { act, renderHook, waitFor } from "@testing-library/react";
import type { Event } from "@tauri-apps/api/event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  commands,
  events,
  type AssessmentOperationView,
  type AssessmentOutcomeView,
  type AssessmentStartView,
} from "../bindings";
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

  it("does not re-lock the start control when completion beats the planned response", async () => {
    let finishStart!: (value: { status: "ok"; data: AssessmentStartView }) => void;
    vi.mocked(commands.translationAssessmentStart).mockImplementation(() =>
      new Promise(resolve => { finishStart = resolve; }),
    );
    let finishRun!: (event: Event<AssessmentOutcomeView>) => void;
    vi.mocked(events.translationAssessmentFinishedEvent.listen).mockImplementation(callback => {
      finishRun = callback;
      return Promise.resolve(() => {});
    });

    const { result } = renderHook(() => useTranslationAssessment(
      "/library/edition/manuscript.md", "/library", "chapter-1", "Text", "r1", true,
    ));
    await waitFor(() => expect(commands.translationAssessmentView).toHaveBeenCalled());

    await act(async () => {
      const starting = result.current.start();
      const completed = operation();
      completed.status = "completed";
      finishRun({
        payload: { state: "completed", operation: completed } satisfies AssessmentOutcomeView,
        event: "translation-assessment-finished-event",
        id: 0,
      });
      finishStart({
        status: "ok",
        data: { state: "planned", operation: operation(), message: null, reason: null,
          source_passages: null, translation_passages: null, alignment_location: null },
      });
      await starting;
    });

    expect(result.current.running).toBeNull();
    expect(result.current.busy).toBe(false);
  });

  it("shows the real failed-event reason and does not re-lock the start control", async () => {
    let finishStart!: (value: { status: "ok"; data: AssessmentStartView }) => void;
    vi.mocked(commands.translationAssessmentStart).mockImplementation(() =>
      new Promise(resolve => { finishStart = resolve; }),
    );
    let fail!: (event: Event<string>) => void;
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
          source_passages: null, translation_passages: null, alignment_location: null },
      });
      await starting;
    });

    await waitFor(() => expect(result.current.error).toContain("being written"));
    expect(result.current.running).toBeNull();
    expect(result.current.busy).toBe(false);
  });

  it("lets only the latest chapter read update the projection", async () => {
    type ViewResult = Awaited<ReturnType<typeof commands.translationAssessmentView>>;
    let finishFirst!: (value: ViewResult) => void;
    let finishSecond!: (value: ViewResult) => void;
    vi.mocked(commands.translationAssessmentView).mockImplementation((_book, _library, chapter) =>
      new Promise(resolve => {
        if (chapter === "chapter-1") finishFirst = resolve;
        else finishSecond = resolve;
      }),
    );

    const { result, rerender } = renderHook(
      ({ chapter }) => useTranslationAssessment(
        "/library/edition/manuscript.md", "/library", chapter, "Text", "r1", true,
      ),
      { initialProps: { chapter: "chapter-1" } },
    );
    await waitFor(() => expect(commands.translationAssessmentView).toHaveBeenCalledTimes(1));

    rerender({ chapter: "chapter-2" });
    await waitFor(() => expect(commands.translationAssessmentView).toHaveBeenCalledTimes(2));

    await act(async () => {
      finishSecond({
        status: "ok",
        data: { chapter: "chapter-2", operations: [], report: null, uninterpretable: null },
      });
    });
    await waitFor(() => expect(result.current.view?.chapter).toBe("chapter-2"));

    await act(async () => {
      finishFirst({
        status: "ok",
        data: { chapter: "chapter-1", operations: [], report: null, uninterpretable: null },
      });
    });
    expect(result.current.view?.chapter).toBe("chapter-2");
  });
});
