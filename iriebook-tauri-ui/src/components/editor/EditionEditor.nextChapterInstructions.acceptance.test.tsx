import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, events, type EditorWorkspace } from "../../bindings";
import { EditionEditor } from "./EditionEditor";

/**
 * Acceptance for the retired automatic-knowledge workflow: accepting a chapter now moves
 * directly onward from the chapter header ribbon, the last accepted chapter offers no onward
 * action, and the only remaining authorial guidance surface is the Instructions tool with
 * its two manual homes. Presentation-only: the real EditionEditor is driven against command
 * fixtures and no retired knowledge control or command may appear.
 */

function chapter(
  id: string,
  heading: string,
  overrides: Partial<EditorWorkspace["chapters"][number]> = {},
): EditorWorkspace["chapters"][number] {
  const text = `Accepted wording for ${heading}.`;
  return {
    id,
    heading,
    kind: "chapter",
    source: `## ${heading}\nSource text for ${heading}.\n`,
    text,
    saved_text: text,
    saved: true,
    accepted: true,
    edited_since_acceptance: false,
    retained: false,
    retired: false,
    observed_source_differs: false,
    acceptances: [{
      id: "current", accepted_at: "", source_manuscript: "", source: "", translation: "",
    }],
    ...overrides,
  };
}

function workspace(chapters = [chapter("c0", "One"), chapter("c1", "Two")]): EditorWorkspace {
  return {
    requires_reconnect: false,
    edition_id: "edition",
    checkpoint_id: "checkpoint",
    revision: "r1",
    saved_revision: "r1",
    dirty: false,
    review: null,
    source_matches_at_last_refresh: false,
    chapters,
  };
}

function header() {
  return document.querySelector("header")!;
}

function assertNoKnowledgeControls() {
  expect(screen.queryByRole("button", { name: "editor.workflow.knowledge" })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "editor.workflow.generateKnowledge" })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "editor.workflow.reviewKnowledge" })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "editor.workflow.skipKnowledge" })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "editor.workflow.skipToNextChapter" })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "editor.workflow.finishKnowledge" })).not.toBeInTheDocument();
  expect(screen.queryByTestId("knowledge-flow-panel")).not.toBeInTheDocument();
  expect(screen.queryByTestId("knowledge-panel")).not.toBeInTheDocument();
  expect(screen.queryByTestId("knowledge-revision")).not.toBeInTheDocument();
}

describe("direct Next chapter and manual instructions acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("accepts a chapter and moves directly to Next chapter in the header ribbon without a knowledge step", async () => {
    const draft = workspace([
      chapter("c0", "One", {
        accepted: false,
        acceptances: [],
        text: "Reviewed wording.",
        saved_text: "Reviewed wording.",
      }),
      chapter("c1", "Two", {
        accepted: false,
        acceptances: [],
        text: "Second wording.",
        saved_text: "Second wording.",
      }),
    ]);
    draft.revision = "r1";
    const accepted = structuredClone(draft);
    accepted.revision = "r2";
    accepted.chapters[0].accepted = true;
    accepted.chapters[0].acceptances = [{
      id: "current", accepted_at: "", source_manuscript: "", source: "", translation: "",
    }];
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok", data: { type: "opened", workspace: draft },
    });
    vi.mocked(commands.editorialSettle).mockResolvedValue({
      status: "ok", data: { workspace: accepted, operation_error: null },
    });

    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.source" });

    const workflow = screen.getByRole("list", { name: "editor.workflow.title" });
    expect(within(workflow).getAllByRole("listitem")).toHaveLength(3);
    expect(within(workflow).getByRole("button", { name: "editor.workflow.translate" })).toBeInTheDocument();
    expect(within(workflow).getByRole("button", { name: "editor.workflow.review" })).toBeInTheDocument();
    expect(within(workflow).getByRole("button", { name: "editor.workflow.accept" })).toBeInTheDocument();
    assertNoKnowledgeControls();

    fireEvent.click(screen.getByRole("button", { name: "editor.accept" }));
    await waitFor(() => expect(commands.editorialSettle).toHaveBeenCalledWith(
      expect.objectContaining({ intent: { type: "accept", chapter_id: "c0" } }),
      "/library",
    ));

    expect(await screen.findByTestId("editor-accepted")).toHaveTextContent("editor.accepted");
    expect(screen.getByTestId("chapter-workflow-hint")).toHaveTextContent("editor.workflow.done");
    const onward = await screen.findByRole("button", { name: "editor.workflow.nextChapter" });
    expect(onward).toHaveClass("bg-primary");
    expect(header()).toContainElement(onward);
    expect(screen.getAllByRole("button", { name: "editor.workflow.nextChapter" })).toHaveLength(1);
    expect(screen.queryByRole("button", { name: "editor.nextChapter" })).not.toBeInTheDocument();
    assertNoKnowledgeControls();

    fireEvent.click(onward);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Two" })).toHaveAttribute("aria-current", "page"));
    expect(header()).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "editor.workflow.nextChapter" })).not.toBeInTheDocument();
    assertNoKnowledgeControls();
  });

  it("keeps the single primary Next chapter action in the ribbon while the Instructions tool is open", async () => {
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok", data: { type: "opened", workspace: workspace() },
    });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.source" });

    const onward = await screen.findByRole("button", { name: "editor.workflow.nextChapter" });
    expect(onward).toHaveClass("bg-primary");
    expect(header()).toContainElement(onward);

    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.toolsTab.instructions" }), { button: 0 });
    const panel = await screen.findByTestId("instructions-panel");
    expect(panel).toBeVisible();
    expect(within(panel).getByTestId("manual-instructions-book")).toBeVisible();
    expect(within(panel).getByTestId("manual-instructions-edition")).toBeVisible();
    expect(commands.translationInstructionsView).toHaveBeenCalledWith(
      "/edition/manuscript.md", "/library",
    );
    expect(within(header()).getByRole("button", { name: "editor.workflow.nextChapter" })).toBe(onward);
    expect(screen.getAllByRole("button", { name: "editor.workflow.nextChapter" })).toHaveLength(1);
    assertNoKnowledgeControls();

    fireEvent.click(onward);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Two" })).toHaveAttribute("aria-current", "page"));
    expect(screen.getByRole("tab", { name: "editor.manuscript" })).toHaveAttribute("aria-selected", "true");
    expect(screen.queryByRole("button", { name: "editor.workflow.nextChapter" })).not.toBeInTheDocument();
  });

  it("shows no onward action on the last accepted chapter and offers manual Instructions instead of knowledge", async () => {
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok", data: { type: "opened", workspace: workspace([chapter("c0", "Only")]) },
    });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.source" });

    expect(screen.getByTestId("editor-accepted")).toHaveTextContent("editor.accepted");
    const workflow = screen.getByRole("list", { name: "editor.workflow.title" });
    expect(within(workflow).getAllByRole("listitem")).toHaveLength(3);
    assertNoKnowledgeControls();
    expect(screen.getByRole("button", { name: "editor.nextChapter" })).toBeDisabled();

    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    expect(screen.queryByRole("tab", { name: "editor.toolsTab.knowledge" })).not.toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "editor.toolsTab.instructions" })).toBeInTheDocument();
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.toolsTab.instructions" }), { button: 0 });

    const panel = await screen.findByTestId("instructions-panel");
    expect(panel).toBeVisible();
    expect(screen.getByRole("textbox", { name: "instructions.manualInstructions.book" })).toBeVisible();
    expect(screen.getByRole("textbox", { name: "instructions.manualInstructions.edition" })).toBeVisible();
    await waitFor(() =>
      expect(commands.translationInstructionsView).toHaveBeenCalledWith(
        "/edition/manuscript.md", "/library",
      ));
    assertNoKnowledgeControls();
  });

  it("keeps the compact header arrow for a retired chapter and never exposes retired knowledge controls", async () => {
    const ws = workspace([
      chapter("c0", "One", { retired: true }),
      chapter("c1", "Two"),
    ]);
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok", data: { type: "opened", workspace: ws },
    });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.source" });

    const compact = screen.getByRole("button", { name: "editor.nextChapter" });
    expect(compact).toBeEnabled();
    expect(screen.queryByRole("button", { name: "editor.workflow.nextChapter" })).not.toBeInTheDocument();
    assertNoKnowledgeControls();
  });

  it("exposes manual instruction commands only and no retired knowledge commands or events", () => {
    const retiredCommands = [
      "translationGenerationSetKnowledgeBefore",
      "translationKnowledgeView",
      "translationKnowledgeAdd",
      "translationKnowledgeReplace",
      "translationKnowledgeSetStatus",
      "translationKnowledgeRemove",
      "translationKnowledgeRevisionView",
      "translationKnowledgeRevisionStart",
      "translationKnowledgeRevisionApply",
      "translationKnowledgeRevisionReconcile",
      "translationKnowledgeRevisionCancel",
      "translationKnowledgeImportPreview",
      "translationKnowledgeImportAdopt",
      "translationKnowledgeImportCopyInstructions",
    ];
    for (const name of retiredCommands) {
      expect((commands as Record<string, unknown>)[name]).toBeUndefined();
    }
    for (const name of [
      "knowledgeRevisionProgressEvent",
      "knowledgeRevisionFinishedEvent",
      "knowledgeRevisionFailedEvent",
    ]) {
      expect((events as Record<string, unknown>)[name]).toBeUndefined();
    }
    expect(typeof commands.translationInstructionsView).toBe("function");
    expect(typeof commands.translationInstructionsSave).toBe("function");
  });
});
