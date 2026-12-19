import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createRef } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  commands,
  events,
  type AutoTranslationPreviewView,
  type AutoTranslationProgressView,
  type EditorWorkspace,
} from "../../bindings";
import { EditionEditor, type EditionEditorActions } from "./EditionEditor";

/**
 * Acceptance for `777a3e5` (closed auto-translation manager intents), contract
 * docs/translation-editor-workflow.md (`9390125`): the book panel selects
 * translate_remaining with only the explicit overwrite choice, Draft with AI selects
 * draft_chapter for the current chapter, and no request carries accept or top-level
 * chapter scope. Supersedes the withdrawn `62aab18`/`5771c4b` scope-only check.
 * Headless UI acceptance against the real EditionEditor with command fixtures.
 */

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
    chapters: ["One", "Two"].map((heading, index) => ({
      id: `c${index}`,
      heading,
      kind: "chapter" as const,
      source: `## ${heading}\r\nSource.\r\n`,
      text: "",
      saved_text: "",
      saved: true,
      accepted: false,
      edited_since_acceptance: false,
      retained: false,
      retired: false,
      observed_source_differs: false,
      acceptances: [],
    })),
  };
}

function chapterPlan(id: string, heading: string, position: number) {
  return {
    id,
    heading,
    position,
    action: "plan",
    acceptance: "not_accepted",
    has_text: false,
    source_empty: false,
    operation: null,
    operation_status: null,
    detail: null,
  };
}

function preview(chapters = [chapterPlan("c0", "One", 1), chapterPlan("c1", "Two", 2)]): AutoTranslationPreviewView {
  return {
    total_chapters: 2,
    candidates: chapters.length,
    accepted_current: 0,
    retired: 0,
    empty: 0,
    skipped_existing: 0,
    blocked: 0,
    reusable_completed: 0,
    resumable: 0,
    needs_plan: chapters.length,
    dirty: false,
    active_review: false,
    requires_reconnect: false,
    provider: "deterministic",
    model: "deterministic/echo",
    connection_error: null,
    block_code: null,
    block_reason: null,
    can_start: true,
    chapters,
  };
}

function progress(overrides: Partial<AutoTranslationProgressView> = {}): AutoTranslationProgressView {
  return {
    run_id: "run-book",
    book_path: "/edition/manuscript.md",
    state: "running",
    stage: "translating",
    chapter: "c1",
    heading: "Two",
    chapter_index: 2,
    total_candidates: 2,
    processed: 1,
    accepted: 0,
    skipped: 0,
    failed: 0,
    total_batches: 2,
    completed_batches: 1,
    operation: "operation-1",
    message: null,
    ...overrides,
  };
}

async function renderEditor() {
  const actions = createRef<EditionEditorActions>();
  render(<EditionEditor ref={actions} bookPath="/edition/manuscript.md" libraryPath="/library" active />);
  await screen.findByRole("textbox", { name: "editor.translation" });
  return actions;
}

async function openAutoPanel(actions: ReturnType<typeof createRef<EditionEditorActions>>) {
  await act(async () => actions.current?.openAutoTranslation());
  const panel = await screen.findByTestId("auto-translation");
  await waitFor(() => expect(panel).toBeVisible());
  return panel;
}

describe("auto-translation scope acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok", data: { type: "opened", workspace: workspace() },
    });
    vi.mocked(commands.translationAutoPreview).mockResolvedValue({ status: "ok", data: preview() });
    vi.mocked(commands.translationAutoStart).mockResolvedValue({ status: "ok", data: "run-book" });
    vi.mocked(commands.translationAutoCancel).mockResolvedValue({ status: "ok", data: null });
    vi.mocked(commands.translationAutoStatus).mockResolvedValue({ status: "ok", data: null });
    vi.mocked(events.translationAutoProgressEvent.listen).mockImplementation(() => Promise.resolve(() => {}));
    vi.mocked(events.translationAutoFinishedEvent.listen).mockImplementation(() => Promise.resolve(() => {}));
    vi.mocked(events.translationAutoFailedEvent.listen).mockImplementation(() => Promise.resolve(() => {}));
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("previews and starts the book-wide panel as translate_remaining with every chapter, even on the second chapter", async () => {
    const scopedOnly = preview([chapterPlan("c1", "Two", 2)]);
    const entireBook = preview();
    vi.mocked(commands.translationAutoPreview).mockImplementation(async request => ({
      status: "ok", data: request.intent.kind === "translate_remaining" ? entireBook : scopedOnly,
    }));
    const actions = await renderEditor();
    fireEvent.click(screen.getByRole("button", { name: "Two" }));
    const panel = await openAutoPanel(actions);

    await waitFor(() => expect(commands.translationAutoPreview).toHaveBeenCalledWith({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
      intent: { kind: "translate_remaining", include_existing: false },
    }));
    const plan = await within(panel).findByTestId("auto-translation-plan");
    expect(plan).toHaveTextContent("One");
    expect(plan).toHaveTextContent("Two");

    fireEvent.click(within(panel).getByRole("button", { name: "translation.auto.start" }));
    await waitFor(() => expect(commands.translationAutoStart).toHaveBeenCalledWith({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
      intent: { kind: "translate_remaining", include_existing: false },
    }));
  });

  it("keeps the overwrite option in the translate_remaining intent carried into the book-wide start", async () => {
    const actions = await renderEditor();
    const panel = await openAutoPanel(actions);
    await waitFor(() => expect(commands.translationAutoPreview).toHaveBeenCalledWith({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
      intent: { kind: "translate_remaining", include_existing: false },
    }));

    fireEvent.click(within(panel).getByRole("checkbox"));
    await waitFor(() => expect(commands.translationAutoPreview).toHaveBeenCalledWith({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
      intent: { kind: "translate_remaining", include_existing: true },
    }));
    await waitFor(() => expect(within(panel).getByRole("button", { name: "translation.auto.start" })).toBeEnabled());
    fireEvent.click(within(panel).getByRole("button", { name: "translation.auto.start" }));
    await waitFor(() => expect(commands.translationAutoStart).toHaveBeenCalledWith({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
      intent: { kind: "translate_remaining", include_existing: true },
    }));
  });

  it("keeps Draft with AI selecting the draft_chapter intent for the selected chapter", async () => {
    const actions = await renderEditor();
    fireEvent.click(screen.getByRole("button", { name: "Two" }));
    await waitFor(() => expect(commands.translationAutoPreview).toHaveBeenCalledWith({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
      intent: { kind: "draft_chapter", chapter: "c1" },
    }));
    fireEvent.click(await screen.findByRole("button", { name: "editor.draftWithAi.action" }));

    await waitFor(() => expect(commands.translationAutoStart).toHaveBeenCalledWith({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
      intent: { kind: "draft_chapter", chapter: "c1" },
    }));
    expect(commands.translationAutoStart).toHaveBeenCalledTimes(1);
    expect(actions.current).not.toBeNull();
  });

  it("shows shared live progress and working stop in both surfaces and surfaces shared errors", async () => {
    const progressListeners: Array<(event: { payload: AutoTranslationProgressView }) => void> = [];
    const failedListeners: Array<(event: { payload: { book_path: string; error: string } }) => void> = [];
    vi.mocked(events.translationAutoProgressEvent.listen).mockImplementation(listener => {
      progressListeners.push(listener as unknown as (event: { payload: AutoTranslationProgressView }) => void);
      return Promise.resolve(() => {});
    });
    vi.mocked(events.translationAutoFailedEvent.listen).mockImplementation(listener => {
      failedListeners.push(listener as unknown as (event: { payload: { book_path: string; error: string } }) => void);
      return Promise.resolve(() => {});
    });
    const actions = await renderEditor();
    await waitFor(() => expect(progressListeners.length).toBeGreaterThanOrEqual(2));
    await waitFor(() => expect(failedListeners.length).toBeGreaterThanOrEqual(2));
    const panel = await openAutoPanel(actions);

    act(() => progressListeners.forEach(listener => listener({ payload: progress() })));

    expect(await screen.findByTestId("draft-progress")).toHaveTextContent("translation.auto.stage.translating");
    expect(screen.getByTestId("draft-progress")).toHaveTextContent("Two");
    expect(within(panel).getByTestId("auto-translation-progress")).toHaveTextContent("1/2");
    expect(screen.getByRole("button", { name: "editor.draftWithAi.stop" })).toBeVisible();
    expect(within(panel).getByRole("button", { name: "translation.auto.stop" })).toBeVisible();

    fireEvent.click(screen.getByRole("button", { name: "editor.draftWithAi.stop" }));
    await waitFor(() => expect(commands.translationAutoCancel).toHaveBeenCalledWith(
      "/edition/manuscript.md", "run-book",
    ));
    fireEvent.click(within(panel).getByRole("button", { name: "translation.auto.stop" }));
    await waitFor(() => expect(commands.translationAutoCancel).toHaveBeenCalledTimes(2));

    act(() => failedListeners.forEach(listener => listener({
      payload: { book_path: "/edition/manuscript.md", error: "provider unavailable" },
    })));
    expect(await screen.findByTestId("draft-error")).toHaveTextContent("provider unavailable");
    expect(within(panel).getByRole("alert")).toHaveTextContent("provider unavailable");
  });
});
