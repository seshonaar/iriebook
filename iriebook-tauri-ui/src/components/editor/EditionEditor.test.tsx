import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { EditorView } from "@codemirror/view";
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";
import { commands, events, type AutoTranslationOutcomeView, type EditorWorkspace } from "../../bindings";
import { EditionEditor } from "./EditionEditor";

function fixture(): EditorWorkspace {
  return { requires_reconnect: false, edition_id: "edition", checkpoint_id: "checkpoint", revision: "r1", saved_revision: "r1", dirty: false,
    review: null, source_matches_at_last_refresh: false,
    chapters: ["One", "Two"].map((heading, index) => ({ id: `c${index}`, heading, kind: "chapter", source: `## ${heading}\r\nSource 🦇\r\n`, text: "", saved_text: "",
      saved: true, accepted: false, edited_since_acceptance: false, retained: index === 1, retired: false, observed_source_differs: index === 0, acceptances: [] })) };
}

describe("mounted bilingual chapter presentation", () => {
  beforeEach(() => { vi.clearAllMocks(); vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: fixture() } }); });
  afterEach(() => vi.unstubAllGlobals());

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
    expect(screen.getByRole("button", { name: "editor.save" })).toHaveClass("bg-primary");
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    expect(screen.getByRole("tab", { name: "editor.toolsTab.translate" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "translation.generation.plan" })).toHaveClass("bg-primary");
    expect(screen.getByRole("button", { name: "translation.generation.start" })).toHaveClass("bg-primary");
    expect(screen.queryByTestId("publication-panel")).not.toBeInTheDocument();
  });

  it("moves keyboard focus to the chosen chapter tool without remounting the manuscript", async () => {
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    const translation = await screen.findByRole("textbox", { name: "editor.translation" });
    const workflow = screen.getByRole("list", { name: "editor.workflow.title" });
    fireEvent.click(within(workflow).getByRole("button", { name: "editor.workflow.review" }));
    const review = screen.getByRole("tab", { name: "editor.toolsTab.assess" });
    await waitFor(() => expect(review).toHaveFocus());
    expect(review).toHaveAttribute("aria-selected", "true");
    expect(screen.getByRole("tab", { name: "editor.chapterTools" })).toHaveAttribute("aria-selected", "true");
    expect(screen.queryByRole("textbox", { name: "editor.translation" })).not.toBeInTheDocument();
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.manuscript" }), { button: 0 });
    expect(screen.getByRole("textbox", { name: "editor.translation" })).toBe(translation);
  });

  it("links vertical scroll positions proportionally in both directions only when enabled", async () => {
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    const source = EditorView.findFromDOM(await screen.findByRole("textbox", { name: "editor.source" }))!.scrollDOM;
    const translation = EditorView.findFromDOM(screen.getByRole("textbox", { name: "editor.translation" }))!.scrollDOM;
    const toggle = screen.getByRole("switch", { name: "editor.syncScroll" });
    Object.defineProperties(source, { scrollHeight: { value: 1000 }, clientHeight: { value: 200 } });
    Object.defineProperties(translation, {
      scrollHeight: { value: 450, configurable: true },
      clientHeight: { value: 250 },
    });
    const scroll = (pane: HTMLElement, top: number) => {
      pane.scrollTop = top;
      fireEvent.scroll(pane);
    };

    expect(toggle).toBeChecked();
    fireEvent.click(toggle);
    scroll(source, 400);
    expect(translation.scrollTop).toBe(0);

    fireEvent.click(toggle);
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
    fireEvent.click(toggle);
    scroll(translation, 80);
    expect(source.scrollTop).toBe(1000);
  });

  it("keeps both chapter tabs and the same editor in fullscreen, and remembers the font size on reopen", async () => {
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
    expect(within(expanded).getByRole("switch", { name: "editor.syncScroll" })).toBeVisible();
    const fontSize = within(expanded).getByRole("combobox", { name: "editor.fontSize" });
    fireEvent.change(fontSize, { target: { value: "22" } });
    expect(expanded.style.getPropertyValue("--manuscript-font-size")).toBe("22px");
    expect(storage.get("iriebook.manuscript-font-size")).toBe("22");

    const theme = within(expanded).getByRole("combobox", { name: "editor.manuscriptTheme.label" });
    expect(theme).toHaveValue("default");
    fireEvent.change(theme, { target: { value: "old-book" } });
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
    expect(await screen.findByRole("combobox", { name: "editor.fontSize" })).toHaveValue("22");
    const reopenedTheme = screen.getByRole("combobox", { name: "editor.manuscriptTheme.label" });
    expect(reopenedTheme).toHaveValue("old-book");
    const reopenedTranslation = screen.getByRole("textbox", { name: "editor.translation" });
    fireEvent.change(reopenedTheme, { target: { value: "default" } });
    expect(reopenedTranslation.closest("section")).not.toHaveClass("manuscript-old-book");
  });

  it("sets the chapter's completed draft as before from the manuscript header", async () => {
    vi.mocked(commands.translationGenerationSetKnowledgeBefore).mockResolvedValue({ status: "ok", data: null });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);

    const button = await screen.findByRole("button", { name: "editor.setBefore" });
    fireEvent.click(button);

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

    fireEvent.click(await screen.findByRole("button", { name: "editor.setBefore" }));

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
      include_existing: true,
      chapter: "c0",
      accept: false,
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
      include_existing: true,
      chapter: "c0",
      accept: false,
    }));
    expect(screen.queryByText("editor.draftWithAi.confirmTitle")).not.toBeInTheDocument();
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

  it("offers the book-wide auto run and reloads after it settles", async () => {
    const finished: Array<(event: { payload: AutoTranslationOutcomeView }) => void> = [];
    (events.translationAutoFinishedEvent.listen as unknown as Mock).mockImplementation(
      (listener: (event: { payload: AutoTranslationOutcomeView }) => void) => {
        finished.push(listener);
        return Promise.resolve(() => {});
      },
    );
    vi.mocked(commands.editorialOpen).mockResolvedValue({ status: "ok", data: fixture() });
    render(<EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />);
    const autoPanel = await screen.findByTestId("auto-translation");
    const disclosure = autoPanel.closest("details")!;
    expect(disclosure).not.toHaveAttribute("open");
    expect(disclosure.querySelector(":scope > summary")).toHaveTextContent("translation.auto.title");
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
    fireEvent.click(await screen.findByRole("button", { name: "editor.refresh" }));
    expect(await screen.findByTestId("editor-review-pending")).toBeInTheDocument();
    expect(screen.getByText("Competing external")).toBeInTheDocument();
    expect(EditorView.findFromDOM(screen.getByRole("textbox", { name: "editor.translation" }))!.state.sliceDoc()).toBe("");
    expect(commands.editorialSettle).toHaveBeenCalledWith(expect.objectContaining({ edit: null, intent: { type: "refresh" } }), null);
  });
});
