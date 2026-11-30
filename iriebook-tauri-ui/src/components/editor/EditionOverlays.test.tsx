import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { EditorView } from "@codemirror/view";
import { commands, type EditorWorkspace } from "../../bindings";
import { EditionEditor } from "./EditionEditor";

const text = "One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n";
const target = "The lantern burned low.";
const start = text.indexOf(target);
const end = start + target.length;
const findingLabel = "editor.overlay.finding";
const terminologyLabel = "editor.overlay.terminology";

function workspace(): EditorWorkspace {
  return {
    requires_reconnect: false, edition_id: "edition", checkpoint_id: "checkpoint",
    revision: "r1", saved_revision: "r1", dirty: false, review: null,
    source_matches_at_last_refresh: false,
    chapters: [{
      id: "c0", heading: "One", kind: "chapter", source: "Sursă", text, saved_text: text,
      saved: true, accepted: false, edited_since_acceptance: false, retained: false, retired: false,
      observed_source_differs: false, acceptances: [],
    }],
  };
}

describe("editor overlays", () => {
  beforeAll(() => {
    // jsdom lacks the text-range geometry CodeMirror measures after focus.
    Range.prototype.getClientRects = () => ({ length: 0, item: () => null, [Symbol.iterator]: function* () {} }) as unknown as DOMRectList;
    Range.prototype.getBoundingClientRect = () => new DOMRect();
  });

  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok", data: { type: "opened", workspace: workspace() },
    });
    vi.mocked(commands.translationOverlays).mockResolvedValue({
      status: "ok",
      data: {
        source_snapshot_id: "source-snapshot",
        translation_snapshot_id: "translation-snapshot",
        spans: [{
          id: "finding:finding-1", kind: "finding", side: "translation",
          start, end, snapshot_id: "translation-snapshot",
          detail: "The dry tone turned lyrical.", suggested_text: "The lantern guttered.",
          finding_id: "finding-1", knowledge_id: null, category: "voice", severity: "major",
          target, applicability: "ready", source_term: null, preferred: null,
          change_id: null, action: null, target_state: null,
        }, {
          id: "knowledge:term-1:source:0", kind: "terminology", side: "source",
          start: 0, end: 5, snapshot_id: "source-snapshot",
          detail: "Reviewed terminology", suggested_text: null, finding_id: null, knowledge_id: "term-1",
          category: null, severity: null, target: null, applicability: null,
          source_term: "source", preferred: "preferred",
          change_id: null, action: null, target_state: null,
        }],
      },
    });
  });

  it("renders command-owned ranges and exposes the finding on keyboard activation", async () => {
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const mark = await waitFor(() => {
      const element = document.querySelector<HTMLElement>("[data-overlay-id='finding:finding-1']");
      expect(element).not.toBeNull();
      return element!;
    });
    expect(mark).toHaveTextContent("The lantern burned low.");
    expect(mark).toHaveAttribute("data-overlay-kind", "finding");
    expect(mark).toHaveAttribute("aria-label", findingLabel);

    const translation = screen.getByRole("region", { name: "editor.translation" });
    const navigator = within(translation).getByTestId("overlay-select-translation");
    fireEvent.change(navigator, { target: { value: "finding:finding-1" } });
    const activated = await screen.findByTestId("overlay-activation");
    expect(activated).toHaveAttribute("data-finding-id", "finding-1");
    expect(activated).toHaveTextContent(findingLabel);
    expect(activated).toHaveTextContent("The dry tone turned lyrical.");
    expect(activated).toHaveTextContent("editor.overlay.suggestion");

    const source = screen.getByRole("region", { name: "editor.source" });
    const sourceOverlay = source.querySelector<HTMLElement>("[data-overlay-kind='terminology']");
    expect(sourceOverlay).not.toBeNull();
    expect(sourceOverlay).toHaveAttribute("data-knowledge-id", "term-1");
    expect(sourceOverlay).toHaveAttribute("data-snapshot-id", "source-snapshot");
    const sourceNavigator = within(source).getByTestId("overlay-select-source");
    fireEvent.change(sourceNavigator, { target: { value: "knowledge:term-1:source:0" } });
    const termActivated = await screen.findByTestId("overlay-activation");
    expect(termActivated).toHaveAttribute("data-knowledge-id", "term-1");
    expect(termActivated).toHaveTextContent(terminologyLabel);
  });

  it("hides review highlights while editing and brings them back without losing the review", async () => {
    render(<EditionEditor bookPath="/library/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await screen.findByRole("region", { name: "editor.translation" });
    const mark = () => document.querySelector("[data-overlay-id='finding:finding-1']");
    await waitFor(() => expect(mark()).not.toBeNull());
    fireEvent.change(within(translation).getByTestId("overlay-select-translation"),
      { target: { value: "finding:finding-1" } });
    expect(await screen.findByTestId("overlay-activation")).toHaveAttribute("data-finding-id", "finding-1");
    const translationView = EditorView.findFromDOM(
      screen.getByRole("textbox", { name: "editor.translation" }))!;
    expect(translationView.state.selection.main.empty).toBe(false);

    const toggle = within(translation).getByRole("button", { name: "editor.toggleReview" });
    expect(toggle).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(toggle);

    expect(toggle).toHaveAttribute("aria-pressed", "false");
    await waitFor(() => expect(mark()).toBeNull());
    expect(screen.queryByTestId("overlay-activation")).not.toBeInTheDocument();
    expect(translationView.state.selection.main.empty).toBe(true);
    expect(document.querySelector(".cm-editor-target")).toBeNull();
    expect(screen.getByRole("textbox", { name: "editor.translation" })).toHaveAttribute("contenteditable", "true");
    expect(within(screen.getByRole("region", { name: "editor.source" }))
      .getByTestId("overlay-select-source")).toBeInTheDocument();

    fireEvent.click(toggle);
    expect(toggle).toHaveAttribute("aria-pressed", "true");
    await waitFor(() => expect(mark()).not.toBeNull());
    expect(within(translation).getByTestId("overlay-select-translation")).toBeInTheDocument();
    expect(commands.translationAssessmentStart).not.toHaveBeenCalled();
    expect(commands.translationAssessmentApply).not.toHaveBeenCalled();
  });
});
