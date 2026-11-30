import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";
import {
  commands,
  events,
  type GenerationOperationView,
  type GenerationOutcomeView,
  type GenerationPreviewView,
} from "../../bindings";
import { TranslationGenerationPanel } from "./TranslationGenerationPanel";

const mocked = vi.mocked(commands);
const mockedEvents = vi.mocked(events);

function operation(overrides: Partial<GenerationOperationView> = {}): GenerationOperationView {
  return {
    id: "operation-1",
    chapter: "chapter-1",
    attempt: 1,
    supersedes: null,
    status: "planned",
    provider: "deterministic",
    model: "deterministic/echo",
    created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:00:00Z",
    total_batches: 2,
    completed_batches: 0,
    resumable_batches: [0, 1],
    failed_batches: [],
    rejected_batches: [],
    unknown_batches: [],
    acknowledged_batches: [],
    knowledge: null,
    batches: [
      { index: 0, passage_start: 0, passage_end: 1, estimated_input_tokens: 10, reserved_output_tokens: 5, knowledge: null, state: "planned" },
      { index: 1, passage_start: 1, passage_end: 2, estimated_input_tokens: 10, reserved_output_tokens: 5, knowledge: null, state: "planned" },
    ],
    ...overrides,
  };
}

function planned(overrides: Partial<GenerationPreviewView> = {}): GenerationPreviewView {
  return {
    operation: operation(),
    summary: {
      estimator: "blank_line_paragraphs/v1",
      context_window: 16384,
      reserved_output_per_batch: 4096,
      available_input: 10752,
      passage_count: 2,
      batch_count: 2,
      instructions_tokens: 0,
      previous_accepted_tokens: 0,
      knowledge_reserve_tokens: 0,
      protocol_overhead: 512,
    },
    refusal: null,
    ...overrides,
  };
}

function outcome(state: string, overrides: Partial<GenerationOperationView> = {}): GenerationOutcomeView {
  return {
    state,
    operation: operation({ status: state === "completed" ? "completed" : "incomplete", completed_batches: state === "completed" ? 2 : 0, resumable_batches: state === "completed" ? [] : [0, 1], ...overrides }),
    acknowledgement_required: [],
    rejected_batches: [],
  };
}

let progressListener: ((event: { payload: GenerationOperationView }) => void) | null = null;
let finishedListener: ((event: { payload: GenerationOutcomeView }) => void) | null = null;

describe("TranslationGenerationPanel", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    progressListener = null;
    finishedListener = null;
    mocked.translationGenerationOperations.mockResolvedValue({ status: "ok", data: [] });
    mocked.translationGenerationOperation.mockResolvedValue({ status: "ok", data: operation() });
    mocked.translationGenerationAssembled.mockResolvedValue({
      status: "ok",
      data: {
        operation: "operation-1",
        chapter: "chapter-1",
        status: "completed",
        complete: true,
        text: "Generated chapter.\n",
        missing_batches: [],
        rejected_batches: [],
      },
    });
    mocked.translationConnectionsView.mockResolvedValue({
      status: "ok",
      data: { revision: "revision-1", connections: [], roles: { translator: null, assessor: null, knowledge: null } },
    });
    mocked.translationGenerationStart.mockResolvedValue({ status: "ok", data: null });
    (mockedEvents.translationGenerationProgressEvent.listen as unknown as Mock).mockImplementation(
      (listener: typeof progressListener) => {
        progressListener = listener;
        return Promise.resolve(() => {});
      },
    );
    (mockedEvents.translationGenerationFinishedEvent.listen as unknown as Mock).mockImplementation(
      (listener: typeof finishedListener) => {
        finishedListener = listener;
        return Promise.resolve(() => {});
      },
    );
    (mockedEvents.translationGenerationFailedEvent.listen as unknown as Mock).mockImplementation(
      () => Promise.resolve(() => {}),
    );
  });

  afterEach(() => cleanup());

  it("shows a refusal as a refusal, with no attempt to start", async () => {
    mocked.translationGenerationPreview.mockResolvedValue({
      status: "ok",
      data: {
        operation: null,
        summary: null,
        refusal: { message: "The chapter has no translatable passages.", reason: "empty_chapter", context_window: 16384, available_input: 10752 },
      },
    });
    const user = userEvent.setup();
    render(<TranslationGenerationPanel bookPath="/library/book/manuscript.md" libraryPath="/library" chapterId="chapter-1" heading="One" disabled={false} />);

    await user.click(screen.getByRole("button", { name: "translation.generation.plan" }));
    expect(await screen.findByText("The chapter has no translatable passages.")).toBeInTheDocument();
    expect(screen.getByText("translation.generation.reason.empty_chapter")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "translation.generation.start" })).toBeDisabled();
  });

  it("plans a chapter, reports the plan, and starts the planned operation", async () => {
    mocked.translationGenerationPreview.mockResolvedValue({ status: "ok", data: planned() });
    const user = userEvent.setup();
    render(<TranslationGenerationPanel bookPath="/library/book/manuscript.md" libraryPath="/library" chapterId="chapter-1" heading="One" disabled={false} />);

    await user.click(screen.getByRole("button", { name: "translation.generation.plan" }));
    expect(await screen.findByTestId("plan-summary")).toHaveTextContent("translation.generation.using");
    expect(mocked.translationGenerationPreview).toHaveBeenCalledWith("/library/book/manuscript.md", {
      chapter: "chapter-1",
      connection: null,
      library_path: "/library",
    });

    await user.click(screen.getByRole("button", { name: "translation.generation.start" }));
    await waitFor(() => expect(mocked.translationGenerationStart).toHaveBeenCalledWith(
      "/library/book/manuscript.md",
      "operation-1",
      null,
    ));
  });

  it("discloses the reserve and the frozen selection without inventing a total", async () => {
    const view = planned();
    view.summary!.knowledge_reserve_tokens = 20;
    view.operation!.knowledge = { allowance_tokens: 20, guidance_entries: 1, active_terminology: 3 };
    view.operation!.batches[0].knowledge = {
      selected_tokens: 17,
      terminology_included: 1,
      terminology_omitted: 1,
      terminology_irrelevant: 1,
    };
    mocked.translationGenerationPreview.mockResolvedValue({ status: "ok", data: view });
    const user = userEvent.setup();
    render(<TranslationGenerationPanel bookPath="/library/book/manuscript.md" libraryPath="/library" chapterId="chapter-1" heading="One" disabled={false} />);

    await user.click(screen.getByRole("button", { name: "translation.generation.plan" }));
    expect(await screen.findByTestId("knowledge-disclosure")).toHaveTextContent("20");
    expect(screen.getByTestId("knowledge-disclosure")).toHaveTextContent("translation.generation.knowledge.activeTerminology");
    // The batch line names the frozen facts; it does not compute a plan-wide "used" total.
    expect(screen.getByTestId("batch-knowledge-0")).toHaveTextContent("translation.generation.knowledge.batch");
    expect(screen.queryByTestId("batch-knowledge-1")).toBeNull();
  });

  it("renders progress and the verdict carried by events, not by prediction", async () => {
    mocked.translationGenerationPreview.mockResolvedValue({ status: "ok", data: planned() });
    const user = userEvent.setup();
    render(<TranslationGenerationPanel bookPath="/library/book/manuscript.md" libraryPath="/library" chapterId="chapter-1" heading="One" disabled={false} />);
    await user.click(screen.getByRole("button", { name: "translation.generation.plan" }));
    await user.click(screen.getByRole("button", { name: "translation.generation.start" }));

    act(() => progressListener?.({ payload: operation({ status: "running", completed_batches: 1 }) }));
    expect(await screen.findByTestId("generation-status")).toHaveTextContent("translation.generation.state.running");
    const progress = screen.getByRole("progressbar", { name: "translation.generation.progressLabel" });
    expect(progress).toHaveAttribute("value", "1");
    expect(progress).toHaveAttribute("max", "2");

    act(() => finishedListener?.({ payload: outcome("completed") }));
    expect(await screen.findByTestId("generation-outcome")).toHaveTextContent("translation.generation.state.completed");
  });

  it("shows the assembled draft and applies it only on explicit use", async () => {
    mocked.translationGenerationPreview.mockResolvedValue({ status: "ok", data: planned() });
    mocked.translationGenerationAssembled.mockResolvedValue({
      status: "ok",
      data: {
        operation: "operation-1",
        chapter: "chapter-1",
        status: "completed",
        complete: true,
        text: "Primul paragraf.\n\nAl doilea paragraf.\n",
        missing_batches: [],
        rejected_batches: [],
      },
    });
    const onUseTranslation = vi.fn().mockResolvedValue(undefined);
    const user = userEvent.setup();
    render(<TranslationGenerationPanel bookPath="/library/book/manuscript.md" libraryPath="/library"
      chapterId="chapter-1" heading="One" disabled={false} onUseTranslation={onUseTranslation} />);
    await user.click(screen.getByRole("button", { name: "translation.generation.plan" }));
    await user.click(screen.getByRole("button", { name: "translation.generation.start" }));

    act(() => finishedListener?.({ payload: outcome("completed") }));

    const draft = await screen.findByTestId("generated-result");
    const controls = screen.getByRole("region", { name: "translation.generation.controls" });
    expect(draft).toHaveAccessibleName("translation.generation.result.title");
    expect(draft).toHaveTextContent("Primul paragraf.");
    expect(within(draft).queryByRole("button")).not.toBeInTheDocument();
    expect(onUseTranslation).not.toHaveBeenCalled();
    await user.click(within(controls).getByRole("button", { name: "translation.generation.result.use" }));
    await waitFor(() => expect(onUseTranslation).toHaveBeenCalledWith("Primul paragraf.\n\nAl doilea paragraf.\n"));
    expect(await screen.findByText("translation.generation.result.applied")).toBeInTheDocument();
  });

  it("sets a generated draft as the before version for Knowledge review", async () => {
    mocked.translationGenerationPreview.mockResolvedValue({ status: "ok", data: planned() });
    mocked.translationGenerationSetKnowledgeBefore.mockResolvedValue({ status: "ok", data: null });
    const user = userEvent.setup();
    render(<TranslationGenerationPanel bookPath="/library/book/manuscript.md" libraryPath="/library"
      chapterId="chapter-1" heading="One" disabled={false} />);
    await user.click(screen.getByRole("button", { name: "translation.generation.plan" }));
    await user.click(screen.getByRole("button", { name: "translation.generation.start" }));
    act(() => finishedListener?.({ payload: outcome("completed") }));
    await screen.findByTestId("generated-result");

    const controls = screen.getByRole("region", { name: "translation.generation.controls" });
    await user.click(within(controls).getByRole("button", { name: "translation.generation.result.setBefore" }));

    await waitFor(() => expect(mocked.translationGenerationSetKnowledgeBefore).toHaveBeenCalledWith(
      "/library/book/manuscript.md",
      "operation-1",
    ));
    expect(await screen.findByText("translation.generation.result.beforeSaved")).toBeInTheDocument();
  });

  it("re-reads the record after a settle so recovery is visible without a reload", async () => {
    mocked.translationGenerationPreview.mockResolvedValue({ status: "ok", data: planned() });
    mocked.translationGenerationOperation.mockResolvedValue({
      status: "ok",
      data: operation({ status: "incomplete", unknown_batches: [0] }),
    });
    const user = userEvent.setup();
    render(<TranslationGenerationPanel bookPath="/library/book/manuscript.md" libraryPath="/library" chapterId="chapter-1" heading="One" disabled={false} />);
    await user.click(screen.getByRole("button", { name: "translation.generation.plan" }));
    await user.click(screen.getByRole("button", { name: "translation.generation.start" }));

    act(() => finishedListener?.({ payload: outcome("cancelled") }));

    await waitFor(() => expect(mocked.translationGenerationOperation).toHaveBeenCalledWith(
      "/library/book/manuscript.md",
      "operation-1",
    ));
    expect(await screen.findByText("translation.generation.unknownExplanation")).toBeInTheDocument();
  });

  it("does not stop a run when the panel goes away", async () => {
    // The detachment guarantee lives in the service, not in React. The only way unmounting could
    // break it is if the panel cancelled on teardown, so that is the property worth pinning.
    mocked.translationGenerationPreview.mockResolvedValue({ status: "ok", data: planned() });
    const user = userEvent.setup();
    const view = render(<TranslationGenerationPanel bookPath="/library/book/manuscript.md" libraryPath="/library" chapterId="chapter-1" heading="One" disabled={false} />);
    await user.click(screen.getByRole("button", { name: "translation.generation.plan" }));
    await user.click(screen.getByRole("button", { name: "translation.generation.start" }));
    await waitFor(() => expect(mocked.translationGenerationStart).toHaveBeenCalled());

    view.unmount();
    expect(mocked.translationGenerationCancel).not.toHaveBeenCalled();
  });

  it("re-reads the record on remount instead of relying on an event it may have missed", async () => {
    const first = render(<TranslationGenerationPanel bookPath="/library/book/manuscript.md" libraryPath="/library" chapterId="chapter-1" heading="One" disabled={false} />);
    await waitFor(() => expect(mocked.translationGenerationOperations).toHaveBeenCalledTimes(1));
    first.unmount();

    render(<TranslationGenerationPanel bookPath="/library/book/manuscript.md" libraryPath="/library" chapterId="chapter-1" heading="One" disabled={false} />);
    await waitFor(() => expect(mocked.translationGenerationOperations).toHaveBeenCalledTimes(2));
  });

  it("asks for acknowledgement of exactly the batches whose outcome is unknown", async () => {
    mocked.translationGenerationPreview.mockResolvedValue({
      status: "ok",
      data: planned({ operation: operation({ unknown_batches: [1] }) }),
    });
    mocked.translationGenerationAcknowledge.mockResolvedValue({
      status: "ok",
      data: operation({ unknown_batches: [], acknowledged_batches: [1] }),
    });
    const user = userEvent.setup();
    render(<TranslationGenerationPanel bookPath="/library/book/manuscript.md" libraryPath="/library" chapterId="chapter-1" heading="One" disabled={false} />);
    await user.click(screen.getByRole("button", { name: "translation.generation.plan" }));
    expect(await screen.findByText("translation.generation.unknownExplanation")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "translation.generation.acknowledge" }));
    await waitFor(() => expect(mocked.translationGenerationAcknowledge).toHaveBeenCalledWith(
      "/library/book/manuscript.md",
      "operation-1",
      [1],
    ));
  });

  it("does not offer regeneration while the attempt is running", async () => {
    mocked.translationGenerationOperations.mockResolvedValue({
      status: "ok",
      data: [operation({ status: "running" })],
    });
    render(<TranslationGenerationPanel bookPath="/library/book/manuscript.md" libraryPath="/library" chapterId="chapter-1" heading="One" disabled={false} />);
    await screen.findByTestId("generation-status");
    expect(screen.queryByRole("button", { name: "translation.generation.regenerate" })).toBeNull();
    // An incomplete attempt can still be regenerated explicitly.
    cleanup();
    mocked.translationGenerationOperations.mockResolvedValue({
      status: "ok",
      data: [operation({ status: "incomplete" })],
    });
    render(<TranslationGenerationPanel bookPath="/library/book/manuscript.md" libraryPath="/library" chapterId="chapter-1" heading="One" disabled={false} />);
    expect(await screen.findByRole("button", { name: "translation.generation.regenerate" })).toBeInTheDocument();
  });

  it("keeps Stop available while a settlement blocks the other acts", async () => {
    mocked.translationGenerationOperations.mockResolvedValue({
      status: "ok",
      data: [operation({ status: "running" })],
    });
    mocked.translationGenerationCancel.mockResolvedValue({ status: "ok", data: operation({ status: "incomplete" }) });
    const user = userEvent.setup();
    render(<TranslationGenerationPanel bookPath="/library/book/manuscript.md" libraryPath="/library" chapterId="chapter-1" heading="One"
      disabled={true} stopDisabled={false} />);

    expect(await screen.findByRole("button", { name: "translation.generation.stop" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "translation.generation.plan" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "translation.generation.stop" }));
    await waitFor(() => expect(mocked.translationGenerationCancel).toHaveBeenCalledWith(
      "/library/book/manuscript.md",
      "operation-1",
    ));
  });

  it("stops the attempt it is displaying", async () => {
    mocked.translationGenerationPreview.mockResolvedValue({
      status: "ok",
      data: planned({ operation: operation({ status: "running" }) }),
    });
    mocked.translationGenerationCancel.mockResolvedValue({ status: "ok", data: operation({ status: "incomplete" }) });
    const user = userEvent.setup();
    render(<TranslationGenerationPanel bookPath="/library/book/manuscript.md" libraryPath="/library" chapterId="chapter-1" heading="One" disabled={false} />);
    await user.click(screen.getByRole("button", { name: "translation.generation.plan" }));
    await user.click(screen.getByRole("button", { name: "translation.generation.stop" }));
    await waitFor(() => expect(mocked.translationGenerationCancel).toHaveBeenCalledWith(
      "/library/book/manuscript.md",
      "operation-1",
    ));
  });
});
