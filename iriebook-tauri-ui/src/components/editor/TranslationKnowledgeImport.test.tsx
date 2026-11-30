import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../../bindings";
import { TranslationKnowledgeImport } from "./TranslationKnowledgeImport";

describe("donor import actions", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.translationKnowledgeImportPreview).mockResolvedValue({
      status: "ok",
      data: {
        donor_path: "/library/donor/manuscript.md",
        donor_edition: "donor-1", donor_revision: "donor-r1", receiver_revision: null,
        donor_target_language: "fr", receiver_target_language: "en",
        entries: [{
          id: "entry-1", status: "active", category: "world_fact", text: "The river is tidal.",
          source_term: null, preferred: null, rationale: "Established by the donor.", evidence: [],
          language_specific: true,
        }],
      },
    });
    vi.mocked(commands.translationKnowledgeImportAdopt).mockResolvedValue({
      status: "ok",
      data: { state: "imported", knowledge: null, imported: ["entry-1"], unknown_entry: null },
    });
    vi.mocked(commands.translationKnowledgeImportCopyInstructions).mockResolvedValue({
      status: "ok",
      data: { state: "copied", text: "Donor guidance", hash: "hash-1" },
    });
  });

  it("adopts entries and copies instructions as two separate explicit actions", async () => {
    render(<TranslationKnowledgeImport bookPath="/library/edition/manuscript.md" libraryPath="/library"
      editionInstructionHash="receiver-hash" active />);

    fireEvent.click(screen.getByRole("button", { name: "knowledge.import.open" }));
    fireEvent.change(screen.getByLabelText("knowledge.import.donorPath"), {
      target: { value: "/library/donor/manuscript.md" },
    });
    await act(async () => {
      screen.getByRole("button", { name: "knowledge.import.preview" }).click();
    });

    const entry = await screen.findByTestId("knowledge-import-entry-entry-1");
    expect(entry).toHaveAttribute("data-language-specific", "true");
    expect(within(entry).getByTestId("knowledge-import-language-flag")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "knowledge.import.adopt" })).toBeEnabled();

    fireEvent.click(within(entry).getByRole("checkbox"));
    await act(async () => {
      screen.getByRole("button", { name: "knowledge.import.adopt" }).click();
    });
    await waitFor(() => expect(commands.translationKnowledgeImportAdopt).toHaveBeenCalledWith(
      "/library/edition/manuscript.md", "/library/donor/manuscript.md", "donor-r1", null,
      [{ entry: "entry-1", accepted: true }],
    ));

    fireEvent.click(screen.getByRole("button", { name: "knowledge.import.copyOpen" }));
    const copyDialog = screen.getByRole("dialog", { name: "knowledge.import.copyDialogTitle" });
    fireEvent.change(within(copyDialog).getByLabelText("knowledge.import.donorPath"), {
      target: { value: "/library/donor/manuscript.md" },
    });
    await act(async () => {
      within(copyDialog).getByRole("button", { name: "knowledge.import.copyInstructions" }).click();
    });
    expect(commands.translationKnowledgeImportCopyInstructions).toHaveBeenCalledWith(
      "/library/edition/manuscript.md", "/library", "/library/donor/manuscript.md", "receiver-hash",
    );
    expect(await screen.findByTestId("knowledge-instruction-copy-outcome")).toHaveAttribute("data-state", "copied");
  });
});
