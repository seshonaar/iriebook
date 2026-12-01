import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { EditorView } from "@codemirror/view";
import { undo } from "@codemirror/commands";
import { describe, expect, it, vi } from "vitest";
import { commands } from "../../bindings";
import { chooseEditorDiagnostic } from "../../test/editorDiagnostics";
import { sourceWorkspace } from "../../test/editorialSourceFixtures";
import { EditionEditor } from "./EditionEditor";

describe("status reconciliation preserves the mounted document", () => {
  it("keeps actual widget identity, local wording and undo while explicitly adopting an observed owned revision", async () => {
    vi.clearAllMocks();
    const workspace = sourceWorkspace(); workspace.review = null;
    const observed = { ...workspace, revision: "lost-ack", requires_reconnect: true };
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace } });
    vi.mocked(commands.editorialInspectStatus).mockResolvedValue({ status: "ok", data: { workspace: observed, requires_resume: false, recovery_required: false } });
    vi.mocked(commands.editorialConfirmStatus).mockResolvedValue({ status: "ok", data: { workspace: { ...observed, requires_reconnect: false }, requires_resume: false, recovery_required: false } });
    render(<EditionEditor bookPath="/library/book.md" libraryPath="/library" active />);
    const content = await screen.findByRole("textbox", { name: "editor.translation" });
    const widget = EditorView.findFromDOM(content)!;
    await chooseEditorDiagnostic(userEvent.setup(), "editor.status.inspect");
    await screen.findByRole("region", { name: "editor.status.title" });
    act(() => widget.dispatch({ changes: { from: widget.state.doc.length, insert: " Newer local wording" } }));
    expect(screen.getByRole("button", { name: "editor.save" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "editor.status.confirm" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "editor.save" })).not.toBeDisabled());
    expect(EditorView.findFromDOM(content)).toBe(widget);
    expect(widget.state.sliceDoc()).toBe(workspace.chapters[0].text + " Newer local wording");
    act(() => { expect(undo(widget)).toBe(true); });
    expect(widget.state.sliceDoc()).toBe(workspace.chapters[0].text);
    expect(commands.editorialSettle).not.toHaveBeenCalled();
    expect(commands.editorialInspectOpen).toHaveBeenCalledTimes(1);
  });

  it("keeps recovery inspection behind the chapter overflow menu", async () => {
    vi.clearAllMocks();
    const workspace = sourceWorkspace(); workspace.review = null;
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace } });
    render(<EditionEditor bookPath="/library/book.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.translation" });
    expect(screen.queryByRole("button", { name: "editor.status.inspect" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "editor.live.inspect" })).not.toBeInTheDocument();
    await userEvent.setup().click(screen.getByTestId("editor-diagnostics-menu"));
    expect(await screen.findByRole("menuitem", { name: "editor.status.inspect" })).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "editor.live.inspect" })).toBeInTheDocument();
  });
});
