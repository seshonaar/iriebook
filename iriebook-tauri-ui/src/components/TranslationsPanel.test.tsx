import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { EditorView } from "@codemirror/view";
import { undo } from "@codemirror/commands";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type BookInfo, type EditorWorkspace } from "../bindings";
import { useAppContext, type AppState } from "../contexts/AppContext";
import { TranslationsPanel } from "./TranslationsPanel";
import { BookList } from "./BookList";

vi.mock("../contexts/AppContext", () => ({ useAppContext: vi.fn() }));

const edition: BookInfo = { path: "/novel/translations/en/manuscript.md", display_name: "English", selected: false, metadata: {}, cover_image_path: null, google_docs_sync_info: null, git_changed_files: [],
  identity: { type: "translation", edition_id: "edition", source_id: "source", name: "English", source_language: "ro", target_language: "en", source_path: "/novel/original.md", issues: [] } };
const original: BookInfo = { ...edition, path: "/novel/original.md", display_name: "Original", identity: { type: "original", source_id: "source", issues: [] } };
const workspace: EditorWorkspace = { requires_reconnect: false, edition_id: "edition", checkpoint_id: "checkpoint", revision: "r1", saved_revision: "r1", dirty: false, review: null, source_matches_at_last_refresh: null,
  chapters: [{ id: "chapter", kind: "chapter", heading: "One", source: "Source", text: "", saved_text: "", saved: true, accepted: false, edited_since_acceptance: false, retained: false, retired: false, observed_source_differs: false, acceptances: [] }] };

describe("Translations active-book presentation", () => {
  beforeEach(() => { vi.clearAllMocks(); vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace } }); });

  it("creates from a source chosen in Translations when the library has no editions yet", async () => {
    const dispatch = vi.fn();
    const other = { ...original, path: "/novel/other.md", display_name: "Other", metadata: { language: "fr" } };
    const books = [original, other, edition];
    vi.mocked(useAppContext).mockReturnValue({ state: { books: [original, other], viewedBookIndex: null,
      selectedFolder: "/novel", activeTab: "translations" } as AppState, dispatch });
    vi.mocked(commands.createTranslationEdition).mockResolvedValue({ status: "ok", data: { books, created_path: edition.path } });
    render(<TranslationsPanel />);

    fireEvent.click(screen.getByRole("button", { name: "books.edition.create" }));
    fireEvent.change(screen.getByRole("combobox", { name: "books.edition.source" }), { target: { value: other.path } });
    expect(screen.getByLabelText("books.edition.sourceLanguage")).toHaveValue("fr");
    for (const [field, value] of [["name", "English"], ["targetLanguage", "en"]]) {
      fireEvent.change(screen.getByLabelText(`books.edition.${field}`), { target: { value } });
    }
    fireEvent.click(screen.getByRole("button", { name: "books.edition.confirm" }));

    await waitFor(() => expect(dispatch).toHaveBeenCalledWith({ type: "SET_BOOKS", payload: books, openPath: edition.path }));
    expect(commands.createTranslationEdition).toHaveBeenCalledWith(other.path, {
      name: "English", source_language: "fr", target_language: "en",
    });
  });

  it("does not show edition creation in Books even with an original selected", async () => {
    vi.mocked(useAppContext).mockReturnValue({ state: { books: [original], viewedBookIndex: 0,
      selectedFolder: "/novel", activeTab: "books" } as AppState, dispatch: vi.fn() });
    await act(async () => { render(<BookList />); });
    expect(screen.queryByRole("button", { name: "books.edition.create" })).not.toBeInTheDocument();
  });

  it("dispatches shared active-book selection without changing processing checkboxes", () => {
    const dispatch = vi.fn();
    vi.mocked(useAppContext).mockReturnValue({ state: { books: [original, edition], viewedBookIndex: 0, activeTab: "translations" } as AppState, dispatch });
    render(<TranslationsPanel />);
    const picker = screen.getByRole("combobox", { name: "editor.activeBook" });
    expect(within(picker).queryByRole("option", { name: "Original" })).not.toBeInTheDocument();
    expect(within(picker).getByRole("option", { name: "English" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "English" })).not.toBeInTheDocument();
    expect(screen.queryByText("editor.chooseEdition")).not.toBeInTheDocument();
    fireEvent.change(picker, { target: { value: "1" } });
    expect(dispatch).toHaveBeenCalledTimes(1);
    expect(dispatch).toHaveBeenCalledWith({ type: "SET_VIEWED_BOOK", payload: 1 });
    expect(edition.selected).toBe(false);
    expect(commands.editorialInspectOpen).not.toHaveBeenCalled();
  });

  it("separates workspace controls from active-book controls", async () => {
    vi.mocked(useAppContext).mockReturnValue({ state: { books: [original, edition], viewedBookIndex: 1,
      selectedFolder: "/novel", activeTab: "translations" } as AppState, dispatch: vi.fn() });
    render(<TranslationsPanel />);
    await screen.findByRole("textbox", { name: "editor.translation" });
    const workspace = screen.getByRole("region", { name: "editor.workspaceTitle" });
    const active = screen.getByRole("region", { name: "editor.activeBook" });
    expect(within(workspace).getByRole("button", { name: "books.edition.create" })).toBeInTheDocument();
    expect(within(workspace).getByRole("button", { name: "translation.settings.open" })).toBeInTheDocument();
    expect(within(active).getByRole("combobox", { name: "editor.activeBook" })).toBeInTheDocument();
    const actions = within(active).getByTestId("active-book-actions");
    expect(actions).toHaveClass("ml-auto");
    expect(within(actions).getByTestId("book-setup-open")).toBeInTheDocument();
    expect(within(actions).getByTestId("auto-translate")).toBeInTheDocument();
    expect(within(actions).getByTestId("validate-structure")).toBeInTheDocument();
  });

  it("opens book setup from the active-book controls", async () => {
    vi.mocked(useAppContext).mockReturnValue({ state: { books: [original, edition], viewedBookIndex: 1,
      selectedFolder: "/novel", activeTab: "translations" } as AppState, dispatch: vi.fn() });
    render(<TranslationsPanel />);
    await screen.findByRole("textbox", { name: "editor.translation" });
    expect(screen.getByTestId("companion-panel")).not.toBeVisible();
    fireEvent.click(screen.getByTestId("book-setup-open"));
    expect(await screen.findByTestId("companion-panel")).toBeVisible();
  });

  it("opens the auto-translate surface from the active-book controls", async () => {
    vi.mocked(useAppContext).mockReturnValue({ state: { books: [original, edition], viewedBookIndex: 1,
      selectedFolder: "/novel", activeTab: "translations" } as AppState, dispatch: vi.fn() });
    render(<TranslationsPanel />);
    await screen.findByRole("textbox", { name: "editor.translation" });
    expect(screen.getByTestId("auto-translation")).not.toBeVisible();
    fireEvent.click(screen.getByTestId("auto-translate"));
    expect(await screen.findByTestId("auto-translation")).toBeVisible();
  });

  it("offers book-level structure validation beside the active-book commands", async () => {
    vi.mocked(useAppContext).mockReturnValue({ state: { books: [original, edition], viewedBookIndex: 1,
      selectedFolder: "/novel", activeTab: "translations" } as AppState, dispatch: vi.fn() });
    render(<TranslationsPanel />);
    await screen.findByRole("textbox", { name: "editor.translation" });
    fireEvent.click(screen.getByTestId("validate-structure"));
    await waitFor(() => expect(commands.translationStructureValidation).toHaveBeenCalled());
  });

  it("opens machine-local translation settings from the workspace header", async () => {
    vi.mocked(useAppContext).mockReturnValue({ state: { books: [original, edition], viewedBookIndex: 1,
      selectedFolder: "/novel", activeTab: "translations" } as AppState, dispatch: vi.fn() });
    render(<TranslationsPanel />);

    expect(screen.queryByTestId("connections-disclosure")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "translation.settings.open" }));

    expect(await screen.findByRole("heading", { name: "translation.settings.title" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "translation.settings.tab.appearance" })).toHaveAttribute("aria-selected", "true");
    expect(screen.getByRole("switch", { name: "editor.syncScroll" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "editor.fontSize" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "editor.manuscriptTheme.label" })).toBeInTheDocument();
    expect(screen.queryByTestId("connections-section")).not.toBeInTheDocument();
    expect(commands.translationConnectionsView).not.toHaveBeenCalled();

    fireEvent.mouseDown(screen.getByRole("tab", { name: "translation.settings.tab.connections" }), { button: 0 });
    expect(await screen.findByTestId("connections-section")).toBeInTheDocument();
    expect(screen.queryByText("translation.connections.machineLocal")).not.toBeInTheDocument();
    expect(commands.translationConnectionsView).toHaveBeenCalled();
  });

  it("retains live widget input/history across tabs, active books, and temporary rescans", async () => {
    const dispatch = vi.fn();
    const state = { selectedFolder: "/library", books: [original, edition], viewedBookIndex: 1, activeTab: "translations" } as AppState;
    vi.mocked(useAppContext).mockImplementation(() => ({ state, dispatch }));
    const { rerender } = render(<TranslationsPanel />);
    const view = EditorView.findFromDOM(await screen.findByRole("textbox", { name: "editor.translation" }))!;
    act(() => view.dispatch({ changes: { from: 0, insert: "Pending 🦇\r\n" } }));
    state.activeTab = "books"; state.viewedBookIndex = 0;
    rerender(<TranslationsPanel />);
    state.books = [original];
    rerender(<TranslationsPanel />);
    expect(view.dom.isConnected).toBe(true);
    state.books = [original, edition]; state.viewedBookIndex = 1; state.activeTab = "translations";
    rerender(<TranslationsPanel />);
    await waitFor(() => expect(screen.getByRole("textbox", { name: "editor.translation" })).toBe(view.contentDOM));
    expect(view.state.sliceDoc()).toBe("Pending 🦇\r\n");
    expect(commands.editorialInspectOpen).toHaveBeenCalledTimes(1);
    expect(edition.selected).toBe(false);
  });

  it("keeps the original widget and undo across library departure and explicit reconnect", async () => {
    const state = { selectedFolder: "/library", books: [original, edition], viewedBookIndex: 1, activeTab: "translations" } as AppState;
    vi.mocked(useAppContext).mockImplementation(() => ({ state, dispatch: vi.fn() }));
    const { rerender } = render(<TranslationsPanel />);
    const view = EditorView.findFromDOM(await screen.findByRole("textbox", { name: "editor.translation" }))!;
    act(() => view.dispatch({ changes: { from: 0, insert: "Newer local wording" } }));
    state.selectedFolder = "/other"; state.books = []; state.viewedBookIndex = null;
    rerender(<TranslationsPanel />);
    expect(view.dom.isConnected).toBe(true);
    state.selectedFolder = "/library"; state.books = [original, edition]; state.viewedBookIndex = 1;
    rerender(<TranslationsPanel />);
    expect(screen.getByRole("button", { name: "editor.save" })).toBeDisabled();
    vi.mocked(commands.editorialReconnect).mockResolvedValue({ status: "ok", data: workspace });
    fireEvent.click(screen.getByRole("button", { name: "editor.connection.reconnect" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "editor.save" })).not.toBeDisabled());
    expect(screen.getByRole("textbox", { name: "editor.translation" })).toBe(view.contentDOM);
    expect(view.state.sliceDoc()).toBe("Newer local wording");
    act(() => { expect(undo(view)).toBe(true); });
    expect(view.state.sliceDoc()).toBe("");
    expect(commands.editorialInspectOpen).toHaveBeenCalledTimes(1);
    expect(commands.editorialResume).not.toHaveBeenCalled();
    expect(commands.editorialSettle).not.toHaveBeenCalled();
  });
});
