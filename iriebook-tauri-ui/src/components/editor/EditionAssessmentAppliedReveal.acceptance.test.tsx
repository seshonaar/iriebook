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

/**
 * Acceptance for centered applied-correction reveal (production 2a36752,
 * contract docs/translation-assessment-review.md bf89982). Drives the real
 * EditionEditor and CodeMirror views against command fixtures with synthetic
 * findings, pinning full-range centered reveal after the applied card replaces
 * the bubble (normal and fullscreen), nearest navigation for other targets,
 * and the applied card's Undo/Next behavior.
 */

const INITIAL_TEXT = "Mara opened the shutter.\n\nThe brass kettle sang softly.\n\nRain tapped the roof.\n\nA rooster answered.\n";

type FindingFixture = { id: string; target: string; suggestion: string; rationale: string };

const FIRST: FindingFixture = {
  id: "first",
  target: "The brass kettle sang softly.",
  suggestion: "The copper kettle hummed.",
  rationale: "Use the simpler verb.",
};

const SECOND: FindingFixture = {
  id: "second",
  target: "Rain tapped the roof.",
  suggestion: "Rain drummed on the tiles.",
  rationale: "Sharpen the sound.",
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

async function applyFinding(translation: HTMLElement, id: string) {
  fireEvent.change(within(translation).getByTestId("overlay-select-translation"), {
    target: { value: `finding:${id}` },
  });
  const bubble = await within(translation).findByTestId("correction-bubble");
  const apply = await within(bubble).findByRole("button", { name: "translation.assessment.apply" });
  await waitFor(() => expect(apply).toBeEnabled());
  fireEvent.click(apply);
}

interface DispatchObservation {
  spec: unknown;
  hasAppliedCard: boolean;
  hasCorrectionBubble: boolean;
}

function effectValues(spec: unknown): unknown[] {
  const effects = (spec as { effects?: unknown } | undefined)?.effects;
  if (Array.isArray(effects)) return effects;
  return effects ? [effects] : [];
}

/** Extract the range of a centered scrollIntoView request, if present. */
function centeredRange(spec: unknown): { from: number; to: number } | null {
  for (const item of effectValues(spec)) {
    const target = (item as { value?: { y?: string; range?: { from?: number; to?: number } } } | undefined)?.value;
    if (target?.y === "center"
      && typeof target.range?.from === "number"
      && typeof target.range?.to === "number") {
      return { from: target.range.from, to: target.range.to };
    }
  }
  return null;
}

function trackDispatches(view: EditorView, translation: HTMLElement) {
  const original = view.dispatch.bind(view);
  const observations: DispatchObservation[] = [];
  const spy = vi.spyOn(view, "dispatch").mockImplementation((( ...args: unknown[]) => {
    observations.push({
      spec: args[0],
      hasAppliedCard: !!within(translation).queryByTestId("correction-applied-card"),
      hasCorrectionBubble: !!within(translation).queryByTestId("correction-bubble"),
    });
    return (original as unknown as (...callArgs: unknown[]) => unknown)(...args);
  }) as EditorView["dispatch"]);
  return { observations, restore: () => spy.mockRestore() };
}

async function expectCenteredAppliedReveal(
  translation: HTMLElement,
  view: EditorView,
  observations: DispatchObservation[],
  appliedText: string,
  suggestion: string,
) {
  const start = appliedText.indexOf(suggestion);
  const end = start + suggestion.length;
  await waitFor(() => expect(view.state.sliceDoc()).toBe(appliedText));
  await waitFor(() => expect(view.state.selection.main.from).toBe(start));
  expect(view.state.selection.main.to).toBe(end);
  expect(view.state.sliceDoc(view.state.selection.main.from, view.state.selection.main.to))
    .toBe(suggestion);
  expect(within(translation).getByRole("textbox", { name: "editor.translation" })).toHaveFocus();
  const card = await within(translation).findByTestId("correction-applied-card");
  expect(card).toHaveTextContent("translation.assessment.applyState.applied");
  await waitFor(() => expect(observations.some(observation => {
    const range = centeredRange(observation.spec);
    return range?.from === start && range.to === end
      && observation.hasAppliedCard && !observation.hasCorrectionBubble;
  })).toBe(true));
  expect(within(translation).queryByTestId("correction-bubble")).not.toBeInTheDocument();
  expect(card).toBeVisible();
}

describe("centered applied correction reveal acceptance", () => {
  beforeEach(() => {
    // JSDOM has no layout; CodeMirror reveals still dispatch their scroll effects.
    Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
    Range.prototype.getBoundingClientRect = () => new DOMRect();
    vi.clearAllMocks();
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("centers the full applied replacement after the confirmation card replaces the bubble", async () => {
    scene([FIRST, SECOND]);
    const appliedText = INITIAL_TEXT.replace(FIRST.target, FIRST.suggestion);
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await translationRegion();
    const view = translationView(translation);
    const tracker = trackDispatches(view, translation);
    try {
      await applyFinding(translation, FIRST.id);
      await expectCenteredAppliedReveal(translation, view, tracker.observations, appliedText, FIRST.suggestion);
      const card = within(translation).getByTestId("correction-applied-card");
      expect(within(card).getByRole("button", { name: "translation.assessment.undoCorrection" })).toBeVisible();
      expect(within(card).getByRole("button", { name: "translation.assessment.nextFinding" })).toBeVisible();
    } finally {
      tracker.restore();
    }
  });

  it("centers the full applied replacement after the confirmation card replaces the bubble in fullscreen", async () => {
    scene([FIRST, SECOND]);
    const appliedText = INITIAL_TEXT.replace(FIRST.target, FIRST.suggestion);
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await translationRegion();
    const fullscreen = screen.getByRole("button", { name: "editor.enterFullscreen" });
    const dialog = fullscreen.closest("dialog")!;
    dialog.showModal = () => { dialog.open = true; };
    dialog.close = () => { dialog.open = false; };
    fireEvent.click(fullscreen);
    expect(screen.getByRole("dialog", { name: "editor.chapterView" })).toBeInTheDocument();
    const view = translationView(translation);
    const tracker = trackDispatches(view, translation);
    try {
      await applyFinding(translation, FIRST.id);
      await expectCenteredAppliedReveal(translation, view, tracker.observations, appliedText, FIRST.suggestion);
    } finally {
      tracker.restore();
    }
  });

  it("keeps nearest navigation for another finding when Next finding moves on", async () => {
    scene([FIRST, SECOND]);
    const appliedText = INITIAL_TEXT.replace(FIRST.target, FIRST.suggestion);
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await translationRegion();
    const view = translationView(translation);
    const tracker = trackDispatches(view, translation);
    try {
      await applyFinding(translation, FIRST.id);
      await waitFor(() => expect(view.state.sliceDoc()).toBe(appliedText));
      const card = await within(translation).findByTestId("correction-applied-card");
      fireEvent.click(within(card).getByRole("button", { name: "translation.assessment.nextFinding" }));

      const secondStart = appliedText.indexOf(SECOND.target);
      const secondEnd = secondStart + SECOND.target.length;
      await waitFor(() => expect(view.state.selection.main.from).toBe(secondStart));
      expect(view.state.selection.main.to).toBe(secondEnd);
      await waitFor(() => expect(within(translation).getByTestId("overlay-select-translation"))
        .toHaveValue("finding:second"));
      expect(await within(translation).findByTestId("correction-bubble")).toBeVisible();
      expect(within(translation).queryByTestId("correction-applied-card")).not.toBeInTheDocument();

      const nearest = tracker.observations.find(observation => {
        const spec = observation.spec as {
          scrollIntoView?: unknown;
          selection?: { anchor?: number; head?: number };
        } | undefined;
        return spec?.scrollIntoView === true
          && spec.selection?.anchor === secondStart
          && spec.selection?.head === secondEnd;
      });
      expect(nearest).toBeTruthy();
      expect(centeredRange(nearest!.spec)).toBeNull();
    } finally {
      tracker.restore();
    }
  });

  it("keeps Undo correction and the single-finding card behavior intact", async () => {
    scene([FIRST]);
    const appliedText = INITIAL_TEXT.replace(FIRST.target, FIRST.suggestion);
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await translationRegion();
    const view = translationView(translation);

    await applyFinding(translation, FIRST.id);
    await waitFor(() => expect(view.state.sliceDoc()).toBe(appliedText));
    const card = await within(translation).findByTestId("correction-applied-card");
    expect(within(card).getByRole("button", { name: "translation.assessment.undoCorrection" })).toBeVisible();
    expect(within(card).queryByRole("button", { name: "translation.assessment.nextFinding" }))
      .not.toBeInTheDocument();

    fireEvent.click(within(card).getByRole("button", { name: "translation.assessment.undoCorrection" }));
    await waitFor(() => expect(view.state.sliceDoc()).toBe(INITIAL_TEXT));
    expect(within(translation).queryByTestId("correction-applied-card")).not.toBeInTheDocument();
    expect(commands.translationAssessmentApply).toHaveBeenCalledTimes(1);

    fireEvent.click(within(translation).getByRole("button", { name: "editor.redo" }));
    await waitFor(() => expect(view.state.sliceDoc()).toBe(appliedText));
    expect(within(translation).queryByTestId("correction-applied-card")).not.toBeInTheDocument();
  });
});
