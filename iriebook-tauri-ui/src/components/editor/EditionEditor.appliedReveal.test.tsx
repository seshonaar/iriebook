import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { EditorView } from "@codemirror/view";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  commands,
  type AssessmentView,
  type EditorWorkspace,
  type OverlaySpan,
} from "../../bindings";
import { EditionEditor } from "./EditionEditor";

const INITIAL_TEXT = "One quiet sentence.\n\nThe lantern burned low.\n\nA second lamp shone.\n\n";

type FindingFixture = { id: string; target: string; suggestion: string; rationale: string };

const FIRST: FindingFixture = {
  id: "first",
  target: "The lantern burned low.",
  suggestion: "The lantern guttered.",
  rationale: "First rationale.",
};

const SECOND: FindingFixture = {
  id: "second",
  target: "A second lamp shone.",
  suggestion: "A second lamp glowed.",
  rationale: "Second rationale.",
};

function workspace(text: string): EditorWorkspace {
  return {
    requires_reconnect: false,
    edition_id: "edition",
    checkpoint_id: "checkpoint",
    revision: "r1",
    saved_revision: "r1",
    dirty: false,
    review: null,
    source_matches_at_last_refresh: false,
    chapters: [{
      id: "c0", heading: "One", kind: "chapter", source: "Sursă", text, saved_text: text,
      saved: true, accepted: false, edited_since_acceptance: false, retained: false, retired: false,
      observed_source_differs: false, acceptances: [],
    }],
  };
}

function findingView(fixture: FindingFixture, text: string) {
  const start = text.indexOf(fixture.target);
  return {
    id: fixture.id, batch: 0, category: "phrasing", severity: "minor",
    rationale: fixture.rationale, suggestion: fixture.suggestion, applicability: "ready" as const,
    target: fixture.target, range_start: start, range_end: start + fixture.target.length,
    navigation_start: start, navigation_end: start + fixture.target.length,
    context_matches: true, snapshot_id: "snapshot-before",
  };
}

function assessment(findings: FindingFixture[], text: string): AssessmentView {
  return {
    chapter: "c0",
    operations: [],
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
      findings: findings.map(finding => findingView(finding, text)),
    },
    uninterpretable: null,
  };
}

function spansFor(findings: FindingFixture[], text: string, snapshot: string): OverlaySpan[] {
  return findings.flatMap(fixture => {
    const start = text.indexOf(fixture.target);
    if (start < 0) return [];
    return [{
      id: `finding:${fixture.id}`, side: "translation" as const, kind: "finding" as const,
      start, end: start + fixture.target.length, snapshot_id: snapshot,
      detail: fixture.rationale, suggested_text: fixture.suggestion, finding_id: fixture.id,
      knowledge_id: null, category: "phrasing", severity: "minor", target: fixture.target,
      applicability: "ready", source_term: null, preferred: null, change_id: null, action: null,
      target_state: null,
    }];
  });
}

function scene(findings: FindingFixture[], initialText = INITIAL_TEXT) {
  let textNow = initialText;
  let appliedCount = 0;
  vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
    status: "ok", data: { type: "opened", workspace: workspace(initialText) },
  });
  vi.mocked(commands.translationAssessmentView).mockResolvedValue({
    status: "ok", data: assessment(findings, initialText),
  });
  vi.mocked(commands.translationOverlays).mockImplementation(async (_book, _library, _chapter, _source, translationText) => ({
    status: "ok",
    data: {
      source_snapshot_id: "source",
      translation_snapshot_id: translationText === initialText ? "snapshot-before" : "snapshot-after",
      spans: spansFor(findings, translationText, translationText === initialText ? "snapshot-before" : "snapshot-after"),
    },
  }));
  vi.mocked(commands.translationAssessmentPreview).mockImplementation(async (_book, _chapter, _operation, findingId, currentText) => {
    const fixture = findings.find(candidate => candidate.id === findingId)!;
    const start = currentText.indexOf(fixture.target);
    return {
      status: "ok",
      data: {
        finding_id: findingId, report_operation: "operation-1", state: "ready", token: `token-${findingId}`,
        target: fixture.target, replacement: fixture.suggestion,
        range_start: start, range_end: start + fixture.target.length,
        navigation_start: start, navigation_end: start + fixture.target.length,
        context_matches: true, before: currentText.slice(0, start),
        after: currentText.slice(start + fixture.target.length), snapshot_id: "snapshot-before",
      },
    };
  });
  vi.mocked(commands.translationAssessmentApply).mockImplementation(async (_book, findingId, _token, _revision, currentText) => {
    const fixture = findings.find(candidate => candidate.id === findingId)!;
    textNow = currentText.replace(fixture.target, fixture.suggestion);
    appliedCount += 1;
    const saved = workspace(textNow);
    saved.revision = `r${appliedCount + 1}`;
    return {
      status: "ok",
      data: { finding_id: findingId, state: "applied", message: null, workspace: saved },
    };
  });
  return () => textNow;
}

async function translationRegion() {
  const translation = await screen.findByRole("region", { name: "editor.translation" });
  await waitFor(() => expect(within(translation).getByTestId("overlay-select-translation")).toBeInTheDocument());
  return translation;
}

function translationView(translation: HTMLElement) {
  const textbox = within(translation).getByRole("textbox", { name: "editor.translation" });
  return EditorView.findFromDOM(textbox)!;
}

async function applyFirstFinding(translation: HTMLElement) {
  fireEvent.change(within(translation).getByTestId("overlay-select-translation"), {
    target: { value: "finding:first" },
  });
  const bubble = await within(translation).findByTestId("correction-bubble");
  const apply = await within(bubble).findByRole("button", { name: "translation.assessment.apply" });
  await waitFor(() => expect(apply).toBeEnabled());
  fireEvent.click(apply);
}

function centeredSelectionDispatch(spec: unknown, from: number, to: number) {
  const transaction = spec as {
    effects?: unknown;
  } | undefined;
  const effects = Array.isArray(transaction?.effects)
    ? transaction.effects
    : transaction?.effects ? [transaction.effects] : [];
  return effects.some(item => {
    const target = (item as {
      value?: { y?: string; range?: { from?: number; to?: number } };
    })?.value;
    return target?.y === "center"
      && target.range?.from === from
      && target.range?.to === to;
  });
}

async function expectCenteredAppliedSelection(translation: HTMLElement) {
  const view = translationView(translation);
  const appliedText = INITIAL_TEXT.replace(FIRST.target, FIRST.suggestion);
  const start = appliedText.indexOf(FIRST.suggestion);
  const end = start + FIRST.suggestion.length;
  await waitFor(() => expect(view.state.sliceDoc()).toBe(appliedText));
  await waitFor(() => expect(view.state.selection.main.from).toBe(start));
  expect(view.state.selection.main.to).toBe(end);
  expect(within(translation).getByTestId("correction-applied-card")).toBeInTheDocument();
  // The center request must be dispatched after the applied card replaced the bubble.
  await waitFor(() => expect(vi.mocked(view.dispatch).mock.calls.some(call =>
    centeredSelectionDispatch(call[0], start, end),
  )).toBe(true));
}

describe("applied correction reveal", () => {
  beforeEach(() => {
    Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
    Range.prototype.getBoundingClientRect = () => new DOMRect();
    vi.clearAllMocks();
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("centers the applied replacement once the applied card is in place", async () => {
    scene([FIRST, SECOND]);
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await translationRegion();
    const view = translationView(translation);
    vi.spyOn(view, "dispatch");

    await applyFirstFinding(translation);
    await expectCenteredAppliedSelection(translation);
  });

  it("centers the applied replacement in fullscreen mode too", async () => {
    scene([FIRST, SECOND]);
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await translationRegion();
    const fullscreen = screen.getByRole("button", { name: "editor.enterFullscreen" });
    const dialog = fullscreen.closest("dialog")!;
    dialog.showModal = () => { dialog.open = true; };
    dialog.close = () => { dialog.open = false; };
    fireEvent.click(fullscreen);
    expect(screen.getByRole("dialog", { name: "editor.chapterView" })).toBeInTheDocument();
    const view = translationView(translation);
    vi.spyOn(view, "dispatch");

    await applyFirstFinding(translation);
    await expectCenteredAppliedSelection(translation);
  });
});
