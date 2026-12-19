import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorWorkspace } from "../../bindings";
import { EditionEditor } from "./EditionEditor";

/**
 * Acceptance for the visible metadata half of `a263c32`, updated for closed
 * auto-translation intents at `777a3e5`: Draft with AI selects draft_chapter for the
 * Metadata chapter; manager policy owns acceptance, while the explicit Accept action
 * stays present and manuscript-only tools stay hidden.
 */
function workspaceWithMetadata(): EditorWorkspace {
  const metadataText = [
    "# Book metadata",
    "",
    "## Title",
    "",
    "Titlu Sursa",
    "",
    "## Back-cover blurb",
    "",
    "[justify] BlurbSourceMarker.",
    "",
  ].join("\n");
  return {
    requires_reconnect: false,
    edition_id: "edition",
    checkpoint_id: "checkpoint",
    revision: "r1",
    saved_revision: "r1",
    dirty: false,
    review: null,
    source_matches_at_last_refresh: false,
    chapters: [
      {
        id: "meta",
        heading: null,
        kind: "metadata",
        source: metadataText,
        text: metadataText,
        saved_text: metadataText,
        saved: true,
        accepted: false,
        edited_since_acceptance: false,
        retained: false,
        retired: false,
        observed_source_differs: false,
        acceptances: [],
      },
      {
        id: "c0",
        heading: "One",
        kind: "chapter",
        source: "## One\nManuscriptSourceMarker.\n",
        text: "",
        saved_text: "",
        saved: true,
        accepted: false,
        edited_since_acceptance: false,
        retained: false,
        retired: false,
        observed_source_differs: false,
        acceptances: [],
      },
    ],
  };
}

describe("metadata AI drafting acceptance", () => {
  afterEach(() => {
    vi.clearAllMocks();
  });

  it("offers Draft with AI on Metadata and sends a scoped, non-accepting request", async () => {
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok",
      data: { type: "opened", workspace: workspaceWithMetadata() },
    });
    vi.mocked(commands.translationAutoStart).mockResolvedValue({
      status: "ok",
      data: "run-metadata",
    });

    render(
      <EditionEditor bookPath="/edition/manuscript.md" libraryPath="/library" active />,
    );

    await screen.findByRole("textbox", { name: "editor.source" });
    expect(screen.getByTestId("chapter-meta")).toHaveTextContent("editor.kind.metadata");
    expect(screen.getByTestId("chapter-workflow-hint")).toHaveTextContent("editor.metadataHint");

    const draft = screen.getByTestId("draft-with-ai");
    expect(draft).toBeInTheDocument();
    expect(draft).toBeEnabled();

    // Acceptance stays explicit, and the manuscript-only tools stay hidden.
    expect(screen.getByRole("button", { name: "editor.accept" })).toBeInTheDocument();
    expect(screen.queryByRole("tab", { name: "editor.chapterTools" })).not.toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "editor.workflow.title" })).not.toBeInTheDocument();

    fireEvent.click(draft);
    expect(await screen.findByText("editor.draftWithAi.confirmTitle")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "editor.draftWithAi.confirm" }));

    await waitFor(() =>
      expect(commands.translationAutoStart).toHaveBeenCalledWith({
        book_path: "/edition/manuscript.md",
        library_path: "/library",
        intent: { kind: "draft_chapter", chapter: "meta" },
      }),
    );
  });
});
