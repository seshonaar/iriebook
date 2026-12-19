import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createRef } from "react";
import { EditorView } from "@codemirror/view";
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";
import { commands, events, type AutoTranslationOutcomeView, type EditorWorkspace, type KnowledgeRevisionRecordView } from "../../bindings";
import { chooseEditorMenuAction } from "../../test/editorMenu";
import { setManuscriptFontSize, setManuscriptTheme, setScrollSync } from "./manuscriptPreferences";
import { EditionEditor, type EditionEditorActions } from "./EditionEditor";

function fixture(): EditorWorkspace {
  return { requires_reconnect: false, edition_id: "edition", checkpoint_id: "checkpoint", revision: "r1", saved_revision: "r1", dirty: false,
    review: null, source_matches_at_last_refresh: false,
    chapters: ["One", "Two"].map((heading, index) => ({ id: `c${index}`, heading, kind: "chapter", source: `## ${heading}\r\nSource 🦇\r\n`, text: "", saved_text: "",
      saved: true, accepted: false, edited_since_acceptance: false, retained: index === 1, retired: false, observed_source_differs: index === 0, acceptances: [] })) };
}

describe("mounted bilingual chapter presentation", () => {
  beforeEach(() => { vi.clearAllMocks(); vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: fixture() } }); });
  afterEach(() => { vi.unstubAllGlobals(); act(() => setScrollSync(true)); });

  it("restores the last selected chapter for each edition and falls back if it was removed", async () => {
    const storage = new Map<string, string>();
    vi.stubGlobal("localStorage", {
      getItem: (key: string) => storage.get(key) ?? null,
      setItem: (key: string, value: string) => storage.set(key, value),
    });
    const open = (path: string) => render(<EditionEditor bookPath={path} active />);
    const first = open("/edition/manuscript.md");
    await screen.findByRole("textbox", { name: "editor.source" });
    fireEvent.click(screen.getByRole("button", { name: "Two" }));
    first.unmount();

    const other = open("/other/manuscript.md");
    expect(await screen.findByRole("textbox", { name: "editor.source" })).toHaveTextContent("One");
    other.unmount();

    const reopened = open("/edition/manuscript.md");
    expect(await screen.findByRole("textbox", { name: "editor.source" })).toHaveTextContent("Two");
    reopened.unmount();

    const shortened = fixture();
    shortened.chapters.pop();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValueOnce({
      status: "ok", data: { type: "opened", workspace: shortened },
    });
    open("/edition/manuscript.md");
    expect(await screen.findByRole("textbox", { name: "editor.source" })).toHaveTextContent("One");
  });

  it("drafts the metadata chapter with AI but leaves assessment tools to manuscript chapters", async () => {
    const draft = fixture();
    draft.chapters.unshift({
      id: "meta", heading: null, kind: "metadata",
      source: "# Book metadata\n\n## Title\n\nOriginal\n", text: "# Book metadata\n\n## Title\n\nOriginal\n",
      saved_text: "# Book metadata\n\n## Title\n\nOriginal\n",
      saved: true, accepted: false, edited_since_acceptance: false,
      retained: false, retired: false, observed_source_differs: false, acceptances: [],
    });
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: draft } });
    vi.mocked(commands.translationAutoStart).mockResolvedValue({ status: "ok", data: "run-meta" });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.source" });
    expect(screen.getByTestId("chapter-meta")).toHaveTextContent("editor.kind.metadata");
    expect(screen.getByTestId("chapter-workflow-hint")).toHaveTextContent("editor.metadataHint");
    expect(screen.getByTestId("draft-with-ai")).toBeInTheDocument();
    expect(screen.queryByRole("tab", { name: "editor.chapterTools" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "editor.accept" })).toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "editor.workflow.title" })).not.toBeInTheDocument();

    fireEvent.click(screen.getByTestId("draft-with-ai"));
    expect(await screen.findByText("editor.draftWithAi.confirmTitle")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "editor.draftWithAi.confirm" }));
    await waitFor(() => expect(commands.translationAutoStart).toHaveBeenCalledWith({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
      intent: { kind: "draft_chapter", chapter: "meta" },
    }));
  });

  it("refreshes metadata from the original book through the chapter menu", async () => {
    const draft = fixture();
    const meta = {
      id: "meta", heading: null, kind: "metadata" as const,
      source: "# Book metadata\n\n## Title\n\nOriginal\n", text: "# Book metadata\n\n## Title\n\nOriginal\n",
      saved_text: "# Book metadata\n\n## Title\n\nOriginal\n",
      saved: true, accepted: true, edited_since_acceptance: false,
      retained: false, retired: false, observed_source_differs: false,
      acceptances: [{ id: "a", accepted_at: "", source_manuscript: "", source: "", translation: "" }],
    };
    draft.chapters.unshift(meta);
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: draft } });
    vi.mocked(commands.editorialMetadataRefreshPreview).mockResolvedValue({
      status: "ok",
      data: {
        revision: "r1",
        fields: [{ label: "Title", action: "changed", old_source: "Titlu", new_source: "Titlu nou", translation_kept: true }],
      },
    });
    vi.mocked(commands.editorialSettle).mockResolvedValue({
      status: "ok", data: { workspace: draft, operation_error: null },
    });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.source" });
    const user = userEvent.setup();
    await user.click(screen.getByTestId("editor-actions-menu"));
    expect(screen.queryByRole("menuitem", { name: "editor.refresh" })).not.toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "editor.setBefore" })).not.toBeInTheDocument();
    await user.click(await screen.findByRole("menuitem", { name: "editor.metadataRefresh.action" }));

    expect(commands.editorialMetadataRefreshPreview).toHaveBeenCalledWith(
      { edition_id: "edition", expected_revision: "r1" }, "/library",
    );
    const dialog = await screen.findByTestId("metadata-refresh-dialog");
    expect(dialog).toHaveTextContent("Title");
    expect(dialog).toHaveTextContent("editor.metadataRefresh.actionKind.changed");
    expect(dialog).toHaveTextContent("editor.metadataRefresh.kept");
    expect(dialog).toHaveTextContent("Titlu nou");

    fireEvent.click(screen.getByTestId("metadata-refresh-confirm"));
    await waitFor(() => expect(commands.editorialSettle).toHaveBeenCalledWith(
      expect.objectContaining({ intent: { type: "refresh_metadata" } }), "/library",
    ));
  });

  it("does not offer metadata refresh on a manuscript chapter", async () => {
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.source" });
    await userEvent.setup().click(screen.getByTestId("editor-actions-menu"));
    expect(screen.queryByRole("menuitem", { name: "editor.metadataRefresh.action" })).not.toBeInTheDocument();
  });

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
    expect(screen.getByRole("tab", { name: "editor.manuscript" })).toHaveAttribute("aria-selected", "true");
    expect(screen.queryByRole("tab", { name: "editor.toolsTab.translate" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "editor.save" })).not.toHaveClass("bg-primary");
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    expect(screen.getByRole("tab", { name: "editor.toolsTab.translate" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "translation.generation.plan" })).toHaveClass("bg-primary");
    expect(screen.getByRole("button", { name: "translation.generation.start" })).toHaveClass("bg-primary");
    expect(screen.queryByTestId("publication-panel")).not.toBeInTheDocument();
  });

  it("offers a configure link in the tools when the active role has no connection", async () => {
    const openSettings = vi.fn();
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active
      onOpenTranslationSettings={openSettings} />);
    await screen.findByRole("textbox", { name: "editor.source" });
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.chapterTools" }), { button: 0 });

    const hint = await screen.findByTestId("translation-settings-hint");
    expect(hint).toHaveTextContent("translation.settings.missing.translate");
    fireEvent.click(within(hint).getByRole("button", { name: "translation.settings.configure" }));
    expect(openSettings).toHaveBeenCalledTimes(1);
  });

  it("takes Review back to the translation without remounting the manuscript", async () => {
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await screen.findByRole("textbox", { name: "editor.translation" });
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    const workflow = screen.getByRole("list", { name: "editor.workflow.title" });
    fireEvent.click(within(workflow).getByRole("button", { name: "editor.workflow.review" }));
    await waitFor(() => expect(translation).toHaveFocus());
    expect(screen.getByRole("tab", { name: "editor.manuscript" })).toHaveAttribute("aria-selected", "true");
    expect(screen.getByRole("textbox", { name: "editor.translation" })).toBe(translation);
  });

  it.each(["empty", "suggestions", "reconciliation"])("advances after acceptance and knowledge for the current wording (%s)", async mode => {
    const hasChanges = mode === "suggestions";
    const draft = fixture();
    draft.chapters[0].text = "Reviewed wording.";
    const old = { id: "old", accepted_at: "", source_manuscript: "", source: "", translation: "" };
    draft.chapters[0].acceptances = [old];
    draft.chapters[0].edited_since_acceptance = true;
    const accepted = structuredClone(draft);
    accepted.revision = "r2";
    accepted.chapters[0].text = accepted.chapters[0].saved_text = "Reviewed wording. More edits.";
    accepted.chapters[0].accepted = true;
    accepted.chapters[0].edited_since_acceptance = false;
    accepted.chapters[0].acceptances.push({ ...old, id: "current" });
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: draft } });
    vi.mocked(commands.editorialSettle).mockResolvedValue({ status: "ok", data: { workspace: accepted, operation_error: null } });
    const oldRecord: KnowledgeRevisionRecordView = {
      revision: "k1", operation: "op-old", acceptance: "old", status: "applied",
      baseline_knowledge_revision: null, changes: [], decisions: [], applied_knowledge_revision: null,
      reconciled: false, can_review: false,
    };
    const operation = {
      id: "op-current", chapter: "c0", acceptance: "current", status: "completed",
      provider: "deterministic", model: "deterministic/echo", created_at: "", updated_at: "",
      total_batches: 1, completed_batches: 1, failed_batches: [], rejected_batches: [],
      unknown_batches: [], acknowledged_batches: [],
    };
    vi.mocked(commands.translationKnowledgeRevisionView).mockResolvedValue({
      status: "ok", data: { chapter: "c0", operations: [], latest: oldRecord, before_available: true },
    });
    const proposed: KnowledgeRevisionRecordView = {
      ...oldRecord, revision: "k2", operation: operation.id, acceptance: "current", status: "proposed",
      can_review: true,
      changes: hasChanges ? [{
        id: "voice-1", action: "add", category: "authorial_voice", text: "Keep the formal register.",
        source_term: null, preferred: null, rationale: "This wording preserves the tone.", targets: [],
      }] : [],
    };
    const showRecord = (latest: KnowledgeRevisionRecordView) => {
      vi.mocked(commands.translationKnowledgeRevisionView).mockResolvedValue({
        status: "ok", data: { chapter: "c0", operations: [operation], before_available: true, latest },
      });
    };
    vi.mocked(commands.translationKnowledgeRevisionStart).mockImplementation(async () => {
      showRecord(proposed);
      return { status: "ok", data: { state: "planned", operation, message: null, reason: null, summary: null } };
    });
    vi.mocked(commands.translationKnowledgeRevisionApply).mockImplementation(async (_book, _library, _operation, decisions) => {
      if (mode === "reconciliation") {
        return { status: "ok", data: {
          state: "needs_reconciliation", record: proposed, knowledge_revision: null,
          changed: ["knowledge"], conflict_change: null, conflict_target: null,
        } };
      }
      const applied = { ...proposed, revision: "k3", status: hasChanges ? "applied" : "no_change", can_review: false, decisions };
      showRecord(applied);
      return { status: "ok", data: {
        state: applied.status, record: applied, knowledge_revision: hasChanges ? "knowledge-2" : null,
        changed: [], conflict_change: null, conflict_target: null,
      } };
    });
    vi.mocked(commands.translationKnowledgeRevisionReconcile).mockImplementation(async () => {
      const finished = { ...proposed, revision: "k3", status: "no_change", can_review: false };
      showRecord(finished);
      return { status: "ok", data: {
        state: "no_change", record: finished, knowledge_revision: null, changed: [], conflict_change: null, conflict_target: null,
      } };
    });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);

    const accept = await screen.findByRole("button", { name: "editor.workflow.acceptChanges" });
    const translation = EditorView.findFromDOM(screen.getByRole("textbox", { name: "editor.translation" }))!;
    act(() => translation.dispatch({ changes: { from: translation.state.doc.length, insert: " More edits." } }));
    fireEvent.click(accept);
    await waitFor(() => expect(commands.editorialSettle).toHaveBeenCalledWith(
      expect.objectContaining({
        intent: { type: "accept", chapter_id: "c0" },
        edit: { id: "c0", text: "Reviewed wording. More edits." },
      }), "/library",
    ));
    const generate = await screen.findByRole("button", { name: "editor.workflow.generateKnowledge" });
    expect(commands.translationKnowledgeRevisionStart).not.toHaveBeenCalled();
    fireEvent.click(generate);
    await waitFor(() => expect(commands.translationKnowledgeRevisionStart).toHaveBeenCalledWith(
      "/edition/manuscript.md", expect.objectContaining({ chapter: "c0", acceptance: "current" }),
    ));
    if (hasChanges) {
      const keep = await screen.findByRole("button", { name: "editor.workflow.keepKnowledge" });
      expect(screen.getByRole("button", { name: "editor.workflow.saveKnowledge" })).toBeDisabled();
      fireEvent.click(keep);
      fireEvent.click(screen.getByRole("button", { name: "editor.workflow.backToTranslation" }));
      expect(screen.queryByRole("button", { name: "editor.workflow.keepKnowledge" })).not.toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: "editor.workflow.reviewKnowledge" }));
      expect(screen.getByRole("button", { name: "editor.workflow.keepKnowledge" })).toHaveAttribute("aria-pressed", "true");
      fireEvent.click(screen.getByRole("button", { name: "editor.workflow.saveKnowledge" }));
      await waitFor(() => expect(commands.translationKnowledgeRevisionApply).toHaveBeenCalledWith(
        "/edition/manuscript.md", "/library", "op-current", [{ change: "voice-1", accepted: true }],
      ));
    } else {
      expect(await screen.findByText("editor.workflow.noKnowledge")).toBeVisible();
      expect(commands.translationKnowledgeRevisionApply).not.toHaveBeenCalled();
    }
    expect(screen.getByRole("textbox", { name: "editor.translation" })).toBeVisible();
    // Finishing knowledge must offer the onward action where the review happened, not only
    // as an icon in the header. The primary button lives in the open knowledge panel.
    const panel = screen.getByTestId("knowledge-flow-panel");
    const onward = within(panel).getByRole("button", { name: "editor.workflow.nextChapter" });
    expect(onward).toHaveClass("bg-primary");
    expect(screen.getAllByRole("button", { name: "editor.workflow.nextChapter" })).toHaveLength(1);
    // Switching to the tools tab hides the panel, so the header must take the action back.
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    expect(panel).not.toBeVisible();
    const headerOnward = screen.getByRole("button", { name: "editor.workflow.nextChapter" });
    expect(headerOnward).toHaveClass("bg-primary");
    expect(screen.getAllByRole("button", { name: "editor.workflow.nextChapter" })).toHaveLength(1);
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.manuscript" }), { button: 0 });
    expect(panel).toBeVisible();
    const panelOnward = within(panel).getByRole("button", { name: "editor.workflow.nextChapter" });
    expect(panelOnward).toHaveClass("bg-primary");
    expect(screen.getAllByRole("button", { name: "editor.workflow.nextChapter" })).toHaveLength(1);
    fireEvent.click(panelOnward);
    if (!hasChanges) {
      await waitFor(() => expect(commands.translationKnowledgeRevisionApply).toHaveBeenCalledWith(
        "/edition/manuscript.md", "/library", "op-current", [],
      ));
    }
    if (mode === "reconciliation") {
      const reconcile = await screen.findByRole("button", { name: "knowledge.revision.reconcile" });
      expect(screen.getByRole("textbox", { name: "editor.source" })).toHaveTextContent("One");
      fireEvent.click(reconcile);
      await waitFor(() => expect(screen.getByRole("button", { name: "editor.workflow.nextChapter" })).toBeEnabled());
      fireEvent.click(screen.getByRole("button", { name: "editor.workflow.nextChapter" }));
    }
    await waitFor(() => expect(screen.getByRole("textbox", { name: "editor.source" })).toHaveTextContent("Two"));
    fireEvent.click(screen.getByRole("button", { name: "editor.previousChapter" }));
    expect(await screen.findByRole("button", { name: "editor.workflow.nextChapter" })).toBeVisible();
  });

  it("offers Finish knowledge review on the last chapter after knowledge is applied with changes", async () => {
    const accepted = fixture();
    accepted.chapters = [accepted.chapters[0]];
    Object.assign(accepted.chapters[0], {
      text: "Accepted wording.", saved_text: "Accepted wording.", accepted: true,
      acceptances: [{ id: "current", accepted_at: "", source_manuscript: "", source: "", translation: "" }],
    });
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: accepted } });
    const applied: KnowledgeRevisionRecordView = {
      revision: "k2", operation: "op-current", acceptance: "current", status: "applied",
      baseline_knowledge_revision: null,
      changes: [{
        id: "voice-1", action: "add", category: "authorial_voice", text: "Keep the formal register.",
        source_term: null, preferred: null, rationale: "This wording preserves the tone.", targets: [],
      }],
      decisions: [], applied_knowledge_revision: null, reconciled: false, can_review: false,
    };
    vi.mocked(commands.translationKnowledgeRevisionView).mockResolvedValue({
      status: "ok", data: { chapter: "c0", operations: [], latest: applied, before_available: true },
    });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.source" });

    const headerFinish = await screen.findByRole("button", { name: "editor.workflow.finishKnowledge" });
    expect(headerFinish).toHaveClass("bg-primary");
    const workflow = screen.getByRole("list", { name: "editor.workflow.title" });
    fireEvent.click(within(workflow).getByRole("button", { name: "editor.workflow.knowledge" }));
    const panel = screen.getByTestId("knowledge-flow-panel");
    await waitFor(() => expect(panel).toBeVisible());
    expect(within(panel).getByRole("button", { name: "editor.workflow.finishKnowledge" })).toHaveClass("bg-primary");
    expect(screen.getAllByRole("button", { name: "editor.workflow.finishKnowledge" })).toHaveLength(1);

    fireEvent.click(within(panel).getByRole("button", { name: "editor.workflow.backToTranslation" }));
    await waitFor(() => expect(panel).not.toBeVisible());
    expect(screen.getByRole("button", { name: "editor.workflow.finishKnowledge" })).toHaveClass("bg-primary");
    expect(screen.getAllByRole("button", { name: "editor.workflow.finishKnowledge" })).toHaveLength(1);
  });

  it("lets the editor skip knowledge and generate it later after going back", async () => {
    const accepted = fixture();
    Object.assign(accepted.chapters[0], {
      text: "Accepted wording.", accepted: true,
      acceptances: [{ id: "current", accepted_at: "", source_manuscript: "", source: "", translation: "" }],
    });
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: accepted } });
    vi.mocked(commands.translationKnowledgeRevisionView).mockResolvedValue({
      status: "ok", data: { chapter: "c0", operations: [], latest: null, before_available: false },
    });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);

    fireEvent.click(await screen.findByRole("button", { name: "editor.workflow.skipToNextChapter" }));
    expect(screen.getByRole("textbox", { name: "editor.source" })).toHaveTextContent("Two");
    expect(commands.translationKnowledgeRevisionStart).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "editor.previousChapter" }));
    expect(await screen.findByRole("button", { name: "editor.workflow.generateKnowledge" })).toBeVisible();
    expect(screen.getByTestId("editor-accepted")).toHaveTextContent("editor.accepted");
  });

  it("links vertical scroll positions proportionally in both directions only when enabled", async () => {
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    const source = EditorView.findFromDOM(await screen.findByRole("textbox", { name: "editor.source" }))!.scrollDOM;
    const translation = EditorView.findFromDOM(screen.getByRole("textbox", { name: "editor.translation" }))!.scrollDOM;
    Object.defineProperties(source, { scrollHeight: { value: 1000 }, clientHeight: { value: 200 } });
    Object.defineProperties(translation, {
      scrollHeight: { value: 450, configurable: true },
      clientHeight: { value: 250 },
    });
    const scroll = (pane: HTMLElement, top: number) => {
      pane.scrollTop = top;
      fireEvent.scroll(pane);
    };

    expect(screen.queryByRole("switch", { name: "editor.syncScroll" })).not.toBeInTheDocument();
    act(() => setScrollSync(false));
    scroll(source, 400);
    expect(translation.scrollTop).toBe(0);

    act(() => setScrollSync(true));
    scroll(source, 600);
    expect(translation.scrollTop).toBe(150);
    fireEvent.scroll(translation);
    expect(source.scrollTop).toBe(600);
    scroll(translation, 50);
    expect(source.scrollTop).toBe(200);
    scroll(source, 1000);
    expect(translation.scrollTop).toBe(200);

    Object.defineProperty(translation, "scrollHeight", { value: 250 });
    scroll(translation, 0);
    expect(source.scrollTop).toBe(1000);

    Object.defineProperty(translation, "scrollHeight", { value: 450 });
    act(() => setScrollSync(false));
    scroll(translation, 80);
    expect(source.scrollTop).toBe(1000);
  });

  it("keeps both chapter tabs and the same editor in fullscreen, and reopens with saved appearance preferences", async () => {
    const storage = new Map<string, string>();
    vi.stubGlobal("localStorage", {
      getItem: (key: string) => storage.get(key) ?? null,
      setItem: (key: string, value: string) => storage.set(key, value),
    });
    const mounted = render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    const translation = await screen.findByRole("textbox", { name: "editor.translation" });
    const fullscreen = screen.getByRole("button", { name: "editor.enterFullscreen" });
    const dialog = fullscreen.closest("dialog")!;
    // jsdom does not implement the native dialog's top-layer methods.
    dialog.showModal = () => { dialog.open = true; };
    dialog.close = () => { dialog.open = false; };

    fireEvent.click(fullscreen);
    const expanded = screen.getByRole("dialog", { name: "editor.chapterView" });
    expect(expanded).toContainElement(translation);
    expect(within(expanded).queryByRole("switch", { name: "editor.syncScroll" })).not.toBeInTheDocument();
    act(() => setManuscriptFontSize("22"));
    expect(expanded.style.getPropertyValue("--manuscript-font-size")).toBe("22px");
    expect(storage.get("iriebook.manuscript-font-size")).toBe("22");

    act(() => setManuscriptTheme("old-book"));
    expect(translation.closest("section")).toHaveClass("manuscript-old-book");
    expect(within(expanded).getByRole("textbox", { name: "editor.source" }).closest("section")).toHaveClass("manuscript-old-book");

    fireEvent.mouseDown(within(expanded).getByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    expect(within(expanded).getByRole("tab", { name: "editor.toolsTab.translate" })).toBeVisible();
    fireEvent(expanded, new Event("cancel", { cancelable: true }));
    expect(screen.queryByRole("dialog", { name: "editor.chapterView" })).not.toBeInTheDocument();
    expect(fullscreen).toHaveFocus();
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.manuscript" }), { button: 0 });
    expect(screen.getByRole("textbox", { name: "editor.translation" })).toBe(translation);

    mounted.unmount();
    render(<EditionEditor bookPath="/another/manuscript.md" active />);
    const reopenedTranslation = await screen.findByRole("textbox", { name: "editor.translation" });
    expect(reopenedTranslation.closest("dialog")!.style.getPropertyValue("--manuscript-font-size")).toBe("22px");
    expect(reopenedTranslation.closest("section")).toHaveClass("manuscript-old-book");
    act(() => setManuscriptTheme("default"));
    expect(reopenedTranslation.closest("section")).not.toHaveClass("manuscript-old-book");
  });

  it("sets the chapter's completed draft as before from the manuscript header", async () => {
    vi.mocked(commands.translationGenerationSetKnowledgeBefore).mockResolvedValue({ status: "ok", data: null });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);

    await screen.findByRole("textbox", { name: "editor.translation" });
    await chooseEditorMenuAction(userEvent.setup(), "editor.setBefore");

    await waitFor(() => expect(commands.translationGenerationSetKnowledgeBefore).toHaveBeenCalledWith(
      "/edition/manuscript.md",
      "c0",
    ));
    expect(await screen.findByTestId("editor-before-saved")).toHaveTextContent("editor.beforeSaved");
  });

  it("reports why a draft could not be set as before", async () => {
    vi.mocked(commands.translationGenerationSetKnowledgeBefore).mockResolvedValue({
      status: "error",
      error: "This chapter has no completed generated draft to set as before",
    });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);

    await screen.findByRole("textbox", { name: "editor.translation" });
    await chooseEditorMenuAction(userEvent.setup(), "editor.setBefore");

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "This chapter has no completed generated draft to set as before",
    );
    expect(screen.queryByTestId("editor-before-saved")).not.toBeInTheDocument();
  });

  it("drafts the chapter with one confirmed action and leaves acceptance to the editor", async () => {
    const written = fixture();
    written.chapters[0].text = "Existing translation.\n";
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok", data: { type: "opened", workspace: written },
    });
    vi.mocked(commands.translationAutoStart).mockResolvedValue({ status: "ok", data: "run-1" });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);

    fireEvent.click(await screen.findByRole("button", { name: "editor.draftWithAi.action" }));
    expect(await screen.findByText("editor.draftWithAi.confirmTitle")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "editor.draftWithAi.confirm" }));

    await waitFor(() => expect(commands.translationAutoStart).toHaveBeenCalledWith({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
      intent: { kind: "draft_chapter", chapter: "c0" },
    }));
  });

  it("keeps the draft confirmation inside the fullscreen top layer", async () => {
    const written = fixture();
    written.chapters[0].text = "Existing translation.\n";
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok", data: { type: "opened", workspace: written },
    });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    const fullscreen = await screen.findByRole("button", { name: "editor.enterFullscreen" });
    // jsdom does not implement the native dialog's top-layer methods.
    const dialog = fullscreen.closest("dialog")!;
    dialog.showModal = () => { dialog.open = true; };
    dialog.close = () => { dialog.open = false; };

    fireEvent.click(fullscreen);
    fireEvent.click(screen.getByRole("button", { name: "editor.draftWithAi.action" }));

    const title = await screen.findByText("editor.draftWithAi.confirmTitle");
    const workspace = screen.getByRole("dialog", { name: "editor.chapterView" });
    expect(workspace).toContainElement(title);
  });

  it("drafts an empty chapter without asking about a replacement", async () => {
    vi.mocked(commands.translationAutoStart).mockResolvedValue({ status: "ok", data: "run-1" });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);

    fireEvent.click(await screen.findByRole("button", { name: "editor.draftWithAi.action" }));

    await waitFor(() => expect(commands.translationAutoStart).toHaveBeenCalledWith({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
      intent: { kind: "draft_chapter", chapter: "c0" },
    }));
    expect(screen.queryByText("editor.draftWithAi.confirmTitle")).not.toBeInTheDocument();
  });

  it("moves from a fast AI draft to reviewing and accepting its saved text", async () => {
    type Finished = (event: { payload: AutoTranslationOutcomeView }) => void;
    const listeners = new Set<Finished>();
    vi.mocked(events.translationAutoFinishedEvent.listen).mockImplementation(listener => {
      const finished = listener as unknown as Finished;
      listeners.add(finished);
      return Promise.resolve(() => { listeners.delete(finished); });
    });
    const saved = fixture();
    saved.revision = "r2";
    Object.assign(saved.chapters[0], { text: "New AI draft.", saved_text: "New AI draft." });
    vi.mocked(commands.editorialOpen).mockResolvedValue({ status: "ok", data: saved });
    vi.mocked(commands.translationAutoStart).mockImplementation(async () => {
      listeners.forEach(listener => listener({ payload: {
        run_id: "quick-run", book_path: "/edition/manuscript.md", state: "completed", total_candidates: 1,
        accepted_count: 0, applied_count: 1, skipped_count: 0, accepted: [], skipped: [], failed: null, error: null,
        applied: [{ chapter: "c0", heading: "One", state: "applied", message: null }],
      } }));
      return { status: "ok", data: "quick-run" };
    });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);

    fireEvent.click(await screen.findByRole("button", { name: "editor.draftWithAi.action" }));
    await waitFor(() => {
      const translation = screen.getByRole("textbox", { name: "editor.translation" });
      expect(translation).toHaveTextContent("New AI draft.");
      expect(translation).toHaveFocus();
      expect(screen.getByRole("button", { name: "editor.accept" })).toBeEnabled();
    });
    expect(screen.queryByTestId("draft-progress")).not.toBeInTheDocument();
  });

  it("applies an assembled generation draft through the editor save path", async () => {
    const generated = "Generated chapter text.\n";
    vi.mocked(commands.translationGenerationOperations).mockResolvedValue({
      status: "ok",
      data: [{
        id: "operation-1", chapter: "c0", attempt: 1, supersedes: null, status: "completed",
        provider: "deterministic", model: "deterministic/echo",
        created_at: "2026-01-01T00:00:00Z", updated_at: "2026-01-01T00:00:00Z",
        total_batches: 1, completed_batches: 1, resumable_batches: [], failed_batches: [],
        rejected_batches: [], unknown_batches: [], acknowledged_batches: [], knowledge: null,
        batches: [{ index: 0, passage_start: 0, passage_end: 1, estimated_input_tokens: 10, reserved_output_tokens: 5, knowledge: null, state: "completed" }],
      }],
    });
    vi.mocked(commands.translationGenerationAssembled).mockResolvedValue({
      status: "ok",
      data: { operation: "operation-1", chapter: "c0", status: "completed", complete: true,
        text: generated, missing_batches: [], rejected_batches: [] },
    });
    const saved = fixture();
    saved.revision = "r2";
    saved.chapters[0].text = generated;
    saved.chapters[0].saved_text = generated;
    vi.mocked(commands.editorialSettle).mockResolvedValue({
      status: "ok", data: { workspace: saved, operation_error: null },
    });

    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    fireEvent.mouseDown(await screen.findByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    fireEvent.click(await screen.findByRole("button", { name: "translation.generation.result.use" }));
    await waitFor(() => expect(commands.editorialSettle).toHaveBeenCalledWith(
      expect.objectContaining({ edit: { id: "c0", text: generated }, intent: { type: "save" } }),
      "/library",
    ));
    expect(await screen.findByRole("textbox", { name: "editor.translation" })).toHaveTextContent(generated.trim());
  });

  it("keeps editing available during a write and preserves newer input through acknowledgments", async () => {
    let finish!: (value: Awaited<ReturnType<typeof commands.editorialSettle>>) => void;
    vi.mocked(commands.editorialSettle).mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    const content = await screen.findByRole("textbox", { name: "editor.translation" });
    const view = EditorView.findFromDOM(content)!;
    const footer = content.closest("dialog")!.lastElementChild;
    expect(footer).toHaveAttribute("role", "status");
    expect(footer).toBeEmptyDOMElement();
    act(() => view.dispatch({ changes: { from: 0, insert: "First" } }));
    expect(screen.getByText("editor.settleBeforeNavigation").parentElement).toBe(footer);
    expect(screen.getByRole("button", { name: "Two" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "editor.save" }));
    await waitFor(() => expect(commands.editorialSettle).toHaveBeenCalledTimes(1));
    expect(footer).toHaveTextContent("editor.saving");
    expect(content).toHaveAttribute("contenteditable", "true");
    act(() => view.dispatch({ changes: { from: view.state.doc.length, insert: " newer" } }));
    const acknowledged = fixture(); acknowledged.revision = "r2"; acknowledged.chapters[0].text = "First";
    await act(async () => { finish({ status: "ok", data: { workspace: acknowledged, operation_error: null } }); });
    expect(content.closest("dialog")!.lastElementChild).toBe(footer);
    expect(footer).toHaveTextContent("editor.settleBeforeNavigation");
    expect(view.state.sliceDoc()).toBe("First newer");
    expect(screen.getByTestId("editor-saved")).toHaveTextContent("editor.pending");
  });

  it("keeps the book-wide auto run unscoped while Draft with AI stays on the current chapter", async () => {
    vi.mocked(commands.translationAutoStart).mockResolvedValue({ status: "ok", data: "run-book" });
    const actions = createRef<EditionEditorActions>();
    render(<EditionEditor ref={actions} bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.translation" });
    await act(async () => actions.current?.openAutoTranslation());

    const panel = await screen.findByTestId("auto-translation");
    expect(panel).toBeVisible();
    await waitFor(() => expect(commands.translationAutoPreview).toHaveBeenCalledWith({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
      intent: { kind: "translate_remaining", include_existing: false },
    }));
    fireEvent.click(within(panel).getByRole("button", { name: "translation.auto.start" }));
    await waitFor(() => expect(commands.translationAutoStart).toHaveBeenCalledWith({
      book_path: "/edition/manuscript.md",
      library_path: "/library",
      intent: { kind: "translate_remaining", include_existing: false },
    }));
  });

  it("offers the book-wide auto run and reloads after it settles", async () => {
    const finished: Array<(event: { payload: AutoTranslationOutcomeView }) => void> = [];
    (events.translationAutoFinishedEvent.listen as unknown as Mock).mockImplementation(
      (listener: (event: { payload: AutoTranslationOutcomeView }) => void) => {
        finished.push(listener);
        return Promise.resolve(() => {});
      },
    );
    vi.mocked(commands.editorialOpen).mockResolvedValue({ status: "ok", data: fixture() });
    const actions = createRef<EditionEditorActions>();
    render(<EditionEditor ref={actions} bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    const autoPanel = await screen.findByTestId("auto-translation");
    expect(autoPanel).not.toBeVisible();
    await act(async () => actions.current?.openAutoTranslation());
    expect(autoPanel).toBeVisible();
    expect(screen.getByRole("textbox", { name: "editor.translation" })).toBeVisible();
    await waitFor(() => expect(finished.length).toBeGreaterThan(0));
    act(() => finished.forEach(listener => listener({
      payload: {
        run_id: "run-1",
        book_path: "/edition/manuscript.md",
        state: "completed",
        total_candidates: 1,
        accepted_count: 1,
        applied_count: 0,
        skipped_count: 0,
        accepted: [{ chapter: "c0", heading: "One", state: "accepted", message: null }],
        applied: [],
        skipped: [],
        failed: null,
        error: null,
      },
    })));
    await waitFor(() => expect(commands.editorialOpen).toHaveBeenCalledWith("/edition/manuscript.md"));
  });

  it("shows explicit Refresh review evidence rather than silently replacing wording", async () => {
    const refreshed = fixture();
    refreshed.review = { id: "review", source_changed: true, translation_changed: true, saved_state_changed: false,
      observed_revision: "r1", observed_chapters: [], external_source: "New source", external_translation: "Competing external" };
    vi.mocked(commands.editorialSettle).mockResolvedValue({ status: "ok", data: { workspace: refreshed, operation_error: null } });
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    await screen.findByRole("textbox", { name: "editor.translation" });
    await chooseEditorMenuAction(userEvent.setup(), "editor.refresh");
    expect(await screen.findByTestId("editor-review-pending")).toBeInTheDocument();
    expect(screen.getByText("Competing external")).toBeInTheDocument();
    expect(EditorView.findFromDOM(screen.getByRole("textbox", { name: "editor.translation" }))!.state.sliceDoc()).toBe("");
    expect(commands.editorialSettle).toHaveBeenCalledWith(expect.objectContaining({ edit: null, intent: { type: "refresh" } }), null);
  });
});
