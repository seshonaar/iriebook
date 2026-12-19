import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, events, type AssessmentView, type EditorWorkspace } from "../../bindings";
import { TranslationAssessmentPanel } from "./TranslationAssessmentPanel";

const finding = {
  id: "finding-ready",
  batch: 0,
  category: "voice",
  severity: "major",
  rationale: "The dry tone turned lyrical.",
  suggestion: "The lantern guttered.",
  applicability: "ready",
  target: "The lantern burned low.",
  range_start: 21,
  range_end: 44,
  navigation_start: 21,
  navigation_end: 44,
  context_matches: true,
  snapshot_id: "snapshot-current",
};

const ambiguous = {
  ...finding,
  id: "finding-ambiguous",
  applicability: "ambiguous",
  suggestion: null,
  range_start: null,
  range_end: null,
  navigation_start: null,
  navigation_end: null,
  context_matches: null,
};

const operation = {
  id: "operation-1",
  chapter: "chapter-1",
  attempt: 1,
  status: "completed",
  provider: "fake",
  model: "deterministic",
  created_at: "2026-01-01T00:00:00Z",
  updated_at: "2026-01-01T00:00:00Z",
  total_batches: 1,
  completed_batches: 1,
  failed_batches: [],
  rejected_batches: [],
  unknown_batches: [],
  acknowledged_batches: [],
};

function assessment(overrides: Partial<AssessmentView["report"]> = {}): AssessmentView {
  return {
    chapter: "chapter-1",
    operations: [operation],
    report: {
      operation: "operation-1",
      provider: "fake",
      model: "deterministic",
      created_at: "2026-01-01T00:00:00Z",
      coverage: "complete",
      missing_batches: [],
      output_limited_batches: [],
      rejected_finding_count: 0,
      verdict: "needs_attention",
      planned_batches: 1,
      stale: false,
      changed_facts: [],
      findings: [finding, ambiguous],
      ...overrides,
    },
    uninterpretable: null,
  };
}

function workspace(): EditorWorkspace {
  return {
    requires_reconnect: false,
    edition_id: "edition",
    checkpoint_id: "checkpoint",
    revision: "revision-2",
    saved_revision: "revision-2",
    dirty: false,
    source_matches_at_last_refresh: null,
    chapters: [{
      id: "chapter-1", heading: "One", kind: "chapter", source: "Sursă", text: "One quiet sentence.\n\nThe lantern guttered.\n\nThree.\n",
      saved_text: "One quiet sentence.\n\nThe lantern guttered.\n\nThree.\n", saved: true, accepted: false,
      edited_since_acceptance: false, retained: false, retired: false, observed_source_differs: false, acceptances: [],
    }],
    review: null,
  };
}

function renderPanel(onNavigate = vi.fn(), onWorkspace = vi.fn(), dismissed = new Set<string>()) {
  return render(<TranslationAssessmentPanel bookPath="/library/edition/manuscript.md" libraryPath="/library"
    chapterId="chapter-1" currentText={"One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n"}
    revision="revision-1" disabled={false} onNavigate={onNavigate} onNavigateLine={vi.fn()} onWorkspace={onWorkspace}
    dismissed={dismissed} onDismiss={vi.fn()} onRestoreDismissed={vi.fn()} />);
}

describe("assessment panel", () => {
  it("shows review progress as each completed batch is reported", async () => {
    const planned = { ...operation, id: "new-review", status: "planned", completed_batches: 0, total_batches: 3 };
    vi.mocked(commands.translationAssessmentStart).mockResolvedValueOnce({
      status: "ok", data: {
        state: "planned", operation: planned, message: null, reason: null, source_passages: null,
        translation_passages: null, alignment_location: null,
      },
    });
    const listeners = vi.mocked(events.translationAssessmentProgressEvent.listen);
    renderPanel();
    fireEvent.click(screen.getByRole("button", { name: "translation.assessment.start" }));
    const progress = await screen.findByRole("progressbar", { name: "translation.assessment.progressLabel" });
    await waitFor(() => expect(progress).toHaveAttribute("max", "3"));
    expect(progress).toHaveAttribute("value", "0");
    act(() => listeners.mock.lastCall![0]({
      event: "translation-assessment-progress-event", id: 0,
      payload: { ...planned, status: "running", completed_batches: 1 },
    }));
    expect(progress).toHaveAttribute("value", "1");
  });

  beforeEach(() => {
    vi.mocked(commands.translationAssessmentView).mockResolvedValue({ status: "ok", data: assessment() });
    vi.mocked(commands.translationAssessmentPreview).mockReset();
    vi.mocked(commands.translationAssessmentApply).mockReset();
  });

  it("explains an output-limited review without implying any batch passed", async () => {
    vi.mocked(commands.translationAssessmentView).mockResolvedValueOnce({
      status: "ok", data: assessment({
        coverage: "partial", missing_batches: [0], output_limited_batches: [0], verdict: null, findings: [],
      }),
    });
    renderPanel();
    expect(await screen.findByText("translation.assessment.outputLimited")).toBeInTheDocument();
    expect(screen.getByText("translation.assessment.reviewedBatches")).toBeInTheDocument();
    expect(screen.getByText("translation.assessment.noVerifiedFindings")).toBeInTheDocument();
    expect(screen.queryByText("translation.assessment.noFindings")).not.toBeInTheDocument();
  });

  it("shows verified findings and explains the omissions in a partial batch", async () => {
    vi.mocked(commands.translationAssessmentView).mockResolvedValueOnce({
      status: "ok", data: assessment({ coverage: "partial", missing_batches: [0], rejected_finding_count: 2, verdict: null }),
    });
    renderPanel();
    expect(await screen.findByText("translation.assessment.rejectedFindings")).toBeInTheDocument();
    expect(screen.getByTestId("assessment-finding-finding-ready")).toBeVisible();
    expect(screen.queryByText("translation.assessment.noVerifiedFindings")).not.toBeInTheDocument();
  });

  it("renders the report, the gate states, and only a ready finding gets a preview", async () => {
    const onNavigate = vi.fn();
    renderPanel(onNavigate);
    const ready = await screen.findByTestId("assessment-finding-finding-ready");
    const ambiguousRow = screen.getByTestId("assessment-finding-finding-ambiguous");
    expect(screen.getByTestId("assessment-verdict")).toHaveTextContent("translation.assessment.verdict.needs_attention");
    expect(ready).toHaveAttribute("data-applicability", "ready");
    expect(ready).toHaveAttribute("data-apply-state", "idle");
    expect(ambiguousRow).toHaveAttribute("data-applicability", "ambiguous");
    expect(within(ready).getByText("translation.assessment.preview")).toBeInTheDocument();
    expect(within(ambiguousRow).queryByText("translation.assessment.preview")).not.toBeInTheDocument();
    expect(screen.getByTestId("assessment-finding-finding-ready-apply-state")).toHaveTextContent("");

    fireEvent.click(within(ready).getByText("translation.assessment.navigate"));
    expect(onNavigate).toHaveBeenCalledWith({ from: 21, to: 44, label: "The lantern burned low." }, "finding-ready");
  });

  it("previews an opaque token, applies through the returned workspace, records applied and offers the next item", async () => {
    vi.mocked(commands.translationAssessmentPreview).mockResolvedValue({
      status: "ok",
      data: { finding_id: finding.id, report_operation: "operation-1", state: "ready", token: "opaque-token", target: finding.target,
        replacement: finding.suggestion, range_start: 21, range_end: 44, navigation_start: 21, navigation_end: 44,
        context_matches: true, before: "The ", after: "\n\nThree.", snapshot_id: "snapshot-current" },
    });
    const saved = workspace();
    vi.mocked(commands.translationAssessmentApply).mockResolvedValue({
      status: "ok", data: { finding_id: finding.id, state: "applied", message: null, workspace: saved },
    });
    const onWorkspace = vi.fn();
    const onApplied = vi.fn();
    const onUndo = vi.fn();
    const onNextFinding = vi.fn();
    const host = document.createElement("div");
    document.body.appendChild(host);
    try {
      render(<TranslationAssessmentPanel bookPath="/library/edition/manuscript.md" libraryPath="/library"
        chapterId="chapter-1" currentText={"One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n"}
        revision="revision-1" disabled={false} onNavigate={vi.fn()} onNavigateLine={vi.fn()}
        onWorkspace={onWorkspace} onApplied={onApplied} onUndo={onUndo}
        onNextFinding={onNextFinding} previewHost={host}
        dismissed={new Set()} onDismiss={vi.fn()} onRestoreDismissed={vi.fn()} />);
      const row = await screen.findByTestId("assessment-finding-finding-ready");
      fireEvent.click(within(row).getByText("translation.assessment.preview"));
      await screen.findByTestId("assessment-preview-finding-ready");
      fireEvent.click(screen.getByText("translation.assessment.apply"));

      await waitFor(() => expect(row).toHaveAttribute("data-apply-state", "applied"));
      expect(onApplied).toHaveBeenCalledWith("finding-ready", { from: 21, to: 42, label: "The lantern burned low." });
      expect(screen.getByTestId("assessment-finding-finding-ready-apply-state")).toHaveTextContent("translation.assessment.applyState.applied");
      expect(commands.translationAssessmentApply).toHaveBeenCalledWith(
        "/library/edition/manuscript.md",
        "finding-ready",
        "opaque-token",
        "revision-1",
        "One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n",
      );
      expect(onWorkspace).toHaveBeenCalledWith(saved, false);
      expect(within(host).getByTestId("correction-applied-card"))
        .toHaveTextContent("translation.assessment.applyState.applied");
      expect(within(host).getByRole("button", { name: "translation.assessment.nextFinding" })).toBeVisible();
      fireEvent.click(within(host).getByRole("button", { name: "translation.assessment.undoCorrection" }));
      expect(onUndo).toHaveBeenCalledTimes(1);
      expect(within(host).queryByTestId("correction-applied-card")).not.toBeInTheDocument();
      await waitFor(() => expect(commands.translationAssessmentView).toHaveBeenLastCalledWith(
        "/library/edition/manuscript.md", "/library", "chapter-1",
        "One quiet sentence.\n\nThe lantern guttered.\n\nThree.\n",
      ));
    } finally {
      host.remove();
    }
  });

  it("keeps the confirmation while text arrives, hides Next finding when none remain, and clears on later edits", async () => {
    vi.mocked(commands.translationAssessmentView).mockResolvedValue({ status: "ok", data: assessment({ findings: [finding] }) });
    vi.mocked(commands.translationAssessmentPreview).mockResolvedValue({
      status: "ok",
      data: { finding_id: finding.id, report_operation: "operation-1", state: "ready", token: "opaque-token", target: finding.target,
        replacement: finding.suggestion, range_start: 21, range_end: 44, navigation_start: 21, navigation_end: 44,
        context_matches: true, before: "The ", after: "\n\nThree.", snapshot_id: "snapshot-current" },
    });
    vi.mocked(commands.translationAssessmentApply).mockResolvedValue({
      status: "ok", data: { finding_id: finding.id, state: "applied", message: null, workspace: workspace() },
    });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const props = {
      bookPath: "/library/edition/manuscript.md", libraryPath: "/library", chapterId: "chapter-1",
      revision: "revision-1", disabled: false, onNavigate: vi.fn(), onNavigateLine: vi.fn(),
      onWorkspace: vi.fn(), onUndo: vi.fn(), onNextFinding: vi.fn(), dismissed: new Set<string>(),
      onDismiss: vi.fn(), onRestoreDismissed: vi.fn(), previewHost: host,
    };
    try {
      const rendered = render(<TranslationAssessmentPanel {...props}
        currentText={"One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n"} />);
      const row = await screen.findByTestId("assessment-finding-finding-ready");
      fireEvent.click(within(row).getByText("translation.assessment.preview"));
      await screen.findByTestId("assessment-preview-finding-ready");
      fireEvent.click(screen.getByText("translation.assessment.apply"));
      expect(await within(host).findByTestId("correction-applied-card"))
        .toHaveTextContent("translation.assessment.applyState.applied");
      expect(within(host).queryByRole("button", { name: "translation.assessment.nextFinding" })).not.toBeInTheDocument();

      rendered.rerender(<TranslationAssessmentPanel {...props}
        currentText={"One quiet sentence.\n\nThe lantern guttered. Edited.\n\nThree.\n"} />);
      expect(within(host).queryByTestId("correction-applied-card")).not.toBeInTheDocument();
    } finally {
      host.remove();
    }
  });

  it("drops a preview when the text changes so apply always matches what is on screen", async () => {
    vi.mocked(commands.translationAssessmentPreview).mockResolvedValue({
      status: "ok",
      data: { finding_id: finding.id, report_operation: "operation-1", state: "ready", token: "opaque-token", target: finding.target,
        replacement: finding.suggestion, range_start: 21, range_end: 44, navigation_start: 21, navigation_end: 44,
        context_matches: true, before: "The ", after: "\n\nThree.", snapshot_id: "snapshot-current" },
    });
    const rendered = render(<TranslationAssessmentPanel bookPath="/library/edition/manuscript.md" libraryPath="/library"
      chapterId="chapter-1" currentText={"One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n"}
      revision="revision-1" disabled={false} onNavigate={vi.fn()} onNavigateLine={vi.fn()} onWorkspace={vi.fn()}
      dismissed={new Set()} onDismiss={vi.fn()} onRestoreDismissed={vi.fn()} />);
    const row = await screen.findByTestId("assessment-finding-finding-ready");
    fireEvent.click(within(row).getByText("translation.assessment.preview"));
    await screen.findByTestId("assessment-preview-finding-ready");

    rendered.rerender(<TranslationAssessmentPanel bookPath="/library/edition/manuscript.md" libraryPath="/library"
      chapterId="chapter-1" currentText={"One quiet sentence.\n\nThe lantern burned low. Pasted elsewhere.\n\nThree.\n"}
      revision="revision-1" disabled={false} onNavigate={vi.fn()} onNavigateLine={vi.fn()} onWorkspace={vi.fn()}
      dismissed={new Set()} onDismiss={vi.fn()} onRestoreDismissed={vi.fn()} />);

    expect(screen.queryByTestId("assessment-preview-finding-ready")).not.toBeInTheDocument();
    expect(screen.queryByText("translation.assessment.apply")).not.toBeInTheDocument();
    expect(commands.translationAssessmentApply).not.toHaveBeenCalled();
  });

  it("records a stale preview as a no-op without a workspace", async () => {
    vi.mocked(commands.translationAssessmentPreview).mockResolvedValue({
      status: "ok",
      data: { finding_id: finding.id, report_operation: "operation-1", state: "ready", token: "opaque-token", target: finding.target,
        replacement: finding.suggestion, range_start: 21, range_end: 44, navigation_start: 21, navigation_end: 44,
        context_matches: true, before: "The ", after: "\n\nThree.", snapshot_id: "snapshot-current" },
    });
    vi.mocked(commands.translationAssessmentApply).mockResolvedValue({
      status: "ok", data: { finding_id: finding.id, state: "stale", message: null, workspace: null },
    });
    const onWorkspace = vi.fn();
    renderPanel(vi.fn(), onWorkspace);
    const row = await screen.findByTestId("assessment-finding-finding-ready");
    fireEvent.click(within(row).getByText("translation.assessment.preview"));
    await screen.findByTestId("assessment-preview-finding-ready");
    fireEvent.click(screen.getByText("translation.assessment.apply"));

    await waitFor(() => expect(row).toHaveAttribute("data-apply-state", "stale"));
    expect(screen.getByTestId("assessment-finding-finding-ready-apply-state")).toHaveTextContent("translation.assessment.applyState.stale");
    expect(onWorkspace).not.toHaveBeenCalled();
  });

  it("dismisses a finding without applying its suggestion", async () => {
    const onDismiss = vi.fn();
    render(<TranslationAssessmentPanel bookPath="/library/edition/manuscript.md" libraryPath="/library"
      chapterId="chapter-1" currentText={"One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n"}
      revision="revision-1" disabled={false} onNavigate={vi.fn()} onNavigateLine={vi.fn()} onWorkspace={vi.fn()}
      dismissed={new Set()} onDismiss={onDismiss} onRestoreDismissed={vi.fn()} />);
    const row = await screen.findByTestId("assessment-finding-finding-ready");
    fireEvent.click(within(row).getByText("translation.assessment.dismiss"));
    expect(onDismiss).toHaveBeenCalledWith(finding.id);
    expect(commands.translationAssessmentApply).not.toHaveBeenCalled();
  });

  it("keeps a dismissed finding out of the queue and restores the skipped ones on request", async () => {
    const onRestore = vi.fn();
    render(<TranslationAssessmentPanel bookPath="/library/edition/manuscript.md" libraryPath="/library"
      chapterId="chapter-1" currentText={"One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n"}
      revision="revision-1" disabled={false} onNavigate={vi.fn()} onNavigateLine={vi.fn()} onWorkspace={vi.fn()}
      dismissed={new Set([finding.id])} onDismiss={vi.fn()} onRestoreDismissed={onRestore} />);
    expect(await screen.findByTestId("assessment-finding-finding-ambiguous")).toBeVisible();
    expect(screen.queryByTestId("assessment-finding-finding-ready")).not.toBeInTheDocument();
    const skipped = screen.getByTestId("assessment-dismissed");
    expect(skipped).toHaveTextContent("translation.assessment.dismissed");
    fireEvent.click(within(skipped).getByText("translation.assessment.restoreDismissed"));
    expect(onRestore).toHaveBeenCalledTimes(1);
  });

  it("never opens a correction bubble for a finding its parent already dismissed", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    try {
      render(<TranslationAssessmentPanel bookPath="/library/edition/manuscript.md" libraryPath="/library"
        chapterId="chapter-1" currentText={"One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n"}
        revision="revision-1" disabled={false} onNavigate={vi.fn()} onNavigateLine={vi.fn()} onWorkspace={vi.fn()}
        dismissed={new Set([finding.id])} onDismiss={vi.fn()} onRestoreDismissed={vi.fn()}
        toolbar={{ previewHost: host, findingId: finding.id }} />);
      await screen.findByTestId("assessment-finding-finding-ambiguous");
      expect(host.querySelector("[data-testid='correction-bubble']")).toBeNull();
      expect(commands.translationAssessmentPreview).not.toHaveBeenCalled();
    } finally {
      host.remove();
    }
  });

  it("shows the outdated banner with the facts that moved", async () => {
    vi.mocked(commands.translationAssessmentView).mockResolvedValue({
      status: "ok",
      data: assessment({ stale: true, changed_facts: ["translation", "knowledge"] }),
    });
    renderPanel();
    const banner = await screen.findByTestId("assessment-outdated");
    expect(banner).toHaveTextContent("translation.assessment.outdated");
    expect(banner).toHaveTextContent("translation.assessment.changed.translation, translation.assessment.changed.knowledge");
  });

  it("never renders findings when the gate refuses the report", async () => {
    vi.mocked(commands.translationAssessmentView).mockResolvedValue({
      status: "ok",
      data: { ...assessment(), report: null, uninterpretable: "anchor_unverifiable" },
    });
    renderPanel();
    expect(await screen.findByTestId("assessment-uninterpretable")).toHaveTextContent("translation.assessment.uninterpretable.anchor_unverifiable");
    expect(screen.queryByTestId("assessment-finding-finding-ready")).not.toBeInTheDocument();
  });
});
