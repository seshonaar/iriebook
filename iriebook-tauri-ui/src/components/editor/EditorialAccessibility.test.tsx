import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { EditorView } from "@codemirror/view";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorWorkspace } from "../../bindings";
import { useAppContext } from "../../contexts/AppContext";
import { chooseEditorMenuAction } from "../../test/editorMenu";
import { sourceWorkspace } from "../../test/editorialSourceFixtures";
import { EditionEditor } from "./EditionEditor";
import { TranslationsPanel } from "../TranslationsPanel";

vi.mock("../../contexts/AppContext", () => ({ useAppContext: vi.fn() }));

const edition = { path: "/library/editions/live-en/manuscript.md", display_name: "Live", selected: false,
  metadata: {}, cover_image_path: null, google_docs_sync_info: null, git_changed_files: [],
  identity: { type: "translation", edition_id: "edition", source_id: "source", name: "Live",
    source_language: "ro", target_language: "en", source_path: "/library/source.md", issues: [] } };

function workspace(): EditorWorkspace {
  const value = sourceWorkspace(); value.review = null;
  value.source_matches_at_last_refresh = false;
  return value;
}

describe("editorial surface suitability and accessibility", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace: workspace() } });
  });

  it("exposes labelled source and translation panes with read-only source semantics", async () => {
    render(<EditionEditor bookPath="/library/editions/live-en/manuscript.md" libraryPath="/library" active />);
    const source = await screen.findByRole("textbox", { name: "editor.source" });
    const translation = screen.getByRole("textbox", { name: "editor.translation" });
    expect(source.getAttribute("aria-readonly")).toBe("true");
    expect(translation.getAttribute("aria-readonly")).toBe("false");
    expect(source.getAttribute("tabindex")).toBe("0");
    expect(translation.getAttribute("tabindex")).toBe("0");
    for (const name of ["editor.undo", "editor.redo", "editor.search"]) {
      expect(within(screen.getByRole("region", { name: "editor.source" })).getAllByRole("button", { name }).length).toBe(1);
    }
    expect(within(screen.getByRole("region", { name: "editor.source" }))
      .getByRole("button", { name: "editor.undo" })).toBeDisabled();
  });

  it("marks the current chapter and announces durable status in a live region", async () => {
    render(<EditionEditor bookPath="/library/editions/live-en/manuscript.md" libraryPath="/library" active />);
    const nav = await screen.findByRole("navigation", { name: "editor.chapters" });
    const current = within(nav).getAllByRole("button").filter(button => button.getAttribute("aria-current") === "page");
    expect(current).toHaveLength(1);
    const status = screen.getAllByRole("status").find(node => node.getAttribute("aria-live") === "polite");
    expect(status).toBeDefined();
    expect(within(status!).getByTestId("editor-saved")).toBeInTheDocument();
    expect(screen.getByTestId("editor-source-stale")).toBeInTheDocument();
  });

  it("keeps durable actions disabled and keyboard-unreachable-by-click while ownership is under review", async () => {
    const observed = { workspace: workspace(), requires_resume: false, recovery_required: false };
    vi.mocked(commands.editorialInspectStatus).mockResolvedValue({ status: "ok", data: observed });
    render(<EditionEditor bookPath="/library/editions/live-en/manuscript.md" libraryPath="/library" active />);
    await screen.findByRole("textbox", { name: "editor.translation" });
    await chooseEditorMenuAction(userEvent.setup(), "editor.status.inspect");
    await screen.findByRole("region", { name: "editor.status.title" });
    for (const name of ["editor.save", "editor.accept"]) {
      expect(screen.getByRole("button", { name })).toBeDisabled();
    }
    expect(screen.getByRole("button", { name: "editor.status.confirm" })).toBeEnabled();
    const announcements = screen.getAllByRole("status").map(node => node.textContent).join(" ");
    expect(announcements).toContain("editor.status.paused");
    await userEvent.setup().click(screen.getByTestId("editor-actions-menu"));
    expect(await screen.findByRole("menuitem", { name: "editor.refresh" })).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("menuitem", { name: "editor.setBefore" })).toHaveAttribute("aria-disabled", "true");
  });

  it("removes detached retained widgets from the accessibility tree while keeping them mounted", async () => {
    const library = "/library";
    vi.mocked(useAppContext).mockReturnValue({ state: { selectedFolder: library, books: [edition], viewedBookIndex: 0,
      activeTab: "translations" } as unknown as ReturnType<typeof useAppContext>["state"], dispatch: vi.fn() });
    const { rerender } = render(<TranslationsPanel />);
    const translation = await screen.findByRole("textbox", { name: "editor.translation" });
    const widget = EditorView.findFromDOM(translation)!;
    vi.mocked(useAppContext).mockReturnValue({ state: { selectedFolder: "/other", books: [edition], viewedBookIndex: 0,
      activeTab: "translations" } as unknown as ReturnType<typeof useAppContext>["state"], dispatch: vi.fn() });
    rerender(<TranslationsPanel />);
    await waitFor(() => expect(screen.queryByRole("textbox", { name: "editor.translation" })).not.toBeInTheDocument());
    expect(widget.dom.isConnected).toBe(true);
  });
});
