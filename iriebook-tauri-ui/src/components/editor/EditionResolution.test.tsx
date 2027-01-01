import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { EditorView } from "@codemirror/view";
import { undo } from "@codemirror/commands";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorWorkspace } from "../../bindings";
import { EditionEditor } from "./EditionEditor";
import { chooseOption } from "../../test/select";

function fixture(text = "Local", revision = "reviewed"): EditorWorkspace {
  return { requires_reconnect: false, edition_id: "edition", checkpoint_id: "checkpoint", revision, saved_revision: "saved", dirty: false,
    source_matches_at_last_refresh: true, chapters: [{ id: "one", heading: "One", kind: "chapter", source: "Source", text, saved_text: "Captured",
      saved: true, accepted: false, edited_since_acceptance: false, retained: false, retired: false, observed_source_differs: false, acceptances: [] }],
    review: { id: "review", source_changed: false, translation_changed: true, saved_state_changed: false, observed_revision: "saved",
      observed_chapters: [{ id: "one", heading: "One", kind: "chapter", source: "Source", saved_text: "Observed" }],
      external_source: "Source", external_translation: "External" } };
}

describe("resolution loads versus editor acknowledgments", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: fixture() } });
  });

  it("loads explicitly resolved wording instead of leaving the old same-key document visible", async () => {
    const resolved = fixture("Observed", "resolved"); resolved.review = null;
    vi.mocked(commands.editorialApply).mockResolvedValue({ status: "ok", data: resolved });
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    await chooseOption(await screen.findByRole("combobox", { name: "editor.resolution.choice" }), "editor.resolution.observed");
    fireEvent.click(screen.getByRole("button", { name: "editor.resolution.publish" }));
    await waitFor(() => expect(screen.queryByTestId("editor-review-pending")).not.toBeInTheDocument());
    expect(EditorView.findFromDOM(screen.getByRole("textbox", { name: "editor.translation" }))!.state.sliceDoc()).toBe("Observed");
    expect(commands.editorialApply).toHaveBeenCalledWith(expect.objectContaining({ expected_revision: "reviewed",
      action: { type: "resolve", review_id: "review", chapters: [{ id: "one", text: "Observed" }] } }), null);
  });

  it("keeps newer input and undo history when resolution finishes", async () => {
    let finish!: (result: Awaited<ReturnType<typeof commands.editorialApply>>) => void;
    vi.mocked(commands.editorialApply).mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    const content = await screen.findByRole("textbox", { name: "editor.translation" });
    const widget = EditorView.findFromDOM(content)!;
    await chooseOption(screen.getByRole("combobox", { name: "editor.resolution.choice" }), "editor.resolution.observed");
    fireEvent.click(screen.getByRole("button", { name: "editor.resolution.publish" }));
    await waitFor(() => expect(commands.editorialApply).toHaveBeenCalledTimes(1));
    act(() => widget.dispatch({ changes: { from: widget.state.doc.length, insert: " newer" } }));
    const resolved = fixture("Observed", "resolved"); resolved.review = null;
    await act(async () => finish({ status: "ok", data: resolved }));
    expect(EditorView.findFromDOM(content)).toBe(widget);
    expect(widget.state.sliceDoc()).toBe("Local newer");
    act(() => { undo(widget); });
    expect(widget.state.sliceDoc()).toBe("Local");
    expect(screen.getByTestId("editor-saved")).toHaveTextContent("editor.pending");
  });
});
