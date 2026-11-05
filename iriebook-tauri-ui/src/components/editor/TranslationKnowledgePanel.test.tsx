import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type KnowledgeEntryView, type KnowledgeView } from "../../bindings";
import { TranslationKnowledgePanel } from "./TranslationKnowledgePanel";

function entry(): KnowledgeEntryView {
  return {
    id: "k1",
    status: "active",
    category: "authorial_voice",
    text: "Keep the narrator dry.",
    source_term: null,
    preferred: null,
    rationale: "Review kept the unsentimental tone.",
    evidence: [{
      source: "acceptance",
      chapter: "chapter-1",
      acceptance: "acceptance-1",
      donor_edition: null,
      donor_entry: null,
      donor_revision: null,
      donor_target_language: null,
      at: null,
    }],
    created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:00:00Z",
  };
}

function knowledge(entries: KnowledgeEntryView[] = [entry()]): KnowledgeView {
  return { revision: entries.length === 0 ? null : "revision-1", entries };
}

function renderPanel() {
  render(
    <TranslationKnowledgePanel
      bookPath="/library/english/manuscript.md"
      libraryPath="/library"
      active
      attached
    />,
  );
}

describe("manual instructions and knowledge presentation", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.translationInstructionsView).mockResolvedValue({
      status: "ok",
      data: {
        book: { text: "Keep the irony.", hash: "book-hash" },
        edition: null,
      },
    });
    vi.mocked(commands.translationKnowledgeView).mockResolvedValue({
      status: "ok",
      data: knowledge(),
    });
  });

  it("renders both instruction homes, entry status, rationale and evidence", async () => {
    renderPanel();
    const book = await screen.findByLabelText("knowledge.manualInstructions.book");
    await waitFor(() => expect(book).toHaveValue("Keep the irony."));
    expect(screen.getByLabelText("knowledge.manualInstructions.edition")).toHaveValue("");
    expect(screen.getByTestId("knowledge-revision")).toHaveTextContent("revision-1");
    const row = screen.getByTestId("knowledge-entry-k1");
    expect(row).toHaveAttribute("data-status", "active");
    expect(row).toHaveAttribute("data-category", "authorial_voice");
    expect(row).toHaveTextContent("Keep the narrator dry.");
    expect(row).toHaveTextContent("Review kept the unsentimental tone.");
    expect(row).toHaveTextContent("knowledge.evidence.acceptance");
    expect(row).toHaveTextContent("chapter-1");
  });

  it("saves each instruction home against the hash it was read at", async () => {
    vi.mocked(commands.translationInstructionsSave).mockResolvedValue({
      status: "ok",
      data: { book: { text: "Kept.", hash: "book-2" }, edition: null },
    });
    renderPanel();
    const book = await screen.findByLabelText("knowledge.manualInstructions.book");
    await waitFor(() => expect(book).toHaveValue("Keep the irony."));
    fireEvent.change(book, { target: { value: "Kept." } });
    fireEvent.click(screen.getByRole("button", { name: "knowledge.manualInstructions.save.book" }));
    await waitFor(() => expect(commands.translationInstructionsSave).toHaveBeenCalledWith(
      "/library/english/manuscript.md",
      "/library",
      "book",
      "book-hash",
      "Kept.",
    ));
    fireEvent.click(screen.getByRole("button", { name: "knowledge.manualInstructions.save.edition" }));
    await waitFor(() => expect(commands.translationInstructionsSave).toHaveBeenCalledWith(
      "/library/english/manuscript.md",
      "/library",
      "edition",
      null,
      "",
    ));
  });

  it("adds a reviewed terminology entry with the current revision", async () => {
    vi.mocked(commands.translationKnowledgeAdd).mockResolvedValue({
      status: "ok",
      data: knowledge([entry()]),
    });
    renderPanel();
    fireEvent.click(await screen.findByRole("button", { name: "knowledge.entries.add" }));
    fireEvent.change(screen.getByLabelText("knowledge.entries.category"), { target: { value: "terminology" } });
    fireEvent.change(screen.getByLabelText("knowledge.entries.source"), { target: { value: "village" } });
    fireEvent.change(screen.getByLabelText("knowledge.entries.preferred"), { target: { value: "sat" } });
    fireEvent.change(screen.getByLabelText("knowledge.entries.rationale"), { target: { value: "Accepted consistently." } });
    fireEvent.click(screen.getByRole("button", { name: "knowledge.entries.add" }));
    await waitFor(() => expect(commands.translationKnowledgeAdd).toHaveBeenCalledWith(
      "/library/english/manuscript.md",
      "revision-1",
      {
        kind: { category: "terminology", text: null, source_term: "village", preferred: "sat" },
        rationale: "Accepted consistently.",
      },
    ));
  });

  it("edits, disables and removes an entry through explicit controls", async () => {
    vi.mocked(commands.translationKnowledgeReplace).mockResolvedValue({ status: "ok", data: knowledge() });
    vi.mocked(commands.translationKnowledgeSetStatus).mockResolvedValue({ status: "ok", data: knowledge([{ ...entry(), status: "disabled" }]) });
    vi.mocked(commands.translationKnowledgeRemove).mockResolvedValue({ status: "ok", data: knowledge([]) });
    renderPanel();
    fireEvent.click(await screen.findByRole("button", { name: "knowledge.entries.edit" }));
    fireEvent.change(screen.getByLabelText("knowledge.entries.text"), { target: { value: "Keep it dry." } });
    fireEvent.click(screen.getByRole("button", { name: "knowledge.entries.save" }));
    await waitFor(() => expect(commands.translationKnowledgeReplace).toHaveBeenCalledWith(
      "/library/english/manuscript.md",
      "revision-1",
      "k1",
      {
        kind: { category: "authorial_voice", text: "Keep it dry.", source_term: null, preferred: null },
        rationale: "Review kept the unsentimental tone.",
      },
    ));
    fireEvent.click(screen.getByRole("button", { name: "knowledge.entries.disable" }));
    await waitFor(() => expect(commands.translationKnowledgeSetStatus).toHaveBeenCalledWith(
      "/library/english/manuscript.md", "revision-1", "k1", "disabled",
    ));
    fireEvent.click(screen.getByRole("button", { name: "knowledge.entries.remove" }));
    await waitFor(() => expect(commands.translationKnowledgeRemove).toHaveBeenCalledWith(
      "/library/english/manuscript.md", "revision-1", "k1",
    ));
  });
});
