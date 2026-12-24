import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  commands,
  type EditorWorkspace,
  type KnowledgeRevisionRecordView,
  type KnowledgeRevisionView,
} from "../../bindings";
import { EditionEditor } from "./EditionEditor";

/**
 * Acceptance for the chapter-header knowledge onward action, contract
 * docs/translation-editor-workflow.md. Presentation-only: these tests render the real
 * EditionEditor and pin that the single primary onward action lives in the chapter header
 * ribbon, along with its label and the compact-arrow/skip behaviour. Commands are fixtures,
 * not the path under test; no Rust or Tauri boundary moved in this slice.
 */

const change = {
  id: "voice-1",
  action: "add" as const,
  category: "authorial_voice",
  text: "Keep the formal register.",
  source_term: null,
  preferred: null,
  rationale: "This wording preserves the tone.",
  targets: [],
};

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

function operation(chapterId: string) {
  return {
    id: "op-current",
    chapter: chapterId,
    acceptance: "current",
    status: "completed",
    provider: "deterministic",
    model: "deterministic/echo",
    created_at: "",
    updated_at: "",
    total_batches: 1,
    completed_batches: 1,
    failed_batches: [],
    rejected_batches: [],
    unknown_batches: [],
    acknowledged_batches: [],
  };
}

function record(overrides: Partial<KnowledgeRevisionRecordView> = {}): KnowledgeRevisionRecordView {
  return {
    revision: "k1",
    operation: "op-current",
    acceptance: "current",
    status: "applied",
    baseline_knowledge_revision: null,
    changes: [change],
    decisions: [],
    applied_knowledge_revision: null,
    reconciled: false,
    can_review: false,
    ...overrides,
  };
}

function serveKnowledge(latest: KnowledgeRevisionRecordView, chapters = workspace()) {
  vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
    status: "ok", data: { type: "opened", workspace: chapters },
  });
  vi.mocked(commands.translationKnowledgeRevisionView).mockImplementation(async (_book, chapterId) => {
    const view: KnowledgeRevisionView = {
      chapter: chapterId,
      operations: [operation(chapterId)],
      latest,
      before_available: true,
    };
    return { status: "ok", data: view };
  });
}

async function openKnowledgeFromRibbon() {
  const workflow = screen.getByRole("list", { name: "editor.workflow.title" });
  fireEvent.click(within(workflow).getByRole("button", { name: "editor.workflow.knowledge" }));
  const panel = screen.getByTestId("knowledge-flow-panel");
  await waitFor(() => expect(panel).toBeVisible());
  return panel;
}

function header() {
  return document.querySelector("header")!;
}

describe("chapter header onward action acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it.each(["applied", "no_change"] as const)(
    "keeps the single primary Next chapter in the header ribbon when knowledge is %s",
    async status => {
      const ws = workspace();
      serveKnowledge(record({ status, changes: [change], can_review: false }), ws);
      render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
      await screen.findByRole("textbox", { name: "editor.source" });

      const onward = await screen.findByRole("button", { name: "editor.workflow.nextChapter" });
      expect(onward).toHaveClass("bg-primary");
      expect(header()).toContainElement(onward);
      expect(screen.getAllByRole("button", { name: "editor.workflow.nextChapter" })).toHaveLength(1);
      expect(screen.queryByRole("button", { name: "editor.nextChapter" })).not.toBeInTheDocument();

      const panel = await openKnowledgeFromRibbon();
      expect(within(panel).getByTestId("knowledge-revision")).toBeVisible();
      expect(within(panel).queryByRole("button", { name: "editor.workflow.nextChapter" })).not.toBeInTheDocument();
      expect(within(header()).getByRole("button", { name: "editor.workflow.nextChapter" })).toBe(onward);
      expect(screen.getAllByRole("button", { name: "editor.workflow.nextChapter" })).toHaveLength(1);
      expect(screen.queryByRole("button", { name: "editor.nextChapter" })).not.toBeInTheDocument();

      fireEvent.click(onward);
      await waitFor(() => expect(screen.getByRole("button", { name: "Two" })).toHaveAttribute("aria-current", "page"));
      expect(screen.queryByTestId("knowledge-flow-panel")).not.toBeInTheDocument();
    },
  );

  it("offers the primary action in the header ribbon for zero suggestions and completes on click", async () => {
    const ws = workspace();
    const proposed = record({ status: "proposed", changes: [], can_review: true, revision: "k1" });
    const finished = record({ status: "no_change", changes: [], can_review: false, revision: "k2" });
    let latest = proposed;
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok", data: { type: "opened", workspace: ws },
    });
    vi.mocked(commands.translationKnowledgeRevisionView).mockImplementation(async (_book, chapterId) => {
      const view: KnowledgeRevisionView = {
        chapter: chapterId,
        operations: [operation(chapterId)],
        latest,
        before_available: true,
      };
      return { status: "ok", data: view };
    });
    vi.mocked(commands.translationKnowledgeRevisionApply).mockImplementation(async () => {
      latest = finished;
      return {
        status: "ok",
        data: {
          state: "no_change", record: finished, knowledge_revision: null,
          changed: [], conflict_change: null, conflict_target: null,
        },
      };
    });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.source" });

    const ribbon = await screen.findByRole("button", { name: "editor.workflow.nextChapter" });
    expect(ribbon).toHaveClass("bg-primary");
    expect(header()).toContainElement(ribbon);

    const panel = await openKnowledgeFromRibbon();
    expect(within(panel).getByTestId("knowledge-revision")).toBeVisible();
    expect(within(panel).queryByRole("button", { name: "editor.workflow.nextChapter" })).not.toBeInTheDocument();
    expect(within(header()).getByRole("button", { name: "editor.workflow.nextChapter" })).toBe(ribbon);
    expect(screen.getAllByRole("button", { name: "editor.workflow.nextChapter" })).toHaveLength(1);

    fireEvent.click(ribbon);
    await waitFor(() => expect(commands.translationKnowledgeRevisionApply).toHaveBeenCalledWith(
      "/edition/manuscript.md", "/library", "op-current", [],
    ));
    await waitFor(() => expect(screen.getByRole("button", { name: "Two" })).toHaveAttribute("aria-current", "page"));
  });

  it("labels the last-chapter action Finish knowledge review in the header ribbon while the panel is open", async () => {
    const ws = workspace([chapter("c0", "Only")]);
    const proposed = record({ status: "proposed", changes: [], can_review: true, revision: "k1" });
    serveKnowledge(proposed, ws);
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.source" });

    const ribbon = await screen.findByRole("button", { name: "editor.workflow.finishKnowledge" });
    expect(ribbon).toHaveClass("bg-primary");
    expect(header()).toContainElement(ribbon);
    expect(screen.queryByRole("button", { name: "editor.workflow.nextChapter" })).not.toBeInTheDocument();

    const panel = await openKnowledgeFromRibbon();
    expect(within(panel).queryByRole("button", { name: "editor.workflow.finishKnowledge" })).not.toBeInTheDocument();
    expect(within(header()).getByRole("button", { name: "editor.workflow.finishKnowledge" })).toBe(ribbon);
    expect(screen.getAllByRole("button", { name: "editor.workflow.finishKnowledge" })).toHaveLength(1);

    fireEvent.click(within(panel).getByRole("button", { name: "editor.workflow.backToTranslation" }));
    await waitFor(() => expect(panel).not.toBeVisible());
    const restored = screen.getByRole("button", { name: "editor.workflow.finishKnowledge" });
    expect(restored).toBeVisible();
    expect(restored).toHaveClass("bg-primary");
    expect(header()).toContainElement(restored);
    expect(screen.getAllByRole("button", { name: "editor.workflow.finishKnowledge" })).toHaveLength(1);
  });

  it.each(["applied", "no_change"] as const)(
    "offers Finish knowledge review in the header ribbon on the last chapter when knowledge is %s with changes",
    async status => {
      const ws = workspace([chapter("c0", "Only")]);
      serveKnowledge(record({ status, changes: [change], can_review: false }), ws);
      render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
      await screen.findByRole("textbox", { name: "editor.source" });
      await waitFor(() => expect(screen.getByTestId("chapter-workflow-hint")).toHaveTextContent("editor.workflow.done"));

      const finish = await screen.findByRole("button", { name: "editor.workflow.finishKnowledge" });
      expect(finish).toHaveClass("bg-primary");
      expect(header()).toContainElement(finish);
      const panel = await openKnowledgeFromRibbon();
      expect(within(panel).getByTestId("knowledge-revision")).toBeVisible();
      expect(within(panel).queryByRole("button", { name: "editor.workflow.finishKnowledge" })).not.toBeInTheDocument();
      expect(within(header()).getByRole("button", { name: "editor.workflow.finishKnowledge" })).toBe(finish);
      expect(screen.getAllByRole("button", { name: "editor.workflow.finishKnowledge" })).toHaveLength(1);

      fireEvent.click(within(panel).getByRole("button", { name: "editor.workflow.backToTranslation" }));
      await waitFor(() => expect(panel).not.toBeVisible());
      const restored = screen.getByRole("button", { name: "editor.workflow.finishKnowledge" });
      expect(restored).toBeVisible();
      expect(restored).toHaveClass("bg-primary");
      expect(header()).toContainElement(restored);
      expect(screen.getAllByRole("button", { name: "editor.workflow.finishKnowledge" })).toHaveLength(1);
    },
  );

  it("keeps the single primary action in the header ribbon whenever another workspace tab hides the panel", async () => {
    const ws = workspace();
    serveKnowledge(record({ status: "applied", changes: [change] }), ws);
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.source" });
    const onward = await screen.findByRole("button", { name: "editor.workflow.nextChapter" });
    expect(onward).toHaveClass("bg-primary");
    expect(header()).toContainElement(onward);

    const panel = await openKnowledgeFromRibbon();
    expect(within(panel).queryByRole("button", { name: "editor.workflow.nextChapter" })).not.toBeInTheDocument();
    expect(within(header()).getByRole("button", { name: "editor.workflow.nextChapter" })).toBe(onward);

    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    await waitFor(() => expect(panel).not.toBeVisible());
    expect(within(header()).getByRole("button", { name: "editor.workflow.nextChapter" })).toBe(onward);
    expect(screen.getAllByRole("button", { name: "editor.workflow.nextChapter" })).toHaveLength(1);

    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.manuscript" }), { button: 0 });
    await waitFor(() => expect(panel).toBeVisible());
    expect(within(header()).getByRole("button", { name: "editor.workflow.nextChapter" })).toBe(onward);
    expect(within(panel).queryByRole("button", { name: "editor.workflow.nextChapter" })).not.toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "editor.workflow.nextChapter" })).toHaveLength(1);
  });

  it("keeps the compact header arrow and explicit secondary skip while knowledge is pending", async () => {
    const ws = workspace();
    serveKnowledge(record({ status: "proposed", changes: [change], can_review: true, revision: "k1" }), ws);
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.source" });

    const compact = await screen.findByRole("button", { name: "editor.nextChapter" });
    expect(compact).toBeEnabled();
    expect(screen.queryByRole("button", { name: "editor.workflow.nextChapter" })).not.toBeInTheDocument();

    fireEvent.click(await screen.findByRole("button", { name: "editor.workflow.reviewKnowledge" }));
    const panel = screen.getByTestId("knowledge-flow-panel");
    await waitFor(() => expect(panel).toBeVisible());
    expect(within(panel).queryByRole("button", { name: "editor.workflow.nextChapter" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "editor.nextChapter" })).toBeEnabled();

    const skip = screen.getByRole("button", { name: "editor.workflow.skipToNextChapter" });
    expect(skip).toBeVisible();
    expect(skip).not.toHaveClass("bg-primary");
    fireEvent.click(skip);
    await waitFor(() => expect(screen.getByRole("button", { name: "Two" })).toHaveAttribute("aria-current", "page"));
    expect(commands.translationKnowledgeRevisionApply).not.toHaveBeenCalled();
  });

  it("keeps the compact header arrow for a retired chapter even when knowledge is finished", async () => {
    const ws = workspace([chapter("c0", "One", { retired: true }), chapter("c1", "Two")]);
    serveKnowledge(record({ status: "applied", changes: [change] }), ws);
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.source" });
    await waitFor(() => expect(commands.translationKnowledgeRevisionView).toHaveBeenCalled());
    await act(async () => { await Promise.resolve(); });

    const compact = screen.getByRole("button", { name: "editor.nextChapter" });
    expect(compact).toBeEnabled();
    expect(screen.queryByRole("button", { name: "editor.workflow.nextChapter" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "editor.workflow.finishKnowledge" })).not.toBeInTheDocument();
  });
});
