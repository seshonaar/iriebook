import { act, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type KnowledgeRevisionView } from "../../bindings";
import { TranslationKnowledgeRevision } from "./TranslationKnowledgeRevision";

const operation = {
  id: "revision-op", chapter: "chapter-1", acceptance: "acceptance-1", status: "completed",
  provider: "fake", model: "stub", created_at: "2026-01-01T00:00:00Z", updated_at: "2026-01-01T00:00:00Z",
  total_batches: 1, completed_batches: 1, failed_batches: [], rejected_batches: [],
  unknown_batches: [], acknowledged_batches: [],
};

function view(): KnowledgeRevisionView {
  return {
    chapter: "chapter-1",
    operations: [operation],
    latest: {
      revision: "record-1", operation: "revision-op", status: "proposed", acceptance: "acceptance-1",
      baseline_knowledge_revision: null,
      changes: [{
        id: "change-1", action: "add", category: "world_fact", text: "Lanterns burn blue.",
        source_term: null, preferred: null, rationale: "The accepted text establishes it.", targets: [],
      }],
      decisions: [], applied_knowledge_revision: null, reconciled: false, can_review: true,
    },
    before_available: true,
  };
}

describe("knowledge revision review", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.translationKnowledgeRevisionView).mockResolvedValue({ status: "ok", data: view() });
    vi.mocked(commands.translationKnowledgeRevisionApply).mockResolvedValue({
      status: "ok",
      data: { state: "applied", record: null, knowledge_revision: "knowledge-2", changed: [], conflict_change: null, conflict_target: null },
    });
  });

  it("says whether a before version exists for the review to compare against", async () => {
    render(<TranslationKnowledgeRevision bookPath="/library/edition/manuscript.md" libraryPath="/library"
      chapter="chapter-1" acceptance="acceptance-1" active />);
    const before = await screen.findByTestId("knowledge-revision-before");
    expect(before).toHaveAttribute("data-available", "true");
    expect(before).toHaveTextContent("knowledge.revision.beforeAvailable");

    vi.mocked(commands.translationKnowledgeRevisionView).mockResolvedValue({
      status: "ok",
      data: { ...view(), before_available: false },
    });
    render(<TranslationKnowledgeRevision bookPath="/library/edition/manuscript.md" libraryPath="/library"
      chapter="chapter-2" acceptance="acceptance-2" active />);
    const missing = await screen.findAllByTestId("knowledge-revision-before");
    expect(missing[missing.length - 1]).toHaveAttribute("data-available", "false");
  });

  it("requires an explicit decision for every item and sends the complete set", async () => {
    render(<TranslationKnowledgeRevision bookPath="/library/edition/manuscript.md" libraryPath="/library"
      chapter="chapter-1" acceptance="acceptance-1" active />);

    const row = await screen.findByTestId("knowledge-change-change-1");
    const approve = screen.getByTestId("knowledge-revision-approve");
    expect(approve).toBeDisabled();

    await act(async () => {
      within(row).getByRole("button", { name: "knowledge.revision.accept" }).click();
    });
    expect(approve).toBeEnabled();
    await act(async () => {
      approve.click();
    });

    await waitFor(() => expect(commands.translationKnowledgeRevisionApply).toHaveBeenCalledWith(
      "/library/edition/manuscript.md", "/library", "revision-op",
      [{ change: "change-1", accepted: true }],
    ));
    expect(await screen.findByTestId("knowledge-revision-approval")).toHaveAttribute("data-state", "applied");
  });
});
