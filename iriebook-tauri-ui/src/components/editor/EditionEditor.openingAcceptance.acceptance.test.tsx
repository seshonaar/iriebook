//! Independent acceptance for non-blocking translation opening (production b165a18,
//! hardened by ab93d16).
//!
//! Drives the real EditionEditor document shell against deferred editorial commands
//! and verifies the opening status contract: a polite status with the existing
//! saving copy and spinner while the first inspect is pending, no premature
//! workspace or controls, clean removal after the workspace arrives, and a
//! retry path that restores the pending status instead of leaving a dead button.

import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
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
      source: "Opening source paragraph.",
      text: "Opening translation paragraph.",
      saved_text: "Opening translation paragraph.",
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

type OpeningResult = Awaited<ReturnType<typeof commands.editorialInspectOpen>>;

function deferredOpening() {
  let resolve!: (value: OpeningResult) => void;
  const promise = new Promise<OpeningResult>(done => { resolve = done; });
  return { promise, resolve };
}

describe("translation opening acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("shows a polite opening status and spinner until the initial workspace arrives", async () => {
    const pending = deferredOpening();
    vi.mocked(commands.editorialInspectOpen).mockReturnValue(pending.promise);

    render(
      <EditionEditor
        bookPath="/library/edition/manuscript.md"
        libraryPath="/library"
        active
      />,
    );

    const status = await screen.findByTestId("editor-opening");
    expect(status).toHaveAttribute("role", "status");
    expect(status).toHaveAttribute("aria-live", "polite");
    expect(status).toHaveTextContent("editor.saving");
    expect(screen.getByTestId("editor-opening-spinner")).toHaveClass(
      "motion-safe:animate-spin",
    );
    expect(screen.queryByRole("textbox", { name: "editor.source" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "editor.retryOpen" })).not.toBeInTheDocument();
    expect(commands.editorialInspectOpen).toHaveBeenCalledTimes(1);
    expect(commands.editorialInspectOpen).toHaveBeenCalledWith("/library/edition/manuscript.md");

    await act(async () => {
      pending.resolve({ status: "ok", data: { type: "opened", workspace: workspace() } });
    });

    await waitFor(() =>
      expect(screen.queryByTestId("editor-opening")).not.toBeInTheDocument(),
    );
    expect(screen.queryByTestId("editor-opening-spinner")).not.toBeInTheDocument();
    expect(await screen.findByRole("textbox", { name: "editor.source" })).toHaveTextContent(
      "Opening source paragraph.",
    );
  });

  it("keeps retry available after a failed open and shows the opening status again while retrying", async () => {
    vi.mocked(commands.editorialInspectOpen).mockResolvedValueOnce({
      status: "error",
      error: "disk unavailable",
    });

    render(
      <EditionEditor
        bookPath="/library/edition/manuscript.md"
        libraryPath="/library"
        active
      />,
    );

    expect(await screen.findByRole("alert")).toHaveTextContent("disk unavailable");
    const retry = await screen.findByRole("button", { name: "editor.retryOpen" });
    expect(screen.queryByTestId("editor-opening")).not.toBeInTheDocument();

    const pending = deferredOpening();
    vi.mocked(commands.editorialInspectOpen).mockReturnValueOnce(pending.promise);
    fireEvent.click(retry);

    const status = await screen.findByTestId("editor-opening");
    expect(status).toHaveAttribute("role", "status");
    expect(status).toHaveAttribute("aria-live", "polite");
    expect(status).toHaveTextContent("editor.saving");
    expect(screen.getByTestId("editor-opening-spinner")).toHaveClass(
      "motion-safe:animate-spin",
    );
    expect(screen.getByRole("button", { name: "editor.retryOpen" })).toBeDisabled();
    expect(commands.editorialInspectOpen).toHaveBeenCalledTimes(2);

    await act(async () => {
      pending.resolve({ status: "ok", data: { type: "opened", workspace: workspace() } });
    });

    await waitFor(() =>
      expect(screen.queryByTestId("editor-opening")).not.toBeInTheDocument(),
    );
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(await screen.findByRole("textbox", { name: "editor.source" })).toHaveTextContent(
      "Opening source paragraph.",
    );
  });
});
