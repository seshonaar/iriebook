import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";
import {
  commands,
  events,
  type AutoTranslationOutcomeView,
  type AutoTranslationPreviewView,
  type AutoTranslationProgressView,
} from "../../bindings";
import { AutoTranslationPanel } from "./AutoTranslationPanel";
import { useTranslationAuto } from "../../hooks/useTranslationAuto";

const mocked = vi.mocked(commands);
const mockedEvents = vi.mocked(events);

function preview(overrides: Partial<AutoTranslationPreviewView> = {}): AutoTranslationPreviewView {
  return {
    total_chapters: 2,
    candidates: 1,
    accepted_current: 1,
    retired: 0,
    empty: 0,
    skipped_existing: 0,
    blocked: 0,
    reusable_completed: 0,
    resumable: 0,
    needs_plan: 1,
    dirty: false,
    active_review: false,
    requires_reconnect: false,
    provider: "deterministic",
    model: "deterministic/echo",
    connection_error: null,
    block_code: null,
    block_reason: null,
    can_start: true,
    chapters: [
      {
        id: "chapter-1",
        heading: "One",
        position: 1,
        action: "plan",
        acceptance: "not_accepted",
        has_text: false,
        source_empty: false,
        operation: null,
        operation_status: null,
        detail: null,
      },
    ],
    ...overrides,
  };
}

function progress(overrides: Partial<AutoTranslationProgressView> = {}): AutoTranslationProgressView {
  return {
    run_id: "run-1",
    book_path: "/edition/manuscript.md",
    state: "running",
    stage: "translating",
    chapter: "chapter-1",
    heading: "One",
    chapter_index: 1,
    total_candidates: 1,
    processed: 0,
    accepted: 0,
    skipped: 0,
    failed: 0,
    total_batches: 2,
    completed_batches: 1,
    operation: "operation-1",
    message: null,
    ...overrides,
  };
}

function outcome(overrides: Partial<AutoTranslationOutcomeView> = {}): AutoTranslationOutcomeView {
  return {
    run_id: "run-1",
    book_path: "/edition/manuscript.md",
    state: "completed",
    total_candidates: 1,
    accepted_count: 1,
    applied_count: 0,
    skipped_count: 0,
    accepted: [{ chapter: "chapter-1", heading: "One", state: "accepted", message: null }],
    applied: [],
    skipped: [],
    failed: null,
    error: null,
    ...overrides,
  };
}

let progressListener: ((event: { payload: AutoTranslationProgressView }) => void) | null = null;
let finishedListener: ((event: { payload: AutoTranslationOutcomeView }) => void) | null = null;
let failedListener: ((event: { payload: { book_path: string; error: string } }) => void) | null = null;

function Host() {
  const auto = useTranslationAuto("/edition/manuscript.md", "/library", true, "revision-1", { kind: "book" });
  return <AutoTranslationPanel auto={auto} dirty={false} pending={false} busy={false} />;
}

function panel() {
  return render(<Host />);
}

describe("AutoTranslationPanel", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    progressListener = null;
    finishedListener = null;
    failedListener = null;
    mocked.translationAutoPreview.mockResolvedValue({ status: "ok", data: preview() });
    mocked.translationAutoStart.mockResolvedValue({ status: "ok", data: "run-1" });
    mocked.translationAutoCancel.mockResolvedValue({ status: "ok", data: null });
    mocked.translationAutoStatus.mockResolvedValue({ status: "ok", data: null });
    (mockedEvents.translationAutoProgressEvent.listen as unknown as Mock).mockImplementation(
      (listener: typeof progressListener) => {
        progressListener = listener;
        return Promise.resolve(() => {});
      },
    );
    (mockedEvents.translationAutoFinishedEvent.listen as unknown as Mock).mockImplementation(
      (listener: typeof finishedListener) => {
        finishedListener = listener;
        return Promise.resolve(() => {});
      },
    );
    (mockedEvents.translationAutoFailedEvent.listen as unknown as Mock).mockImplementation(
      (listener: typeof failedListener) => {
        failedListener = listener;
        return Promise.resolve(() => {});
      },
    );
  });

  afterEach(() => cleanup());

  it("shows the conservative counts and starts without overwriting existing text", async () => {
    const user = userEvent.setup();
    panel();
    expect(await screen.findByText("translation.auto.remainingLabel")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "translation.auto.start" }));
    await waitFor(() => expect(mocked.translationAutoStart).toHaveBeenCalledWith({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
      intent: { kind: "translate_remaining", include_existing: false },
    }));
  });

  it("opting into existing text reloads the plan with the overwrite flag", async () => {
    const user = userEvent.setup();
    panel();
    await user.click(await screen.findByRole("checkbox"));
    await waitFor(() => expect(mocked.translationAutoPreview).toHaveBeenCalledWith({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
      intent: { kind: "translate_remaining", include_existing: true },
    }));
  });

  it("renders live progress and stops the active run", async () => {
    const user = userEvent.setup();
    panel();
    await user.click(await screen.findByRole("button", { name: "translation.auto.start" }));
    act(() => progressListener?.({ payload: progress() }));
    expect(await screen.findByText("translation.auto.stage.translating")).toBeInTheDocument();
    expect(screen.getByText("translation.auto.batch")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "translation.auto.stop" }));
    await waitFor(() => expect(mocked.translationAutoCancel).toHaveBeenCalledWith(
      "/edition/manuscript.md",
      "run-1",
    ));
  });

  it("shows the terminal summary and refreshes the preview", async () => {
    const user = userEvent.setup();
    panel();
    await user.click(await screen.findByRole("button", { name: "translation.auto.start" }));
    act(() => progressListener?.({ payload: progress() }));
    act(() => finishedListener?.({ payload: outcome() }));
    expect(await screen.findByTestId("auto-translation-outcome")).toHaveTextContent(
      "translation.auto.outcome.completed",
    );
    await waitFor(() => expect(mocked.translationAutoPreview.mock.calls.length).toBeGreaterThanOrEqual(2));
  });

  it("disables the run when a dirty editor blocks it", async () => {
    mocked.translationAutoPreview.mockResolvedValue({
      status: "ok",
      data: preview({ dirty: true, can_start: false, block_code: "dirty", blocked: 0 }),
    });
    panel();
    expect(await screen.findByText("translation.auto.block.dirty")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "translation.auto.start" })).toBeDisabled();
  });

  it("shows blocked chapters without pretending they will be translated", async () => {
    mocked.translationAutoPreview.mockResolvedValue({
      status: "ok",
      data: preview({
        blocked: 1,
        candidates: 1,
        needs_plan: 1,
        chapters: [{
          id: "chapter-1",
          heading: "One",
          position: 1,
          action: "blocked",
          acceptance: "not_accepted",
          has_text: false,
          source_empty: false,
          operation: "operation-1",
          operation_status: "incomplete",
          detail: "Batches 2 have an unknown provider outcome.",
        }],
      }),
    });
    panel();
    expect(await screen.findByText("translation.auto.blockedWarning")).toBeInTheDocument();
    expect(screen.getByText("translation.auto.action.blocked")).toBeInTheDocument();
  });
});
