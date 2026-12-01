import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { EditorView } from "@codemirror/view";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../../bindings";
import { chooseEditorMenuAction } from "../../test/editorMenu";
import { sourcePlan, sourcePreview, sourceWorkspace } from "../../test/editorialSourceFixtures";
import { EditionEditor } from "./EditionEditor";

describe("mounted source adoption controls", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: sourceWorkspace() } });
    vi.mocked(commands.editorialSourcePreview).mockResolvedValue({ status: "ok", data: sourcePreview() });
    vi.mocked(commands.editorialSourcePlan).mockResolvedValue({ status: "ok", data: sourcePlan() });
  });

  it("loads the adopted active/retained order and exposes empty inserted wording for editing", async () => {
    const adopted = sourceWorkspace(); adopted.review = null; adopted.revision = "adopted";
    adopted.chapters.splice(1, 0, { ...adopted.chapters[0], id: "new", heading: "Inserted", source: "New source", text: "", saved_text: "", retained: false, retired: false, observed_source_differs: false });
    vi.mocked(commands.editorialApply).mockResolvedValue({ status: "ok", data: adopted });
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    fireEvent.click(await screen.findByRole("button", { name: "editor.structure.preview" }));
    fireEvent.change(await screen.findByTestId("editor-source-assignment-0"), { target: { value: "old-one" } });
    fireEvent.change(screen.getByTestId("editor-source-assignment-1"), { target: { value: "new" } });
    fireEvent.click(screen.getByRole("button", { name: "editor.structure.plan" }));
    fireEvent.click(await screen.findByRole("checkbox", { name: "editor.structure.confirmOrder" }));
    fireEvent.click(screen.getByRole("button", { name: "editor.structure.adopt" }));
    await waitFor(() => expect(screen.queryByTestId("editor-source-adoption")).not.toBeInTheDocument());
    const nav = screen.getByRole("navigation", { name: "editor.chapters" });
    const chapters = within(nav).getAllByRole("button");
    expect(chapters).toHaveLength(3);
    expect(chapters[0]).toHaveAccessibleName("old-one");
    expect(chapters[1]).toHaveAccessibleName("Inserted");
    expect(chapters[2]).toHaveAccessibleName("retained");
    fireEvent.click(within(nav).getByRole("button", { name: "Inserted" }));
    const content = screen.getByRole("textbox", { name: "editor.translation" });
    expect(content).toHaveAttribute("contenteditable", "true");
    expect(EditorView.findFromDOM(content)!.state.sliceDoc()).toBe("");
    expect(screen.getByTestId("editor-accepted")).toHaveTextContent("editor.notAccepted");
    fireEvent.click(within(nav).getByRole("button", { name: "retained" }));
    expect(screen.getByTestId("editor-retained")).toBeInTheDocument();
    expect(commands.editorialApply).toHaveBeenCalledTimes(1);
    expect(commands.editorialSettle).not.toHaveBeenCalled();
  });

  it("does not attach an old preview response after explicit Refresh replaces the review", async () => {
    let finish!: (value: Awaited<ReturnType<typeof commands.editorialSourcePreview>>) => void;
    vi.mocked(commands.editorialSourcePreview).mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    const refreshed = sourceWorkspace(); refreshed.revision = "new-revision"; refreshed.review!.id = "new-review";
    vi.mocked(commands.editorialSettle).mockResolvedValue({ status: "ok", data: { workspace: refreshed, operation_error: null } });
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    fireEvent.click(await screen.findByRole("button", { name: "editor.structure.preview" }));
    await waitFor(() => expect(commands.editorialSourcePreview).toHaveBeenCalledTimes(1));
    await screen.findByRole("textbox", { name: "editor.translation" });
    await chooseEditorMenuAction(userEvent.setup(), "editor.refresh");
    await waitFor(() => expect(screen.queryByText("editor.structure.loading")).not.toBeInTheDocument());
    await act(async () => { finish({ status: "ok", data: sourcePreview() }); });
    expect(screen.queryByTestId("editor-source-assignment-0")).not.toBeInTheDocument();
    expect(commands.editorialSourcePreview).toHaveBeenCalledTimes(1);
  });
});
