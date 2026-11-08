import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { EditorView } from "@codemirror/view";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type AssessmentView, type EditorWorkspace } from "../../bindings";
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

function assessment(): AssessmentView {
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
    },
    uninterpretable: null,
  };
}

describe("assessment apply in the mounted editor", () => {
  beforeEach(() => {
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

  it("loads the applied text into the mounted widget as one transaction", async () => {
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const row = await screen.findByTestId("assessment-finding-finding-1");
    fireEvent.click(withinRow(row, "translation.assessment.preview"));
    await screen.findByTestId("assessment-preview-finding-1");
    fireEvent.click(screen.getByText("translation.assessment.apply"));

    const content = screen.getByRole("textbox", { name: "editor.translation" });
    const view = EditorView.findFromDOM(content)!;
    await waitFor(() => expect(view.state.sliceDoc()).toBe("One quiet sentence.\n\nThe lantern guttered.\n\nThree.\n"));
    expect(commands.translationAssessmentApply).toHaveBeenCalledTimes(1);
    fireEvent.click(within(screen.getByRole("region", { name: "editor.translation" }))
      .getByRole("button", { name: "editor.undo" }));
    expect(view.state.sliceDoc()).toBe("One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n");
  });
});

function withinRow(row: HTMLElement, text: string) {
  const button = Array.from(row.querySelectorAll("button")).find(candidate => candidate.textContent === text);
  if (!button) throw new Error(`No button ${text}`);
  return button;
}
