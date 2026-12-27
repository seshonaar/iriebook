import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../../bindings";
import { TranslationInstructionsPanel } from "./TranslationInstructionsPanel";

function renderPanel() {
  render(
    <TranslationInstructionsPanel
      bookPath="/library/english/manuscript.md"
      libraryPath="/library"
      active
      attached
    />,
  );
}

describe("manual translation instructions presentation", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.translationInstructionsView).mockResolvedValue({
      status: "ok",
      data: {
        book: { text: "Keep the irony.", hash: "book-hash" },
        edition: null,
      },
    });
  });

  it("renders edition guidance before book guidance with only their fields and save buttons", async () => {
    renderPanel();
    const edition = await screen.findByLabelText("instructions.manualInstructions.edition");
    const book = screen.getByLabelText("instructions.manualInstructions.book");
    await waitFor(() => expect(book).toHaveValue("Keep the irony."));
    expect(edition).toHaveValue("");
    expect(edition.compareDocumentPosition(book) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    const editionLabel = screen.getByText("instructions.manualInstructions.edition");
    const editionSave = screen.getByRole("button", { name: "instructions.manualInstructions.save.edition" });
    const bookSave = screen.getByRole("button", { name: "instructions.manualInstructions.save.book" });
    expect(editionSave).toHaveClass("h-9", "px-4", "py-2");
    expect(editionSave.firstElementChild).toHaveClass("inline-flex", "items-center", "leading-none");
    expect(editionSave.querySelector("svg")).toBeInTheDocument();
    const saveText = editionSave.querySelector("span.inline-flex > span");
    expect(saveText).toHaveTextContent("instructions.manualInstructions.save.action");
    expect(saveText).toHaveClass("translate-y-[2.5px]");
    expect(editionSave).toHaveAccessibleName("instructions.manualInstructions.save.edition");
    expect(editionSave.parentElement).toBe(editionLabel.parentElement);
    expect(editionSave.parentElement).not.toHaveClass("justify-between");
    expect(editionLabel.nextElementSibling).toBe(editionSave);
    for (const save of [editionSave, bookSave]) {
      expect(save).toBeDisabled();
      expect(save).toHaveClass("bg-background");
      expect(save).not.toHaveClass("bg-primary");
    }
    fireEvent.change(edition, { target: { value: "Edition note." } });
    expect(editionSave).toBeEnabled();
    expect(editionSave).toHaveClass("bg-primary");
    expect(editionSave).not.toHaveClass("bg-background");
    expect(bookSave).toBeDisabled();
    expect(screen.queryByText("instructions.explanation")).not.toBeInTheDocument();
    expect(screen.queryByText("instructions.manualInstructions.title")).not.toBeInTheDocument();
    expect(screen.queryByText("instructions.manualInstructions.explanation")).not.toBeInTheDocument();
    expect(screen.queryByText("instructions.manualInstructions.hash")).not.toBeInTheDocument();
    expect(screen.queryByText("instructions.manualInstructions.none")).not.toBeInTheDocument();
    expect(screen.queryByTestId("knowledge-revision")).not.toBeInTheDocument();
    expect(screen.queryByText(/knowledge/i)).not.toBeInTheDocument();
  });

  it("saves each instruction home against the hash it was read at", async () => {
    vi.mocked(commands.translationInstructionsSave).mockResolvedValue({
      status: "ok",
      data: { book: { text: "Kept.", hash: "book-2" }, edition: null },
    });
    renderPanel();
    const book = await screen.findByLabelText("instructions.manualInstructions.book");
    await waitFor(() => expect(book).toHaveValue("Keep the irony."));
    fireEvent.change(book, { target: { value: "Kept." } });
    fireEvent.click(screen.getByRole("button", { name: "instructions.manualInstructions.save.book" }));
    await waitFor(() => expect(commands.translationInstructionsSave).toHaveBeenCalledWith(
      "/library/english/manuscript.md",
      "/library",
      "book",
      "book-hash",
      "Kept.",
    ));
    const edition = screen.getByLabelText("instructions.manualInstructions.edition");
    fireEvent.change(edition, { target: { value: "Edition note." } });
    fireEvent.click(screen.getByRole("button", { name: "instructions.manualInstructions.save.edition" }));
    await waitFor(() => expect(commands.translationInstructionsSave).toHaveBeenCalledWith(
      "/library/english/manuscript.md",
      "/library",
      "edition",
      null,
      "Edition note.",
    ));
  });

  it("surfaces a refused instruction save without inventing a new hash", async () => {
    vi.mocked(commands.translationInstructionsSave).mockResolvedValue({
      status: "error",
      error: "Manual instructions changed since they were loaded",
    });
    renderPanel();
    const book = await screen.findByLabelText("instructions.manualInstructions.book");
    await waitFor(() => expect(book).toHaveValue("Keep the irony."));
    fireEvent.change(book, { target: { value: "Stale edit." } });
    fireEvent.click(screen.getByRole("button", { name: "instructions.manualInstructions.save.book" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Manual instructions changed since they were loaded",
    );
    expect(screen.queryByText("instructions.manualInstructions.hash")).not.toBeInTheDocument();
    expect(screen.queryByText("instructions.manualInstructions.none")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "instructions.manualInstructions.save.book" }));
    await waitFor(() => expect(commands.translationInstructionsSave).toHaveBeenLastCalledWith(
      "/library/english/manuscript.md",
      "/library",
      "book",
      "book-hash",
      "Stale edit.",
    ));
  });
});
