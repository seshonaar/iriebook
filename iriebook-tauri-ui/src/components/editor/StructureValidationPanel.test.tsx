import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type StructureValidationIssueView } from "../../bindings";
import { StructureValidationPanel } from "./StructureValidationPanel";

const issues: StructureValidationIssueView[] = [
  {
    chapter: "c2",
    kind: "double_closing",
    mark: "”",
    line: 1,
    column: 17,
    start: 16,
    end: 17,
    context: "So clear off!”",
    correction: { kind: "insert_opening", start: 0, end: 0, text: "“" },
  },
  {
    chapter: "c1",
    kind: "double_opening",
    mark: "“",
    line: 2,
    column: 1,
    start: 5,
    end: 6,
    context: "“Unclosed",
    correction: null,
  },
];

function chapters() {
  return [
    { id: "c1", label: "One", savedText: "Clean.\n" },
    { id: "c2", label: "Two", savedText: "So clear off!”\n" },
  ];
}

function renderPanel(overrides: Partial<Parameters<typeof StructureValidationPanel>[0]> = {}) {
  const onNavigate = vi.fn();
  const onWorkspace = vi.fn();
  render(<StructureValidationPanel
    open
    onClose={vi.fn()}
    bookPath="/library/edition/manuscript.md"
    editionId="edition"
    chapters={chapters()}
    targetLanguage="en"
    revision="r1"
    pending={false}
    disabled={false}
    onNavigate={onNavigate}
    onWorkspace={onWorkspace}
    {...overrides}
  />);
  return { onNavigate, onWorkspace };
}

describe("structure validation panel", () => {
  beforeEach(() => {
    vi.mocked(commands.translationStructureValidation).mockReset();
    vi.mocked(commands.translationStructureValidation).mockResolvedValue({
      status: "ok",
      data: { provider: "quote", issues },
    });
    vi.mocked(commands.translationStructureCorrectionApply).mockReset();
    vi.mocked(commands.translationStructureCorrectionApply).mockResolvedValue({
      status: "ok",
      data: { state: "applied", message: null, workspace: null },
    });
  });

  it("validates saved chapters, shows the count, and navigates to the first issue", async () => {
    const { onNavigate } = renderPanel();
    fireEvent.click(screen.getByRole("button", { name: "translation.structureValidation.run" }));

    await waitFor(() => expect(commands.translationStructureValidation).toHaveBeenCalledWith(
      [
        { id: "c1", text: "Clean.\n" },
        { id: "c2", text: "So clear off!”\n" },
      ],
      "en",
    ));
    expect(await screen.findByText("translation.structureValidation.count")).toBeInTheDocument();
    expect(screen.getByText("translation.structureValidation.kind.double_closing")).toBeInTheDocument();
    expect(onNavigate).toHaveBeenCalledWith("c2", expect.objectContaining({
      from: 16,
      to: 17,
    }));
  });

  it("moves to the next and previous issue with wraparound", async () => {
    const { onNavigate } = renderPanel();
    fireEvent.click(screen.getByRole("button", { name: "translation.structureValidation.run" }));
    await screen.findByText("translation.structureValidation.position");

    fireEvent.click(screen.getByRole("button", { name: "translation.structureValidation.next" }));
    expect(onNavigate).toHaveBeenLastCalledWith("c1", expect.objectContaining({ from: 5, to: 6 }));

    fireEvent.click(screen.getByRole("button", { name: "translation.structureValidation.previous" }));
    expect(onNavigate).toHaveBeenLastCalledWith("c2", expect.objectContaining({ from: 16, to: 17 }));
  });

  it("applies a validator-owned correction through the shared editor path", async () => {
    renderPanel();
    fireEvent.click(screen.getByRole("button", { name: "translation.structureValidation.run" }));
    await screen.findByTestId("structure-correction");
    fireEvent.click(screen.getByRole("button", { name: "translation.structureValidation.apply" }));

    await waitFor(() => expect(commands.translationStructureCorrectionApply).toHaveBeenCalledWith(
      "/library/edition/manuscript.md",
      {
        edition_id: "edition",
        expected_revision: "r1",
        chapter: "c2",
        expected_text: "So clear off!”\n",
        start: 0,
        end: 0,
        text: "“",
      },
    ));
    expect(await screen.findByTestId("structure-apply-state")).toHaveTextContent(
      "translation.structureValidation.applyState.applied",
    );
  });

  it("reports a clean saved edition", async () => {
    vi.mocked(commands.translationStructureValidation).mockResolvedValue({
      status: "ok",
      data: { provider: "quote", issues: [] },
    });
    renderPanel();
    fireEvent.click(screen.getByRole("button", { name: "translation.structureValidation.run" }));
    expect(await screen.findByText("translation.structureValidation.clean")).toBeInTheDocument();
  });

  it("requires pending input to be saved before validating", () => {
    renderPanel({ pending: true });
    expect(screen.getByRole("button", { name: "translation.structureValidation.run" })).toBeDisabled();
    expect(screen.getByText("translation.structureValidation.pending")).toBeInTheDocument();
  });

  it("drops a result when the saved revision changes", async () => {
    const { rerender } = render(<StructureValidationPanel
      open
      onClose={vi.fn()}
      bookPath="/library/edition/manuscript.md"
      editionId="edition"
      chapters={chapters()}
      targetLanguage="en"
      revision="r1"
      pending={false}
      disabled={false}
      onNavigate={vi.fn()}
      onWorkspace={vi.fn()}
    />);
    fireEvent.click(screen.getByRole("button", { name: "translation.structureValidation.run" }));
    await screen.findByText("translation.structureValidation.position");

    rerender(<StructureValidationPanel
      open
      onClose={vi.fn()}
      bookPath="/library/edition/manuscript.md"
      editionId="edition"
      chapters={chapters()}
      targetLanguage="en"
      revision="r2"
      pending={false}
      disabled={false}
      onNavigate={vi.fn()}
      onWorkspace={vi.fn()}
    />);
    await waitFor(() => expect(screen.queryByText("translation.structureValidation.position")).not.toBeInTheDocument());
  });
});
