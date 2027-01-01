import { act, createRef } from "react";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  commands,
  events,
  type AutoTranslationPreviewView,
  type EditorWorkspace,
} from "../../bindings";
import { EditionEditor, type EditionEditorActions } from "./EditionEditor";

/**
 * Acceptance for Draft with AI refreshing its preview against the current
 * translator connection (production b0b7f14, docs
 * docs/translation-connections.md and docs/translation-editor-workflow.md).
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
    chapters: [{
      id: "c0",
      heading: "One",
      kind: "chapter",
      source: "## One\r\nSource text.\r\n",
      text: "",
      saved_text: "",
      saved: true,
      accepted: false,
      edited_since_acceptance: false,
      retained: false,
      retired: false,
      observed_source_differs: false,
      acceptances: [],
    }],
  };
}

function preview(provider: string, model: string): AutoTranslationPreviewView {
  const chapter = {
    id: "c0",
    heading: "One",
    position: 1,
    action: "plan",
    acceptance: "not_accepted",
    has_text: false,
    source_empty: false,
    operation: null,
    operation_status: null,
    detail: null,
  };
  return {
    total_chapters: 1,
    candidates: 1,
    accepted_current: 0,
    retired: 0,
    empty: 0,
    skipped_existing: 0,
    blocked: 0,
    reusable_completed: 0,
    resumable: 0,
    needs_plan: 1,
    dirty: false,
    active_review: false,
    requires_reconnect: false,
    provider,
    model,
    connection_error: null,
    block_code: null,
    block_reason: null,
    can_start: true,
    chapters: [chapter],
  };
}

describe("Draft with AI current connection acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok",
      data: { type: "opened", workspace: workspace() },
    });
    vi.mocked(commands.translationAutoPreview).mockResolvedValue({
      status: "ok",
      data: preview("open_code_go", "stale/model"),
    });
    vi.mocked(commands.translationAutoStart).mockResolvedValue({
      status: "ok",
      data: "run-draft",
    });
    vi.mocked(commands.translationAutoCancel).mockResolvedValue({
      status: "ok",
      data: null,
    });
    vi.mocked(commands.translationAutoStatus).mockResolvedValue({
      status: "ok",
      data: null,
    });
    vi.mocked(events.translationAutoProgressEvent.listen).mockImplementation(
      () => Promise.resolve(() => {}),
    );
    vi.mocked(events.translationAutoFinishedEvent.listen).mockImplementation(
      () => Promise.resolve(() => {}),
    );
    vi.mocked(events.translationAutoFailedEvent.listen).mockImplementation(
      () => Promise.resolve(() => {}),
    );
  });

  it("refreshes chapter and book previews when connection settings change and starts a fresh chapter draft", async () => {
    let current = { provider: "open_code_go", model: "stale/model" };
    vi.mocked(commands.translationAutoPreview).mockImplementation(async () => ({
      status: "ok",
      data: preview(current.provider, current.model),
    }));
    const actions = createRef<EditionEditorActions>();
    const { rerender } = render(
      <EditionEditor
        ref={actions}
        bookPath="/edition/manuscript.md"
        libraryPath="/library"
        active
        settingsRevision={0}
      />,
    );
    await screen.findByRole("textbox", { name: "editor.translation" });
    const count = (kind: "draft_chapter" | "translate_remaining") =>
      vi.mocked(commands.translationAutoPreview).mock.calls.filter(
        ([request]) => request.intent.kind === kind,
      ).length;
    await waitFor(() => expect(count("draft_chapter")).toBeGreaterThan(0));
    await waitFor(() => expect(count("translate_remaining")).toBeGreaterThan(0));

    const chapterBefore = count("draft_chapter");
    const bookBefore = count("translate_remaining");
    current = { provider: "deterministic", model: "configured/current-model" };
    rerender(
      <EditionEditor
        ref={actions}
        bookPath="/edition/manuscript.md"
        libraryPath="/library"
        active
        settingsRevision={1}
      />,
    );
    await waitFor(() => expect(count("draft_chapter")).toBeGreaterThan(chapterBefore), {
      timeout: 2500,
    });
    await waitFor(() => expect(count("translate_remaining")).toBeGreaterThan(bookBefore), {
      timeout: 2500,
    });
    const calls = vi.mocked(commands.translationAutoPreview).mock.calls;
    expect(calls[calls.length - 1]?.[0]).toMatchObject({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
    });

    await act(async () => actions.current?.openAutoTranslation());
    const panel = await screen.findByTestId("auto-translation");
    await waitFor(() => expect(panel).toBeVisible());

    fireEvent.click(screen.getByTestId("draft-with-ai"));
    await waitFor(() => expect(commands.translationAutoStart).toHaveBeenCalledWith({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
      intent: { kind: "draft_chapter", chapter: "c0" },
    }));
  });
});
