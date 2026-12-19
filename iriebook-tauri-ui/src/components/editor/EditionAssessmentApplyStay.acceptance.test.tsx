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
 * Acceptance for `cda05dc` (stay on the applied correction before moving on),
 * contract docs/translation-assessment-review.md (`f12f671`). Presentation-only:
 * the real EditionEditor + CodeMirror widgets run against command fixtures, pinning
 * selection/focus/card behavior and the explicit cyclic Next finding action.
 */

const INITIAL_TEXT = "One quiet sentence.\n\nThe lantern burned low.\n\nA second lamp shone.\n\nThree.\n";

type FindingFixture = {
  id: string;
  target: string;
  suggestion: string;
  rationale: string;
};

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

const THIRD: FindingFixture = {
  id: "third",
  target: "Three.",
  suggestion: "Third.",
  rationale: "Third rationale.",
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
    rationale: fixture.rationale, suggestion: fixture.suggestion, applicability: "ready",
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

async function chooseFinding(translation: HTMLElement, id: string) {
  fireEvent.change(within(translation).getByTestId("overlay-select-translation"), {
    target: { value: `finding:${id}` },
  });
  const bubble = await within(translation).findByTestId("correction-bubble");
  return bubble;
}

async function applyInBubble(translation: HTMLElement, id: string) {
  const bubble = await chooseFinding(translation, id);
  const apply = await within(bubble).findByRole("button", { name: "translation.assessment.apply" });
  await waitFor(() => expect(apply).toBeEnabled());
  fireEvent.click(apply);
}

describe("assessment apply stay acceptance", () => {
  beforeEach(() => {
    // jsdom does not provide the geometry CodeMirror uses to reveal a selection.
    Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
    Range.prototype.getBoundingClientRect = () => new DOMRect();
    vi.clearAllMocks();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("stays on the exact applied replacement with focus, scroll request, and one primary onward card", async () => {
    scene([FIRST, SECOND]);
    const appliedText = INITIAL_TEXT.replace(FIRST.target, FIRST.suggestion);
    const firstStart = INITIAL_TEXT.indexOf(FIRST.target);
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await translationRegion();
    const view = translationView(translation);
    const dispatchSpy = vi.spyOn(view, "dispatch");
    try {
      await applyInBubble(translation, FIRST.id);
      await waitFor(() => expect(view.state.sliceDoc()).toBe(appliedText));
      await waitFor(() => expect(view.state.selection.main.from).toBe(firstStart));
      expect(view.state.selection.main.to).toBe(firstStart + FIRST.suggestion.length);
      expect(view.state.sliceDoc(view.state.selection.main.from, view.state.selection.main.to))
        .toBe(FIRST.suggestion);
      expect(within(translation).getByRole("textbox", { name: "editor.translation" })).toHaveFocus();
      expect(dispatchSpy.mock.calls.some(call => {
        const spec = call[0] as {
          scrollIntoView?: boolean;
          selection?: { anchor?: number; head?: number };
        } | undefined;
        return spec?.scrollIntoView === true
          && spec.selection?.anchor === firstStart
          && spec.selection?.head === firstStart + FIRST.suggestion.length;
      })).toBe(true);

      expect(within(translation).queryByTestId("correction-bubble")).not.toBeInTheDocument();
      expect(within(translation).getByTestId("overlay-select-translation")).toHaveValue("");
      expect(commands.translationAssessmentApply).toHaveBeenCalledExactlyOnceWith(
        "/library/edition/manuscript.md", FIRST.id, "token-first", "r1", INITIAL_TEXT,
      );

      const card = await within(translation).findByTestId("correction-applied-card");
      expect(card).toHaveTextContent("translation.assessment.applyState.applied");
      const undo = within(card).getByRole("button", { name: "translation.assessment.undoCorrection" });
      const next = within(card).getByRole("button", { name: "translation.assessment.nextFinding" });
      expect(undo).toBeVisible();
      expect(undo).not.toHaveClass("bg-primary");
      expect(next).toBeVisible();
      expect(next).toHaveClass("bg-primary");
    } finally {
      dispatchSpy.mockRestore();
    }
  });

  it("moves to the next remaining finding explicitly with fresh offsets, skipping a dismissed finding", async () => {
    scene([FIRST, SECOND, THIRD]);
    const appliedText = INITIAL_TEXT.replace(FIRST.target, FIRST.suggestion);
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await translationRegion();

    const secondBubble = await chooseFinding(translation, SECOND.id);
    expect(secondBubble).toHaveTextContent("Second rationale.");
    fireEvent.click(within(secondBubble).getByRole("button", { name: /translation.assessment.dismissFinding/ }));
    await waitFor(() => expect(within(translation).getByTestId("overlay-select-translation"))
      .toHaveValue("finding:third"));
    expect(await within(translation).findByTestId("correction-bubble")).toHaveTextContent("Third rationale.");
    expect(within(translation).queryByTestId("correction-applied-card")).not.toBeInTheDocument();

    await applyInBubble(translation, FIRST.id);
    const view = translationView(translation);
    await waitFor(() => expect(view.state.sliceDoc()).toBe(appliedText));
    const card = await within(translation).findByTestId("correction-applied-card");
    const next = within(card).getByRole("button", { name: "translation.assessment.nextFinding" });
    fireEvent.click(next);

    const thirdStart = appliedText.indexOf(THIRD.target);
    await waitFor(() => expect(within(translation).getByTestId("overlay-select-translation"))
      .toHaveValue("finding:third"));
    expect(view.state.selection.main.from).toBe(thirdStart);
    expect(view.state.selection.main.to).toBe(thirdStart + THIRD.target.length);
    expect(await within(translation).findByTestId("correction-bubble")).toHaveTextContent("Third rationale.");
    expect(within(translation).queryByTestId("correction-applied-card")).not.toBeInTheDocument();
  });

  it("wraps Next finding cyclically from the last finding back to the first remaining one", async () => {
    scene([FIRST, SECOND]);
    const appliedText = INITIAL_TEXT.replace(SECOND.target, SECOND.suggestion);
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await translationRegion();

    await applyInBubble(translation, SECOND.id);
    const view = translationView(translation);
    await waitFor(() => expect(view.state.sliceDoc()).toBe(appliedText));
    const card = await within(translation).findByTestId("correction-applied-card");
    expect(within(card).getByRole("button", { name: "translation.assessment.nextFinding" })).toBeVisible();

    fireEvent.click(within(card).getByRole("button", { name: "translation.assessment.nextFinding" }));
    const firstStart = appliedText.indexOf(FIRST.target);
    await waitFor(() => expect(within(translation).getByTestId("overlay-select-translation"))
      .toHaveValue("finding:first"));
    expect(view.state.selection.main.from).toBe(firstStart);
    expect(view.state.selection.main.to).toBe(firstStart + FIRST.target.length);
    expect(await within(translation).findByTestId("correction-bubble")).toHaveTextContent("First rationale.");
    expect(within(translation).queryByTestId("correction-applied-card")).not.toBeInTheDocument();
  });

  it("undoes the applied correction through the editor history and removes the card", async () => {
    scene([FIRST, SECOND]);
    const appliedText = INITIAL_TEXT.replace(FIRST.target, FIRST.suggestion);
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await translationRegion();

    await applyInBubble(translation, FIRST.id);
    const view = translationView(translation);
    await waitFor(() => expect(view.state.sliceDoc()).toBe(appliedText));
    const card = await within(translation).findByTestId("correction-applied-card");
    fireEvent.click(within(card).getByRole("button", { name: "translation.assessment.undoCorrection" }));

    await waitFor(() => expect(view.state.sliceDoc()).toBe(INITIAL_TEXT));
    expect(within(translation).queryByTestId("correction-applied-card")).not.toBeInTheDocument();
    expect(commands.translationAssessmentApply).toHaveBeenCalledTimes(1);

    // The undo came from the editor's own history, so redo restores the applied replacement.
    fireEvent.click(within(translation).getByRole("button", { name: "editor.redo" }));
    await waitFor(() => expect(view.state.sliceDoc()).toBe(appliedText));
    expect(within(translation).queryByTestId("correction-applied-card")).not.toBeInTheDocument();
  });

  it("clears the card when the applied text is edited", async () => {
    scene([FIRST, SECOND]);
    const appliedText = INITIAL_TEXT.replace(FIRST.target, FIRST.suggestion);
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await translationRegion();

    await applyInBubble(translation, FIRST.id);
    const view = translationView(translation);
    await waitFor(() => expect(view.state.sliceDoc()).toBe(appliedText));
    const card = await within(translation).findByTestId("correction-applied-card");
    expect(card).toHaveTextContent("translation.assessment.applyState.applied");

    view.dispatch({ changes: { from: view.state.doc.length, insert: "Edited." } });
    await waitFor(() => expect(view.state.sliceDoc()).toBe(`${appliedText}Edited.`));
    await waitFor(() => expect(within(translation).queryByTestId("correction-applied-card"))
      .not.toBeInTheDocument());
  });

  it("clears the card when another finding is chosen", async () => {
    scene([FIRST, SECOND]);
    const appliedText = INITIAL_TEXT.replace(FIRST.target, FIRST.suggestion);
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await translationRegion();

    await applyInBubble(translation, FIRST.id);
    const view = translationView(translation);
    const firstStart = INITIAL_TEXT.indexOf(FIRST.target);
    await waitFor(() => expect(view.state.sliceDoc()).toBe(appliedText));
    await waitFor(() => expect(view.state.selection.main.from).toBe(firstStart));
    await within(translation).findByTestId("correction-applied-card");

    const secondStart = appliedText.indexOf(SECOND.target);
    const bubble = await chooseFinding(translation, SECOND.id);
    await waitFor(() => expect(within(translation).queryByTestId("correction-applied-card"))
      .not.toBeInTheDocument());
    expect(await within(bubble).findByText("Second rationale.")).toBeVisible();
    await waitFor(() => expect(view.state.selection.main.from).toBe(secondStart));
    expect(view.state.selection.main.to).toBe(secondStart + SECOND.target.length);
    expect(within(bubble).getByRole("button", { name: "translation.assessment.apply" })).toBeInTheDocument();
  });

  it("offers no Next finding when no other non-dismissed finding remains", async () => {
    scene([FIRST, SECOND]);
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await translationRegion();

    const secondBubble = await chooseFinding(translation, SECOND.id);
    fireEvent.click(within(secondBubble).getByRole("button", { name: /translation.assessment.dismissFinding/ }));
    await waitFor(() => expect(within(translation).getByTestId("overlay-select-translation"))
      .toHaveValue("finding:first"));
    expect(await within(translation).findByTestId("correction-bubble")).toHaveTextContent("First rationale.");

    await applyInBubble(translation, FIRST.id);
    const card = await within(translation).findByTestId("correction-applied-card");
    expect(card).toHaveTextContent("translation.assessment.applyState.applied");
    expect(within(card).getByRole("button", { name: "translation.assessment.undoCorrection" })).toBeVisible();
    expect(within(card).queryByRole("button", { name: "translation.assessment.nextFinding" }))
      .not.toBeInTheDocument();
  });

  it("applies from the Assess tab preview and keeps the card and applied selection for the translation editor", async () => {
    scene([FIRST, SECOND]);
    const appliedText = INITIAL_TEXT.replace(FIRST.target, FIRST.suggestion);
    const firstStart = INITIAL_TEXT.indexOf(FIRST.target);
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.translation" });
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.toolsTab.assess" }), { button: 0 });

    const row = await screen.findByTestId("assessment-finding-first");
    fireEvent.click(within(row).getByText("translation.assessment.preview"));
    await screen.findByTestId("assessment-preview-first");
    fireEvent.click(screen.getByText("translation.assessment.apply"));
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.manuscript" }), { button: 0 });

    const translation = await translationRegion();
    const view = translationView(translation);
    await waitFor(() => expect(view.state.sliceDoc()).toBe(appliedText));
    await waitFor(() => expect(view.state.selection.main.from).toBe(firstStart));
    expect(view.state.sliceDoc(view.state.selection.main.from, view.state.selection.main.to))
      .toBe(FIRST.suggestion);
    expect(within(translation).queryByTestId("correction-bubble")).not.toBeInTheDocument();
    expect(within(translation).getByTestId("overlay-select-translation")).not.toHaveValue("finding:second");
    const card = await within(translation).findByTestId("correction-applied-card");
    expect(card).toHaveTextContent("translation.assessment.applyState.applied");
    expect(within(card).getByRole("button", { name: "translation.assessment.undoCorrection" })).toBeVisible();
    expect(within(card).getByRole("button", { name: "translation.assessment.nextFinding" }))
      .toHaveClass("bg-primary");
  });
});
