import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type EditorWorkspace } from "../../bindings";
import { EditionEditor } from "./EditionEditor";

const checkpoint = { id: "branch-one", revision: "r1", edition_id: "edition", dirty: true };
const workspace: EditorWorkspace = { requires_reconnect: false, edition_id: "edition", checkpoint_id: "branch-one", revision: "r1", saved_revision: "s1",
  dirty: false, source_matches_at_last_refresh: null, review: null,
  chapters: [{ id: "chapter", kind: "chapter", heading: "One", source: "Source", text: "Saved", saved_text: "Saved", saved: true, accepted: false, edited_since_acceptance: false, retained: false, retired: false, observed_source_differs: false, acceptances: [] }] };

describe("separate reopen, checkpoint resume, and publication recovery controls", () => {
  beforeEach(() => vi.clearAllMocks());

  it("clean saved work opens without either prompt", async () => {
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace } });
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    await screen.findByRole("textbox", { name: "editor.translation" });
    expect(screen.queryByTestId("editor-checkpoint-prompt")).not.toBeInTheDocument();
    expect(screen.queryByTestId("editor-recovery-prompt")).not.toBeInTheDocument();
  });

  it("requires an explicit named dirty-checkpoint selection without recovery or automatic save", async () => {
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "resume_required", checkpoints: [checkpoint], after_recovery: false } });
    vi.mocked(commands.editorialResume).mockResolvedValue({ status: "ok", data: { ...workspace, dirty: true } });
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    expect(await screen.findByTestId("editor-checkpoint-prompt")).toBeInTheDocument();
    expect(screen.queryByTestId("editor-recovery-prompt")).not.toBeInTheDocument();
    expect(commands.editorialResume).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "editor.resumeBranch" }));
    await screen.findByRole("textbox", { name: "editor.translation" });
    expect(commands.editorialResume).toHaveBeenCalledWith("/edition/manuscript.md", "branch-one");
    expect(commands.editorialRecoverOpen).not.toHaveBeenCalled();
    expect(commands.editorialSettle).not.toHaveBeenCalled();
  });

  it("recovery only finishes the intent, then displays a separate resume/Refresh instruction", async () => {
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "recovery_required" } });
    vi.mocked(commands.editorialRecoverOpen).mockResolvedValue({ status: "ok", data: { type: "resume_required", checkpoints: [checkpoint], after_recovery: true } });
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    expect(await screen.findByTestId("editor-recovery-prompt")).toBeInTheDocument();
    expect(screen.queryByTestId("editor-checkpoint-prompt")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "editor.recoverPublication" }));
    expect(await screen.findByTestId("editor-checkpoint-prompt")).toBeInTheDocument();
    expect(screen.getByText("editor.afterRecovery")).toBeInTheDocument();
    expect(commands.editorialResume).not.toHaveBeenCalled();
    expect(commands.editorialSettle).not.toHaveBeenCalled();
  });

  it("initial recovery with no checkpoints needs a separate explicit open action", async () => {
    vi.mocked(commands.editorialInspectOpen).mockResolvedValueOnce({ status: "ok", data: { type: "recovery_required" } });
    vi.mocked(commands.editorialRecoverOpen).mockResolvedValue({ status: "ok", data: { type: "resume_required", checkpoints: [], after_recovery: true } });
    render(<EditionEditor bookPath="/edition/manuscript.md" active />);
    fireEvent.click(await screen.findByRole("button", { name: "editor.recoverPublication" }));
    const open = await screen.findByRole("button", { name: "editor.openRecovered" });
    expect(commands.editorialInspectOpen).toHaveBeenCalledTimes(1);
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace } });
    fireEvent.click(open);
    await waitFor(() => expect(screen.queryByTestId("editor-checkpoint-prompt")).not.toBeInTheDocument());
    expect(commands.editorialResume).not.toHaveBeenCalled();
  });
});
