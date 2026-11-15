import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { EditorView } from "@codemirror/view";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorWorkspace } from "../../bindings";
import { EditionEditor } from "./EditionEditor";

function fixture(): EditorWorkspace {
  return { requires_reconnect: false, edition_id: "edition", checkpoint_id: "checkpoint", revision: "r1", saved_revision: "r1", dirty: false,
    review: null, source_matches_at_last_refresh: false,
    chapters: ["One", "Two"].map((heading, index) => ({ id: `c${index}`, heading, kind: "chapter", source: `## ${heading}\r\nSource 🦇\r\n`, text: "", saved_text: "",
      saved: true, accepted: false, edited_since_acceptance: false, retained: index === 1, retired: false, observed_source_differs: index === 0, acceptances: [] })) };
}

describe("mounted bilingual chapter presentation", () => {
  beforeEach(() => { vi.clearAllMocks(); vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: fixture() } }); });

  it("renders readonly source, editable translation, chapter and source facts", async () => {
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    const source = await screen.findByRole("textbox", { name: "editor.source" });
    expect(source).toHaveAttribute("contenteditable", "false");
    expect(screen.getByRole("textbox", { name: "editor.translation" })).toHaveAttribute("contenteditable", "true");
    expect(screen.getByTestId("editor-saved")).toHaveTextContent("editor.saved");
    expect(screen.getByTestId("editor-accepted")).toHaveTextContent("editor.notAccepted");
    expect(screen.getByTestId("editor-source-stale")).toBeInTheDocument();
    expect(screen.getByTestId("editor-source-differs")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Two" }));
    expect(screen.getByTestId("editor-retained")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "editor.source" })).toHaveTextContent("Two");
  });

  it("presents one chapter workflow and keeps publication out of the chapter workspace", async () => {
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    await screen.findByRole("textbox", { name: "editor.source" });
    const workflow = screen.getByRole("list", { name: "editor.workflow.title" });
    const current = within(workflow).getAllByRole("listitem")
      .find(item => item.getAttribute("aria-current") === "step");
    expect(current).toHaveTextContent("editor.workflow.translate");
    expect(screen.getByTestId("chapter-workflow-hint")).toHaveTextContent("editor.workflow.empty");
    expect(screen.getByRole("tab", { name: "editor.toolsTab.translate" })).toBeInTheDocument();
    expect(screen.queryByTestId("publication-panel")).not.toBeInTheDocument();
  });

  it("keeps editing available during a write and preserves newer input through acknowledgments", async () => {
    let finish!: (value: Awaited<ReturnType<typeof commands.editorialSettle>>) => void;
    vi.mocked(commands.editorialSettle).mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    const content = await screen.findByRole("textbox", { name: "editor.translation" });
    const view = EditorView.findFromDOM(content)!;
    act(() => view.dispatch({ changes: { from: 0, insert: "First" } }));
    expect(screen.getByRole("button", { name: "Two" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "editor.save" }));
    await waitFor(() => expect(commands.editorialSettle).toHaveBeenCalledTimes(1));
    expect(content).toHaveAttribute("contenteditable", "true");
    act(() => view.dispatch({ changes: { from: view.state.doc.length, insert: " newer" } }));
    const acknowledged = fixture(); acknowledged.revision = "r2"; acknowledged.chapters[0].text = "First";
    await act(async () => { finish({ status: "ok", data: { workspace: acknowledged, operation_error: null } }); });
    expect(view.state.sliceDoc()).toBe("First newer");
    expect(screen.getByTestId("editor-saved")).toHaveTextContent("editor.pending");
  });

  it("shows explicit Refresh review evidence rather than silently replacing wording", async () => {
    const refreshed = fixture();
    refreshed.review = { id: "review", source_changed: true, translation_changed: true, saved_state_changed: false,
      observed_revision: "r1", observed_chapters: [], external_source: "New source", external_translation: "Competing external" };
    vi.mocked(commands.editorialSettle).mockResolvedValue({ status: "ok", data: { workspace: refreshed, operation_error: null } });
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    fireEvent.click(await screen.findByRole("button", { name: "editor.refresh" }));
    expect(await screen.findByTestId("editor-review-pending")).toBeInTheDocument();
    expect(screen.getByText("Competing external")).toBeInTheDocument();
    expect(EditorView.findFromDOM(screen.getByRole("textbox", { name: "editor.translation" }))!.state.sliceDoc()).toBe("");
    expect(commands.editorialSettle).toHaveBeenCalledWith(expect.objectContaining({ edit: null, intent: { type: "refresh" } }), null);
  });
});
