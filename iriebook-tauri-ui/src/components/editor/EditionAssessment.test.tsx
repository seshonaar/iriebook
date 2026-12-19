import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { EditorView } from "@codemirror/view";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type AssessmentView, type EditorWorkspace, type OverlaySpan } from "../../bindings";
import { EditionEditor } from "./EditionEditor";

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

function assessment(overrides: Record<string, unknown> = {}): AssessmentView {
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
      findings: [{
        id: "finding-1", batch: 0, category: "voice", severity: "major",
        rationale: "The dry tone turned lyrical.", suggestion: "The lantern guttered.",
        applicability: "ready", target: "The lantern burned low.", range_start: 23, range_end: 45,
        navigation_start: 23, navigation_end: 45, context_matches: true, snapshot_id: "snapshot-current",
      }],
      ...overrides,
    },
    uninterpretable: null,
  };
}

describe("assessment apply in the mounted editor", () => {
  beforeEach(() => {
    // jsdom does not provide the geometry CodeMirror uses to reveal a selection.
    Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
    Range.prototype.getBoundingClientRect = () => new DOMRect();
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok", data: { type: "opened", workspace: workspace("One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n") },
    });
    vi.mocked(commands.translationAssessmentView).mockResolvedValue({ status: "ok", data: assessment() });
    vi.mocked(commands.translationAssessmentPreview).mockResolvedValue({
      status: "ok",
      data: {
        finding_id: "finding-1", report_operation: "operation-1", state: "ready", token: "opaque-token", target: "The lantern burned low.",
        replacement: "The lantern guttered.", range_start: 23, range_end: 45, navigation_start: 23,
        navigation_end: 45, context_matches: true, before: "The ", after: "\n\nThree.", snapshot_id: "snapshot-current",
      },
    });
    vi.mocked(commands.translationAssessmentApply).mockResolvedValue({
      status: "ok",
      data: {
        finding_id: "finding-1", state: "applied", message: null,
        workspace: workspace("One quiet sentence.\n\nThe lantern guttered.\n\nThree.\n"),
      },
    });
  });

  it("starts an optional AI review directly from the saved draft, including in fullscreen", async () => {
    vi.mocked(commands.translationAssessmentStart).mockResolvedValue({
      status: "ok", data: {
        state: "existing", operation: null, message: null, reason: null, source_passages: null,
        translation_passages: null, alignment_location: null,
      },
    });
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await screen.findByRole("textbox", { name: "editor.translation" });
    const fullscreen = screen.getByRole("button", { name: "editor.enterFullscreen" });
    const dialog = fullscreen.closest("dialog")!;
    dialog.showModal = () => { dialog.open = true; };
    dialog.close = () => { dialog.open = false; };
    fireEvent.click(fullscreen);

    expect(screen.getByRole("button", { name: "editor.accept" })).toBeEnabled();
    fireEvent.click(screen.getByRole("button", { name: "editor.workflow.reviewWithAi" }));
    await waitFor(() => expect(commands.translationAssessmentStart).toHaveBeenCalledExactlyOnceWith(
      "/library/edition/manuscript.md", { chapter: "c0", connection: null, library_path: "/library" },
    ));
    const workspace = screen.getByRole("dialog", { name: "editor.chapterView" });
    expect(within(workspace).getByTestId("assessment-report")).toBeVisible();
    fireEvent.click(within(workspace).getByRole("button", { name: "editor.workflow.backToTranslation" }));
    await waitFor(() => expect(translation).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "editor.translation" })).toBe(translation);
    expect(commands.translationAutoStart).not.toHaveBeenCalled();
    expect(commands.editorialSettle).not.toHaveBeenCalled();
  });

  it("opens the first visible alignment difference without changing the manuscript", async () => {
    const edition = workspace("One.\r\n🕯️ Two.\r\nThree.");
    edition.chapters[0].source = "Uno.\r\n\r\nDue.";
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok", data: { type: "opened", workspace: edition },
    });
    vi.mocked(commands.translationAssessmentStart).mockResolvedValue({
      status: "ok", data: {
        state: "unaligned", operation: null, message: null, reason: null, source_passages: 2, translation_passages: 1,
        alignment_location: { source_line: 3, translation_line: 2 },
      },
    });
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    fireEvent.mouseDown(await screen.findByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.toolsTab.assess" }), { button: 0 });
    fireEvent.click(screen.getByRole("button", { name: "translation.assessment.start" }));
    fireEvent.click(await screen.findByRole("button", { name: "translation.assessment.goToAlignmentDifference" }));

    const translation = screen.getByRole("textbox", { name: "editor.translation" });
    const view = EditorView.findFromDOM(translation)!;
    const { from, to } = view.state.selection.main;
    expect(translation).toHaveFocus();
    expect(view.state.sliceDoc(from, to)).toBe("🕯️ Two.");
    expect(view.state.sliceDoc()).toBe(edition.chapters[0].text);
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    fireEvent.click(screen.getByRole("button", { name: "translation.assessment.goToAlignmentSource" }));
    const source = screen.getByRole("textbox", { name: "editor.source" });
    const sourceView = EditorView.findFromDOM(source)!;
    const range = sourceView.state.selection.main;
    expect(source).toHaveFocus();
    expect(sourceView.state.sliceDoc(range.from, range.to)).toBe("Due.");
    expect(commands.editorialSettle).not.toHaveBeenCalled();
  });

  it("loads the applied text into the mounted widget as one transaction", async () => {
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    fireEvent.mouseDown(await screen.findByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.toolsTab.assess" }), { button: 0 });
    const row = await screen.findByTestId("assessment-finding-finding-1");
    fireEvent.click(withinRow(row, "translation.assessment.navigate"));
    const content = screen.getByRole("textbox", { name: "editor.translation" });
    const view = EditorView.findFromDOM(content)!;
    expect(content).toHaveFocus();
    expect(view.state.selection.main.from).toBe(23);
    expect(view.state.selection.main.to).toBe(45);

    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    fireEvent.click(withinRow(row, "translation.assessment.preview"));
    await screen.findByTestId("assessment-preview-finding-1");
    fireEvent.click(screen.getByText("translation.assessment.apply"));

    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.manuscript" }), { button: 0 });
    expect(screen.getByRole("textbox", { name: "editor.translation" })).toBe(content);
    await waitFor(() => expect(view.state.sliceDoc()).toBe("One quiet sentence.\n\nThe lantern guttered.\n\nThree.\n"));
    expect(commands.translationAssessmentApply).toHaveBeenCalledTimes(1);
    fireEvent.click(within(screen.getByRole("region", { name: "editor.translation" }))
      .getByRole("button", { name: "editor.undo" }));
    expect(view.state.sliceDoc()).toBe("One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n");
  });

  it("stays on the applied correction and offers the next finding explicitly", async () => {
    const text = "One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n";
    const firstStart = text.indexOf("The lantern burned low.");
    const appliedText = text.replace("The lantern burned low.", "The lantern guttered.");
    const secondStart = appliedText.indexOf("Three.");
    const span = (id: string, findingId: string, start: number, end: number, detail: string): OverlaySpan => ({
      id, side: "translation", kind: "finding", start, end, snapshot_id: "snapshot", detail,
      suggested_text: null, finding_id: findingId, knowledge_id: null, category: "phrasing",
      severity: "minor", target: id === "finding:first" ? "The lantern burned low." : "Three.",
      applicability: "ready", source_term: null, preferred: null,
      change_id: null, action: null, target_state: null,
    });
    let applied = false;
    vi.mocked(commands.translationOverlays).mockImplementation(async () => ({
      status: "ok", data: {
        source_snapshot_id: "source",
        translation_snapshot_id: applied ? "snapshot-after" : "snapshot-before",
        spans: applied
          ? [span("finding:second", "second", secondStart, secondStart + 6, "Second issue.")]
          : [
            span("finding:first", "first", firstStart, firstStart + 21, "First issue."),
            span("finding:second", "second", text.indexOf("Three."), text.indexOf("Three.") + 6, "Second issue."),
          ],
      },
    }));
    const secondFinding = {
      id: "second", category: "phrasing", severity: "minor", target: "Three.",
      rationale: "Second issue.", suggestion: "Third.", applicability: "ready",
      range_start: secondStart, range_end: secondStart + 6, navigation_start: secondStart,
      navigation_end: secondStart + 6, context_matches: true, snapshot_id: "snapshot-after",
    };
    vi.mocked(commands.translationAssessmentView).mockResolvedValue({
      status: "ok", data: assessment({
        findings: [{
          id: "first", category: "phrasing", severity: "minor", target: "The lantern burned low.",
          rationale: "First issue.", suggestion: "The lantern guttered.", applicability: "ready",
          range_start: firstStart, range_end: firstStart + 21, navigation_start: firstStart,
          navigation_end: firstStart + 21, context_matches: true, snapshot_id: "snapshot-before",
        }, secondFinding],
      }),
    });
    vi.mocked(commands.translationAssessmentPreview).mockResolvedValue({
      status: "ok", data: {
        finding_id: "first", report_operation: "operation-1", state: "ready", token: "token-first",
        target: "The lantern burned low.", replacement: "The lantern guttered.",
        range_start: firstStart, range_end: firstStart + 21, navigation_start: firstStart,
        navigation_end: firstStart + 21, context_matches: true, before: "The ", after: "\n\nThree.",
        snapshot_id: "snapshot-before",
      },
    });
    vi.mocked(commands.translationAssessmentApply).mockImplementation(async () => {
      applied = true;
      const saved = workspace(appliedText);
      saved.revision = "r2";
      return { status: "ok", data: { finding_id: "first", state: "applied", message: null, workspace: saved } };
    });
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await screen.findByRole("region", { name: "editor.translation" });
    await waitFor(() => expect(document.querySelector("[data-overlay-id='finding:first']")).not.toBeNull());
    fireEvent.change(within(translation).getByTestId("overlay-select-translation"),
      { target: { value: "finding:first" } });
    fireEvent.click(await within(translation).findByRole("button", { name: "translation.assessment.apply" }));
    expect(commands.translationAssessmentPreview).toHaveBeenCalledTimes(1);

    const view = EditorView.findFromDOM(screen.getByRole("textbox", { name: "editor.translation" }))!;
    await waitFor(() => expect(view.state.sliceDoc()).toBe(appliedText));
    await waitFor(() => expect(view.state.sliceDoc(view.state.selection.main.from, view.state.selection.main.to))
      .toBe("The lantern guttered."));
    expect(view.state.selection.main.from).toBe(firstStart);
    expect(within(translation).queryByTestId("correction-bubble")).not.toBeInTheDocument();
    const card = await within(translation).findByTestId("correction-applied-card");
    expect(card).toHaveTextContent("translation.assessment.applyState.applied");
    expect(within(translation).getByTestId("overlay-select-translation")).not.toHaveValue("finding:second");
    expect(commands.translationAssessmentApply).toHaveBeenCalledTimes(1);

    fireEvent.click(within(card).getByRole("button", { name: "translation.assessment.nextFinding" }));
    await waitFor(() => expect(within(translation).getByTestId("overlay-select-translation"))
      .toHaveValue("finding:second"));
    expect(view.state.sliceDoc(view.state.selection.main.from, view.state.selection.main.to)).toBe("Three.");
    expect(await within(translation).findByTestId("correction-bubble")).toHaveTextContent("Second issue.");
    expect(within(translation).queryByTestId("correction-applied-card")).not.toBeInTheDocument();
  });

  it("undoes an applied correction from its confirmation card", async () => {
    vi.mocked(commands.translationAssessmentPreview).mockResolvedValue({
      status: "ok", data: {
        finding_id: "finding-1", report_operation: "operation-1", state: "ready", token: "opaque-token",
        target: "The lantern burned low.", replacement: "The lantern guttered.", range_start: 21,
        range_end: 44, navigation_start: 21, navigation_end: 44, context_matches: true,
        before: "The ", after: "\n\nThree.", snapshot_id: "snapshot-current",
      },
    });
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    fireEvent.mouseDown(await screen.findByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.toolsTab.assess" }), { button: 0 });
    const row = await screen.findByTestId("assessment-finding-finding-1");
    fireEvent.click(within(row).getByText("translation.assessment.preview"));
    await screen.findByTestId("assessment-preview-finding-1");
    fireEvent.click(screen.getByText("translation.assessment.apply"));
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.manuscript" }), { button: 0 });

    const translation = screen.getByRole("region", { name: "editor.translation" });
    const view = EditorView.findFromDOM(screen.getByRole("textbox", { name: "editor.translation" }))!;
    const card = await within(translation).findByTestId("correction-applied-card");
    await waitFor(() => expect(view.state.sliceDoc()).toContain("The lantern guttered."));
    fireEvent.click(within(card).getByRole("button", { name: "translation.assessment.undoCorrection" }));
    await waitFor(() => expect(view.state.sliceDoc()).toBe("One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n"));
    expect(within(translation).queryByTestId("correction-applied-card")).not.toBeInTheDocument();
  });

  it("dismisses an unworthy finding and moves on without applying it", async () => {
    const text = "One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n";
    const firstStart = text.indexOf("The lantern burned low.");
    const secondStart = text.indexOf("Three.");
    const span = (id: string, findingId: string, start: number, end: number, detail: string): OverlaySpan => ({
      id, side: "translation", kind: "finding", start, end, snapshot_id: "snapshot", detail,
      suggested_text: null, finding_id: findingId, knowledge_id: null, category: "phrasing",
      severity: "minor", target: id === "finding:first" ? "The lantern burned low." : "Three.",
      applicability: "ready", source_term: null, preferred: null,
      change_id: null, action: null, target_state: null,
    });
    const firstFinding = {
      id: "first", category: "phrasing", severity: "minor", target: "The lantern burned low.",
      rationale: "First issue.", suggestion: "The lantern guttered.", applicability: "ready",
      range_start: firstStart, range_end: firstStart + 21, navigation_start: firstStart,
      navigation_end: firstStart + 21, context_matches: true, snapshot_id: "snapshot",
    };
    const secondFinding = {
      id: "second", category: "phrasing", severity: "minor", target: "Three.",
      rationale: "Second issue.", suggestion: "Third.", applicability: "ready",
      range_start: secondStart, range_end: secondStart + 6, navigation_start: secondStart,
      navigation_end: secondStart + 6, context_matches: true, snapshot_id: "snapshot",
    };
    vi.mocked(commands.translationOverlays).mockResolvedValue({
      status: "ok", data: { source_snapshot_id: "source", translation_snapshot_id: "snapshot", spans: [
        span("finding:first", "first", firstStart, firstStart + 21, "First issue."),
        span("finding:second", "second", secondStart, secondStart + 6, "Second issue."),
      ] },
    });
    vi.mocked(commands.translationAssessmentView).mockResolvedValue({
      status: "ok", data: assessment({ findings: [firstFinding, secondFinding] }),
    });
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await screen.findByRole("region", { name: "editor.translation" });
    await waitFor(() => expect(document.querySelector("[data-overlay-id='finding:first']")).not.toBeNull());
    fireEvent.change(within(translation).getByTestId("overlay-select-translation"),
      { target: { value: "finding:first" } });
    const bubble = await within(translation).findByTestId("correction-bubble");
    expect(bubble).toHaveTextContent("First issue.");

    fireEvent.click(within(bubble).getByRole("button", { name: /translation.assessment.dismissFinding/ }));

    await waitFor(() => expect(within(translation).getByTestId("overlay-select-translation"))
      .toHaveValue("finding:second"));
    expect(document.querySelector("[data-overlay-id='finding:first']")).toBeNull();
    expect(await within(translation).findByTestId("correction-bubble")).toHaveTextContent("Second issue.");
    expect(screen.getByTestId("assessment-dismissed")).toHaveTextContent("translation.assessment.dismissed");
    expect(screen.queryByTestId("assessment-finding-first")).not.toBeInTheDocument();
    expect(commands.translationAssessmentApply).not.toHaveBeenCalled();
  });

  it("steps through findings and previews, applies, and undoes a correction from the translation toolbar", async () => {
    vi.mocked(commands.translationAssessmentView).mockResolvedValue({
      status: "ok", data: assessment({
        findings: [{
          id: "first", category: "phrasing", severity: "minor", target: "One",
          rationale: "An earlier finding", suggestion: null, applicability: "no-suggestion",
          range_start: 0, range_end: 3, navigation_start: 0, navigation_end: 3,
          context_matches: true, snapshot_id: "snapshot-current",
        }, {
          id: "finding-1", category: "voice", severity: "major", target: "The lantern burned low.",
          rationale: "The dry tone turned lyrical.", suggestion: "The lantern guttered.",
          applicability: "ready", range_start: 23, range_end: 45, navigation_start: 23,
          navigation_end: 45, context_matches: true, snapshot_id: "snapshot-current",
        }],
      }),
    });
    const first: OverlaySpan = {
      id: "finding:first", side: "translation", kind: "finding", start: 0, end: 3,
      snapshot_id: "snapshot-current", detail: "An earlier finding", suggested_text: null,
      finding_id: "first", knowledge_id: null, category: "phrasing", severity: "minor",
      target: "One", applicability: "no-suggestion", source_term: null, preferred: null,
      change_id: null, action: null, target_state: null,
    };
    vi.mocked(commands.translationOverlays).mockResolvedValue({
      status: "ok", data: { source_snapshot_id: "source", translation_snapshot_id: "snapshot-current", spans: [
        first, { ...first, id: "finding:finding-1", finding_id: "finding-1", start: 23, end: 45,
          target: "The lantern burned low.", detail: "The dry tone turned lyrical.",
          suggested_text: "The lantern guttered.", applicability: "ready" },
      ] },
    });
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await screen.findByRole("textbox", { name: "editor.translation" });
    const view = EditorView.findFromDOM(translation)!;
    const editor = within(screen.getByRole("region", { name: "editor.translation" }));
    const ribbon = editor.getByRole("toolbar");
    const toolbar = within(ribbon);
    const next = await toolbar.findByRole("button", { name: "editor.overlay.nextFinding" });
    fireEvent.click(next);
    expect(toolbar.getByRole("combobox")).toHaveValue("finding:first");
    const firstBubble = await editor.findByTestId("correction-bubble");
    expect(firstBubble).toHaveTextContent("An earlier finding");
    expect(ribbon).not.toContainElement(firstBubble);
    expect(toolbar.queryByRole("button", { name: "translation.assessment.preview" })).not.toBeInTheDocument();
    fireEvent.click(next);
    expect(toolbar.getByRole("combobox")).toHaveValue("finding:finding-1");
    await waitFor(() => expect(editor.getByTestId("correction-bubble")).toHaveTextContent("The dry tone turned lyrical."));
    expect(view.state.selection.main.from).toBe(23);
    fireEvent.click(toolbar.getByRole("button", { name: "editor.overlay.previousFinding" }));
    expect(toolbar.getByRole("combobox")).toHaveValue("finding:first");
    fireEvent.click(next);
    const bubble = await editor.findByTestId("correction-bubble");
    expect(bubble.closest("section")).toBe(screen.getByRole("region", { name: "editor.translation" }));
    expect(bubble).toHaveTextContent("The dry tone turned lyrical.");
    expect(bubble).toHaveTextContent("The lantern guttered.");
    expect(ribbon).not.toContainElement(bubble);
    expect(toolbar.queryByRole("button", { name: "translation.assessment.preview" })).not.toBeInTheDocument();
    expect(commands.translationAssessmentApply).not.toHaveBeenCalled();
    fireEvent.click(within(bubble).getByRole("button", { name: "translation.assessment.apply" }));
    await waitFor(() => expect(view.state.sliceDoc()).toContain("The lantern guttered."));
    expect(commands.translationAssessmentApply).toHaveBeenCalledTimes(1);
    fireEvent.click(toolbar.getByRole("button", { name: "editor.undo" }));
    expect(view.state.sliceDoc()).toContain("The lantern burned low.");
  });
});

function withinRow(row: HTMLElement, text: string) {
  const button = Array.from(row.querySelectorAll("button")).find(candidate => candidate.textContent === text);
  if (!button) throw new Error(`No button ${text}`);
  return button;
}
