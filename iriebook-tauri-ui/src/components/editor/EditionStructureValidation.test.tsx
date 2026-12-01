import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { createRef } from "react";
import { EditorView } from "@codemirror/view";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorWorkspace } from "../../bindings";
import { EditionEditor, type EditionEditorActions } from "./EditionEditor";

function workspace(): EditorWorkspace {
  return {
    requires_reconnect: false,
    edition_id: "edition",
    checkpoint_id: "checkpoint",
    revision: "r1",
    saved_revision: "r1",
    dirty: false,
    review: null,
    source_matches_at_last_refresh: false,
    chapters: [
      {
        id: "c1", heading: "One", kind: "chapter", source: "Sursă", text: "Clean.\n", saved_text: "Clean.\n",
        saved: true, accepted: false, edited_since_acceptance: false, retained: false, retired: false,
        observed_source_differs: false, acceptances: [],
      },
      {
        id: "c2", heading: "Two", kind: "chapter", source: "Sursă", text: "So clear off!”\n", saved_text: "So clear off!”\n",
        saved: true, accepted: false, edited_since_acceptance: false, retained: false, retired: false,
        observed_source_differs: false, acceptances: [],
      },
    ],
  };
}

describe("book-level structure validation in the mounted editor", () => {
  beforeAll(() => {
    Range.prototype.getClientRects = () => ({ length: 0, item: () => null, [Symbol.iterator]: function* () {} }) as unknown as DOMRectList;
    Range.prototype.getBoundingClientRect = () => new DOMRect();
  });

  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok", data: { type: "opened", workspace: workspace() },
    });
    vi.mocked(commands.translationStructureValidation).mockResolvedValue({
      status: "ok",
      data: {
        provider: "quote",
        issues: [{
          chapter: "c2", kind: "double_closing", mark: "”", line: 1, column: 14,
          start: 13, end: 14, context: "So clear off!”",
          correction: { kind: "insert_opening", start: 0, end: 0, text: "“" },
        }],
      },
    });
  });

  it("selects the issue chapter and highlights the exact saved range", async () => {
    const actions = createRef<EditionEditorActions>();
    render(<EditionEditor ref={actions} bookPath="/library/edition/manuscript.md" libraryPath="/library" active targetLanguage="en" />);
    await screen.findByRole("textbox", { name: "editor.translation" });
    await act(async () => actions.current?.validateStructure());

    await waitFor(() => expect(commands.translationStructureValidation).toHaveBeenCalledWith(
      [
        { id: "c1", text: "Clean.\n" },
        { id: "c2", text: "So clear off!”\n" },
      ],
      "en",
    ));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "editor.translation" }))
      .toHaveTextContent("So clear off!”"));
    const view = EditorView.findFromDOM(screen.getByRole("textbox", { name: "editor.translation" }))!;
    expect(view.state.selection.main.from).toBe(13);
    expect(view.state.selection.main.to).toBe(14);
  });

  it("adopts a saved correction into the editor", async () => {
    const corrected = workspace();
    corrected.revision = "r2";
    corrected.saved_revision = "r2";
    corrected.chapters[1].text = "“So clear off!”\n";
    corrected.chapters[1].saved_text = "“So clear off!”\n";
    vi.mocked(commands.translationStructureCorrectionApply).mockResolvedValue({
      status: "ok",
      data: { state: "applied", message: null, workspace: corrected },
    });
    const actions = createRef<EditionEditorActions>();
    render(<EditionEditor ref={actions} bookPath="/library/edition/manuscript.md" libraryPath="/library" active targetLanguage="en" />);
    await screen.findByRole("textbox", { name: "editor.translation" });
    await act(async () => actions.current?.validateStructure());
    fireEvent.click(await screen.findByRole("button", { name: "translation.structureValidation.apply" }));

    await waitFor(() => expect(screen.getByRole("textbox", { name: "editor.translation" }))
      .toHaveTextContent("“So clear off!”"));
    expect(commands.translationStructureCorrectionApply).toHaveBeenCalledWith(
      "/library/edition/manuscript.md",
      expect.objectContaining({
        edition_id: "edition",
        expected_revision: "r1",
        chapter: "c2",
        expected_text: "So clear off!”\n",
        start: 0,
        end: 0,
        text: "“",
      }),
    );
  });
});
