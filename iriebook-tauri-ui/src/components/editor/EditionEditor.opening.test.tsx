import { act, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorWorkspace } from "../../bindings";
import { EditionEditor } from "./EditionEditor";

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
      source: "Source text.",
      text: "Translated text.",
      saved_text: "Translated text.",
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

describe("translation view opening", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("shows a responsive opening status until the workspace arrives", async () => {
    let resolveOpen!: (value: Awaited<ReturnType<typeof commands.editorialInspectOpen>>) => void;
    vi.mocked(commands.editorialInspectOpen).mockReturnValue(
      new Promise((resolve) => {
        resolveOpen = resolve;
      }),
    );

    render(
      <EditionEditor
        bookPath="/library/edition/manuscript.md"
        libraryPath="/library"
        active
      />,
    );

    const status = await screen.findByTestId("editor-opening");
    expect(status).toHaveAttribute("role", "status");
    expect(status).toHaveTextContent("editor.saving");
    expect(screen.getByTestId("editor-opening-spinner")).toHaveClass(
      "motion-safe:animate-spin",
    );

    await act(async () => {
      resolveOpen({ status: "ok", data: { type: "opened", workspace: workspace() } });
    });

    await waitFor(() =>
      expect(screen.queryByTestId("editor-opening")).not.toBeInTheDocument(),
    );
    expect(await screen.findByRole("textbox", { name: "editor.source" })).toHaveTextContent(
      "Source text.",
    );
  });

  it("waits for the workspace before scheduling auto-translation previews", async () => {
    let resolveOpen!: (value: Awaited<ReturnType<typeof commands.editorialInspectOpen>>) => void;
    vi.mocked(commands.editorialInspectOpen).mockReturnValue(
      new Promise((resolve) => {
        resolveOpen = resolve;
      }),
    );

    render(
      <EditionEditor
        bookPath="/library/edition/manuscript.md"
        libraryPath="/library"
        active
      />,
    );

    await screen.findByTestId("editor-opening");
    await new Promise(resolve => setTimeout(resolve, 500));
    expect(commands.translationAutoPreview).not.toHaveBeenCalled();

    await act(async () => {
      resolveOpen({ status: "ok", data: { type: "opened", workspace: workspace() } });
    });

    await waitFor(
      () => expect(commands.translationAutoPreview).toHaveBeenCalledWith({
        book_path: "/library/edition/manuscript.md",
        library_path: "/library",
        intent: { kind: "translate_remaining", include_existing: false },
      }),
      { timeout: 2000 },
    );
  });
});
