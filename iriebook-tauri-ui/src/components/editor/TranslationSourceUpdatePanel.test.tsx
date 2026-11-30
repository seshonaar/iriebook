import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";
import {
  commands,
  events,
  type EditorWorkspace,
  type SourceCoverageView,
  type SourceUpdateOperationView,
  type SourceUpdatePreviewView,
  type SourceUpdateProposalView,
} from "../../bindings";
import { TranslationSourceUpdatePanel } from "./TranslationSourceUpdatePanel";

const mocked = vi.mocked(commands);
const mockedEvents = vi.mocked(events);

function workspace(overrides: Partial<EditorWorkspace> = {}): EditorWorkspace {
  return {
    requires_reconnect: false,
    edition_id: "edition-1",
    checkpoint_id: "checkpoint-1",
    revision: "revision-1",
    saved_revision: "saved-1",
    dirty: false,
    source_matches_at_last_refresh: false,
    chapters: [
      {
        id: "chapter-1", kind: "chapter", heading: "One", source: "Alpha source.", text: "Alpha.", saved_text: "Alpha.",
        saved: true, accepted: true, edited_since_acceptance: false, retained: false, retired: false,
        observed_source_differs: true, acceptances: [],
      },
      {
        id: "chapter-2", kind: "chapter", heading: "Two", source: "Beta source.", text: "Beta.", saved_text: "Beta.",
        saved: true, accepted: true, edited_since_acceptance: false, retained: true, retired: false,
        observed_source_differs: false, acceptances: [],
      },
    ],
    review: null,
    ...overrides,
  };
}

function coverage(overrides: Partial<SourceCoverageView> = {}): SourceCoverageView {
  return {
    chapters: [
      {
        chapter: "chapter-1",
        status: "stale",
        retained: false,
        retired: false,
        published: true,
        affected: true,
        can_retire: false,
        can_restore: false,
        covered_source: "sha256:covered",
        observed_source: "sha256:observed",
        change_count: 1,
        unresolved_count: 1,
        changes: [{
          id: "change-1",
          kind: "replace",
          old_start: 0,
          old_end: 12,
          old_text: "Alpha source.",
          new_start: 0,
          new_end: 13,
          new_text: "Alpha revised.",
          resolved: false,
          resolution: null,
        }],
      },
      {
        chapter: "chapter-2",
        status: "current",
        retained: true,
        retired: false,
        published: true,
        affected: false,
        can_retire: true,
        can_restore: false,
        covered_source: "sha256:covered-two",
        observed_source: null,
        change_count: 0,
        unresolved_count: 0,
        changes: [],
      },
    ],
    current_count: 1,
    stale_count: 1,
    unknown_count: 0,
    affected_count: 1,
    retained_count: 1,
    retired_count: 0,
    ...overrides,
  };
}

function operation(overrides: Partial<SourceUpdateOperationView> = {}): SourceUpdateOperationView {
  return {
    id: "operation-1",
    chapter: "chapter-1",
    attempt: 1,
    status: "planned",
    provider: "deterministic",
    model: "deterministic/echo",
    created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:00:00Z",
    total_batches: 1,
    completed_batches: 0,
    can_resume: true,
    can_stop: true,
    resumable_batches: [0],
    failed_batches: [],
    rejected_batches: [],
    unknown_batches: [],
    acknowledged_batches: [],
    knowledge: null,
    batches: [{ index: 0, change_start: 0, change_end: 1, estimated_input_tokens: 10, reserved_output_tokens: 5, state: "planned" }],
    ...overrides,
  };
}

function proposal(overrides: Partial<SourceUpdateProposalView> = {}): SourceUpdateProposalView {
  return {
    operation: "operation-1",
    chapter: "chapter-1",
    working_snapshot: "sha256:working",
    provider: "deterministic",
    model: "deterministic/echo",
    created_at: "2026-01-01T00:00:00Z",
    changes: [{
      id: "change-1",
      position: 0,
      kind: "replace",
      old_start: 0,
      old_end: 12,
      old_text: "Alpha source.",
      new_start: 0,
      new_end: 13,
      new_text: "Alpha revised.",
      edit: {
        id: "edit-1",
        action: "replace",
        target: "Alpha.",
        replacement: "Alpha revised.",
        rationale: "The source changed.",
        target_state: "ready",
        range_start: 0,
        range_end: 6,
        navigation_start: 0,
        navigation_end: 6,
      },
      resolution: null,
      resolution_current: false,
    }],
    resolved_count: 0,
    unresolved_count: 1,
    stale_resolution_count: 0,
    can_advance: false,
    ...overrides,
  };
}

function preview(overrides: Partial<SourceUpdatePreviewView> = {}): SourceUpdatePreviewView {
  return {
    state: "planned",
    operation: operation(),
    summary: {
      change_count: 1,
      batches: [{ index: 0, change_start: 0, change_end: 1, estimated_input_tokens: 10, reserved_output_tokens: 5, state: "planned" }],
      essential_input_tokens: 100,
      per_change_context_tokens: 20,
    },
    message: null,
    reason: null,
    ...overrides,
  };
}

function panel(workspaceValue = workspace(), onWorkspace = vi.fn()) {
  return (
    <TranslationSourceUpdatePanel
      bookPath="/library/english/manuscript.md"
      libraryPath="/library"
      workspace={workspaceValue}
      active
      disabled={false}
      onWorkspace={onWorkspace}
      onNavigate={vi.fn()}
    />
  );
}

function renderPanel(onWorkspace = vi.fn()) {
  return render(panel(workspace(), onWorkspace));
}

let progressListener: ((event: { payload: SourceUpdateOperationView }) => void) | null = null;
let finishedListener: ((event: { payload: { state: string; operation: SourceUpdateOperationView | null; acknowledgement_required: number[]; reason: string | null; message: string | null } }) => void) | null = null;

describe("TranslationSourceUpdatePanel", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    progressListener = null;
    finishedListener = null;
    mocked.translationSourceCoverage.mockResolvedValue({ status: "ok", data: coverage() });
    mocked.translationSourceUpdateOperations.mockResolvedValue({ status: "ok", data: [] });
    mocked.translationSourceProposal.mockResolvedValue({ status: "ok", data: null });
    mocked.translationSourceApply.mockResolvedValue({ status: "ok", data: { state: "applied", workspace: workspace() } });
    mocked.translationSourceResolve.mockResolvedValue({ status: "ok", data: workspace() });
    mocked.translationSourceAdvance.mockResolvedValue({ status: "ok", data: workspace() });
    mocked.translationSourceUpdateStart.mockResolvedValue({ status: "ok", data: null });
    (mockedEvents.translationSourceUpdateProgressEvent.listen as unknown as Mock).mockImplementation(
      (listener: typeof progressListener) => {
        progressListener = listener;
        return Promise.resolve(() => {});
      },
    );
    (mockedEvents.translationSourceUpdateFinishedEvent.listen as unknown as Mock).mockImplementation(
      (listener: typeof finishedListener) => {
        finishedListener = listener;
        return Promise.resolve(() => {});
      },
    );
  });

  afterEach(() => cleanup());

  it("plans and starts an update for the affected chapter", async () => {
    mocked.translationSourceUpdatePreview.mockResolvedValue({ status: "ok", data: preview() });
    const user = userEvent.setup();
    renderPanel();

    await screen.findByTestId("source-coverage-chapter-1");
    const detail = screen.getByTestId("source-update-detail");
    await user.click(within(detail).getByRole("button", { name: "translation.sourceUpdate.plan" }));

    await waitFor(() => expect(mocked.translationSourceUpdatePreview).toHaveBeenCalledWith(
      "/library/english/manuscript.md",
      { chapter: "chapter-1", connection: null, library_path: "/library" },
    ));
    expect(await screen.findByTestId("source-plan-summary")).toHaveTextContent("translation.sourceUpdate.changeCount");
    expect(screen.getByTestId("source-update-status")).toHaveTextContent("translation.sourceUpdate.state.planned");

    await user.click(screen.getByRole("button", { name: "translation.sourceUpdate.start" }));
    await waitFor(() => expect(mocked.translationSourceUpdateStart).toHaveBeenCalledWith(
      "/library/english/manuscript.md", "operation-1", null,
    ));
  });

  it("reloads the projection when the editor revision changes", async () => {
    const view = render(panel());
    await waitFor(() => expect(mocked.translationSourceCoverage).toHaveBeenCalledTimes(1));
    mocked.translationSourceCoverage.mockResolvedValue({
      status: "ok",
      data: coverage({ stale_count: 0, affected_count: 0, current_count: 2 }),
    });

    view.rerender(panel(workspace({ revision: "revision-2" })));
    await waitFor(() => expect(mocked.translationSourceCoverage).toHaveBeenCalledTimes(2));
    expect(await screen.findByTestId("source-coverage-counts")).toHaveTextContent("2");
  });

  it("does not carry one chapter's plan summary into another chapter", async () => {
    mocked.translationSourceUpdatePreview.mockResolvedValue({ status: "ok", data: preview() });
    const user = userEvent.setup();
    renderPanel();

    const detail = await screen.findByTestId("source-update-detail");
    await user.click(within(detail).getByRole("button", { name: "translation.sourceUpdate.plan" }));
    expect(await screen.findByTestId("source-plan-summary")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Two" }));
    expect(screen.queryByTestId("source-plan-summary")).toBeNull();
    expect(screen.queryByTestId("source-update-status")).toBeNull();
  });

  it("shows live progress and offers resume and stop for an unfinished attempt", async () => {
    mocked.translationSourceUpdateOperations.mockResolvedValue({ status: "ok", data: [operation()] });
    mocked.translationSourceUpdateCancel.mockResolvedValue({ status: "ok", data: operation({ status: "incomplete", resumable_batches: [0] }) });
    const user = userEvent.setup();
    renderPanel();

    expect(await screen.findByTestId("source-update-status")).toHaveTextContent("translation.sourceUpdate.state.planned");
    await user.click(screen.getByRole("button", { name: "translation.sourceUpdate.resume" }));
    await waitFor(() => expect(mocked.translationSourceUpdateStart).toHaveBeenCalledWith(
      "/library/english/manuscript.md", "operation-1", null,
    ));

    act(() => progressListener?.({ payload: operation({ status: "running", completed_batches: 0 }) }));
    expect(await screen.findByTestId("source-update-status")).toHaveTextContent("translation.sourceUpdate.state.running");

    await user.click(screen.getByRole("button", { name: "translation.sourceUpdate.stop" }));
    await waitFor(() => expect(mocked.translationSourceUpdateCancel).toHaveBeenCalledWith(
      "/library/english/manuscript.md", "operation-1",
    ));
  });

  it("reloads the proposal when a run completes without an editor revision", async () => {
    mocked.translationSourceUpdatePreview.mockResolvedValue({ status: "ok", data: preview() });
    const user = userEvent.setup();
    renderPanel();

    const detail = await screen.findByTestId("source-update-detail");
    await user.click(within(detail).getByRole("button", { name: "translation.sourceUpdate.plan" }));
    await user.click(screen.getByRole("button", { name: "translation.sourceUpdate.start" }));
    mocked.translationSourceProposal.mockResolvedValue({ status: "ok", data: proposal() });

    act(() => finishedListener?.({
      payload: {
        state: "completed",
        operation: operation({ status: "completed", completed_batches: 1, resumable_batches: [] }),
        acknowledgement_required: [],
        reason: null,
        message: null,
      },
    }));

    expect(await screen.findByTestId("source-proposal")).toBeInTheDocument();
    await waitFor(() => expect(mocked.translationSourceProposal).toHaveBeenCalledTimes(2));
  });

  it("renders a refused outcome by its typed reason rather than core prose", async () => {
    mocked.translationSourceUpdatePreview.mockResolvedValue({ status: "ok", data: preview() });
    const user = userEvent.setup();
    renderPanel();

    const detail = await screen.findByTestId("source-update-detail");
    await user.click(within(detail).getByRole("button", { name: "translation.sourceUpdate.plan" }));
    await user.click(screen.getByRole("button", { name: "translation.sourceUpdate.start" }));
    act(() => finishedListener?.({
      payload: {
        state: "refused",
        operation: null,
        acknowledgement_required: [],
        reason: "change_exceeds_budget",
        message: "Core English prose that must not be the UI copy.",
      },
    }));

    expect(await screen.findByTestId("source-update-outcome")).toHaveTextContent("translation.sourceUpdate.reason.change_exceeds_budget");
    expect(screen.queryByText("Core English prose that must not be the UI copy.")).toBeNull();
  });

  it("reviews a proposal, navigates its changes, and applies the exact edit", async () => {
    mocked.translationSourceProposal.mockResolvedValue({ status: "ok", data: proposal() });
    const onWorkspace = vi.fn();
    const onNavigate = vi.fn();
    const user = userEvent.setup();
    render(
      <TranslationSourceUpdatePanel bookPath="/library/english/manuscript.md" libraryPath="/library"
        workspace={workspace()} active disabled={false} onWorkspace={onWorkspace} onNavigate={onNavigate} />,
    );

    expect(await screen.findByTestId("source-proposal")).toBeInTheDocument();
    expect(screen.getByTestId("proposal-counts")).toHaveTextContent("translation.sourceUpdate.proposal.counts");
    await user.click(within(screen.getByTestId("proposal-change-change-1")).getByRole("button"));
    expect(onNavigate).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "translation.sourceUpdate.proposal.show" }));
    expect(onNavigate).toHaveBeenCalledWith(expect.objectContaining({ from: 0, to: 6 }), "chapter-1");

    await user.click(screen.getByTestId("proposal-apply"));
    await waitFor(() => expect(mocked.translationSourceApply).toHaveBeenCalledWith(
      "/library/english/manuscript.md",
      { edition_id: "edition-1", expected_revision: "revision-1", operation: "operation-1", edit: "edit-1" },
    ));
    expect(onWorkspace).toHaveBeenCalledWith(workspace());
  });

  it("dismisses a proposed edit locally without writing a resolution", async () => {
    mocked.translationSourceProposal.mockResolvedValue({ status: "ok", data: proposal() });
    const user = userEvent.setup();
    renderPanel();

    expect(await screen.findByTestId("source-proposal")).toBeInTheDocument();
    await user.click(screen.getByTestId("proposal-reject"));
    expect(screen.getByTestId("proposal-dismissed")).toHaveTextContent(
      "translation.sourceUpdate.proposal.dismissed",
    );
    expect(screen.queryByTestId("proposal-apply")).toBeNull();
    expect(screen.queryByTestId("proposal-advance")).toBeNull();
    expect(mocked.translationSourceResolve).not.toHaveBeenCalled();
  });

  it("records no-change-needed separately with a required rationale", async () => {
    mocked.translationSourceProposal.mockResolvedValue({ status: "ok", data: proposal() });
    const user = userEvent.setup();
    renderPanel();

    expect(await screen.findByTestId("source-proposal")).toBeInTheDocument();
    const noChange = screen.getByTestId("proposal-no-change");
    expect(noChange).toBeDisabled();
    await user.type(screen.getByRole("textbox", { name: "translation.sourceUpdate.proposal.manualRationale" }),
      "The source change is only a note.");
    expect(noChange).toBeEnabled();
    await user.click(noChange);
    await waitFor(() => expect(mocked.translationSourceResolve).toHaveBeenCalledWith(
      "/library/english/manuscript.md",
      {
        edition_id: "edition-1", expected_revision: "revision-1", chapter: "chapter-1",
        change: "change-1", kind: "no_change_needed", rationale: "The source change is only a note.",
      },
    ));
  });

  it("shows an uncertain target but never offers application", async () => {
    const uncertain = proposal();
    if (uncertain.changes[0].edit) {
      uncertain.changes[0].edit.target_state = "ambiguous";
      uncertain.changes[0].edit.navigation_start = null;
      uncertain.changes[0].edit.navigation_end = null;
    }
    mocked.translationSourceProposal.mockResolvedValue({ status: "ok", data: uncertain });
    renderPanel();

    expect(await screen.findByTestId("source-proposal")).toBeInTheDocument();
    expect(screen.getByTestId("proposal-target-problem")).toHaveTextContent("translation.sourceUpdate.targetState.ambiguous");
    expect(screen.queryByTestId("proposal-apply")).toBeNull();
  });

  it("advances coverage only through the proposal's explicit action", async () => {
    mocked.translationSourceProposal.mockResolvedValue({
      status: "ok", data: proposal({ resolved_count: 1, unresolved_count: 0, can_advance: true }),
    });
    const onWorkspace = vi.fn();
    const user = userEvent.setup();
    renderPanel(onWorkspace);

    expect(await screen.findByTestId("proposal-advance")).toBeInTheDocument();
    await user.click(screen.getByTestId("proposal-advance"));
    await waitFor(() => expect(mocked.translationSourceAdvance).toHaveBeenCalledWith(
      "/library/english/manuscript.md",
      { edition_id: "edition-1", expected_revision: "revision-1", chapter: "chapter-1" },
    ));
    expect(onWorkspace).toHaveBeenCalledWith(workspace());
  });

  it("retires a retained chapter through the explicit workspace transition", async () => {
    mocked.translationSourceRetire.mockResolvedValue({ status: "ok", data: workspace() });
    const onWorkspace = vi.fn();
    const user = userEvent.setup();
    renderPanel(onWorkspace);

    await screen.findByTestId("source-coverage-chapter-2");
    await user.click(screen.getByTestId("source-retire-chapter-2"));

    await waitFor(() => expect(mocked.translationSourceRetire).toHaveBeenCalledWith(
      "/library/english/manuscript.md",
      { edition_id: "edition-1", expected_revision: "revision-1", chapter: "chapter-2", retired: true },
    ));
    expect(onWorkspace).toHaveBeenCalledWith(workspace());
  });

  it("restores a retired chapter even when it is active again", async () => {
    const retired = coverage();
    retired.chapters[1].retired = true;
    retired.chapters[1].published = false;
    retired.chapters[1].can_retire = false;
    retired.chapters[1].can_restore = true;
    retired.retired_count = 1;
    mocked.translationSourceCoverage.mockResolvedValue({ status: "ok", data: retired });
    mocked.translationSourceRetire.mockResolvedValue({
      status: "ok",
      data: workspace({ chapters: [{ ...workspace().chapters[1], retired: false }] }),
    });
    const onWorkspace = vi.fn();
    const user = userEvent.setup();
    renderPanel(onWorkspace);

    await screen.findByTestId("source-coverage-chapter-2");
    await user.click(screen.getByTestId("source-restore-chapter-2"));
    await waitFor(() => expect(mocked.translationSourceRetire).toHaveBeenCalledWith(
      "/library/english/manuscript.md",
      { edition_id: "edition-1", expected_revision: "revision-1", chapter: "chapter-2", retired: false },
    ));
    expect(onWorkspace).toHaveBeenCalled();
  });
});
