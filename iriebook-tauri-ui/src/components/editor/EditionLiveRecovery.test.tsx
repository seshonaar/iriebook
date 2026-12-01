import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { EditorView } from "@codemirror/view";
import { undo } from "@codemirror/commands";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../../bindings";
import { chooseEditorDiagnostic } from "../../test/editorDiagnostics";
import { sourceWorkspace } from "../../test/editorialSourceFixtures";
import { EditionEditor } from "./EditionEditor";

describe("live interrupted-publication recovery", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    const workspace = sourceWorkspace(); workspace.review = null;
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace } });
  });

  it("keeps the actual document, newer typing and undo across inspect/recover/named continuation", async () => {
    const workspace = sourceWorkspace(); workspace.review = null;
    const checkpoint = { id: workspace.checkpoint_id, revision: workspace.revision, edition_id: workspace.edition_id, dirty: true };
    vi.mocked(commands.editorialLiveRecovery)
      .mockResolvedValueOnce({ status: "ok", data: { type: "recovery_required" } })
      .mockResolvedValueOnce({ status: "ok", data: { type: "resume_required", after_recovery: true, checkpoints: [checkpoint, { ...checkpoint, id: "other" }] } })
      .mockResolvedValueOnce({ status: "ok", data: { type: "opened", workspace } });
    render(<EditionEditor bookPath="/library/book.md" libraryPath="/library" active />);
    const content = await screen.findByRole("textbox", { name: "editor.translation" });
    const widget = EditorView.findFromDOM(content)!;
    await chooseEditorDiagnostic(userEvent.setup(), "editor.live.inspect");
    await screen.findByTestId("editor-recovery-prompt");
    act(() => widget.dispatch({ changes: { from: widget.state.doc.length, insert: " transient" } }));
    expect(screen.getByRole("button", { name: "editor.save" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "editor.recoverPublication" }));
    await screen.findByTestId("editor-checkpoint-prompt");
    expect(screen.getAllByRole("button", { name: "editor.resumeBranch" }).filter(button => !button.hasAttribute("disabled"))).toHaveLength(1);
    fireEvent.click(screen.getAllByRole("button", { name: "editor.resumeBranch" }).find(button => !button.hasAttribute("disabled"))!);
    await waitFor(() => expect(screen.queryByTestId("editor-checkpoint-prompt")).not.toBeInTheDocument());
    expect(EditorView.findFromDOM(content)).toBe(widget);
    expect(widget.state.sliceDoc()).toBe(workspace.chapters[0].text + " transient");
    act(() => { expect(undo(widget)).toBe(true); });
    expect(widget.state.sliceDoc()).toBe(workspace.chapters[0].text);
    expect(commands.editorialLiveRecovery).toHaveBeenLastCalledWith("/library", {
      edition_id: workspace.edition_id, expected_revision: workspace.revision,
      action: { type: "resume", checkpoint_id: workspace.checkpoint_id },
    });
    expect(commands.editorialSettle).not.toHaveBeenCalled();
    expect(commands.editorialResume).not.toHaveBeenCalled();
    expect(commands.editorialRecoverOpen).not.toHaveBeenCalled();
    expect(commands.editorialInspectOpen).toHaveBeenCalledTimes(1);
  });

  it("a lost recovery reply keeps input and durable controls fenced without retrying", async () => {
    vi.mocked(commands.editorialLiveRecovery)
      .mockResolvedValueOnce({ status: "ok", data: { type: "recovery_required" } })
      .mockRejectedValueOnce(new Error("Lost response"));
    render(<EditionEditor bookPath="/library/book.md" libraryPath="/library" active />);
    const widget = EditorView.findFromDOM(await screen.findByRole("textbox", { name: "editor.translation" }))!;
    await chooseEditorDiagnostic(userEvent.setup(), "editor.live.inspect");
    await screen.findByTestId("editor-recovery-prompt");
    fireEvent.click(screen.getByRole("button", { name: "editor.recoverPublication" }));
    await screen.findByRole("alert");
    act(() => widget.dispatch({ changes: { from: 0, insert: "Keep me" } }));
    expect(screen.getByRole("button", { name: "editor.save" })).toBeDisabled();
    expect(widget.state.sliceDoc()).toContain("Keep me");
    expect(commands.editorialLiveRecovery).toHaveBeenCalledTimes(2);
    expect(commands.editorialSettle).not.toHaveBeenCalled();
  });
});
