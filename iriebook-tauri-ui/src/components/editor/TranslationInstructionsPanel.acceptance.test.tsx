import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type InstructionsView } from "../../bindings";
import { TranslationInstructionsPanel } from "./TranslationInstructionsPanel";
import { EditionEditor } from "./EditionEditor";

/**
 * Independent acceptance for the manual Instructions panel. The panel renders the two
 * durable manual homes with edition first, saves each against the hash it was read at,
 * disables clean and busy save actions, waits for command truth rather than predicting a
 * new hash, surfaces refusals, and refreshes the overlay projection through EditionEditor.
 */

function view(partial: Partial<InstructionsView> = {}): InstructionsView {
  return { book: null, edition: null, ...partial };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>(done => { resolve = done; });
  return { promise, resolve };
}

function renderPanel(onChanged = vi.fn()) {
  render(
    <TranslationInstructionsPanel
      bookPath="/library/edition/manuscript.md"
      libraryPath="/library"
      active
      attached
      onChanged={onChanged}
    />,
  );
  return { onChanged };
}

function expectCleanSave(button: HTMLElement) {
  expect(button).toBeDisabled();
  expect(button).toHaveClass("bg-background");
  expect(button).not.toHaveClass("bg-primary");
}

function expectDirtySave(button: HTMLElement) {
  expect(button).toBeEnabled();
  expect(button).toHaveClass("bg-primary");
  expect(button).not.toHaveClass("bg-background");
}

describe("manual instructions panel acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.translationInstructionsView).mockResolvedValue({
      status: "ok",
      data: view({
        book: { text: "Keep the irony.", hash: "book-hash" },
        edition: { text: "Use British spelling.", hash: "edition-hash" },
      }),
    });
  });

  it("loads edition before book with only guidance fields and dirty-aware save actions", async () => {
    renderPanel();
    const edition = await screen.findByRole("textbox", { name: "instructions.manualInstructions.edition" });
    const book = screen.getByRole("textbox", { name: "instructions.manualInstructions.book" });
    await waitFor(() => expect(book).toHaveValue("Keep the irony."));
    expect(edition).toHaveValue("Use British spelling.");
    expect(commands.translationInstructionsView).toHaveBeenCalledWith(
      "/library/edition/manuscript.md", "/library",
    );

    const panel = screen.getByTestId("instructions-panel");
    expect(panel).toBeVisible();
    expect(panel).toHaveAttribute("aria-label", "instructions.ariaLabel");
    const editionCard = screen.getByTestId("manual-instructions-edition");
    const bookCard = screen.getByTestId("manual-instructions-book");
    expect(editionCard.compareDocumentPosition(bookCard) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(edition.compareDocumentPosition(book) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    const editionLabel = within(editionCard).getByText("instructions.manualInstructions.edition");
    const bookLabel = within(bookCard).getByText("instructions.manualInstructions.book");
    expect(editionLabel).toHaveAttribute("for", "manual-instructions-edition");
    expect(bookLabel).toHaveAttribute("for", "manual-instructions-book");

    const editionSave = within(editionCard).getByRole("button", {
      name: "instructions.manualInstructions.save.edition",
    });
    const bookSave = within(bookCard).getByRole("button", {
      name: "instructions.manualInstructions.save.book",
    });
    for (const [label, save] of [[editionLabel, editionSave], [bookLabel, bookSave]] as const) {
      expect(label.nextElementSibling).toBe(save);
      expect(save).toHaveTextContent("instructions.manualInstructions.save.action");
      expect(save.querySelector("svg")).toBeInTheDocument();
      const labelSpans = Array.from(save.children).filter(element => element.tagName === "SPAN");
      expect(labelSpans).toHaveLength(1);
      expect(labelSpans[0]).toHaveTextContent("instructions.manualInstructions.save.action");
      expect(labelSpans[0].className).toMatch(/\btranslate-y-/);
      expect(labelSpans[0].querySelector("span")).toBeNull();
      expectCleanSave(save);
    }

    fireEvent.change(edition, { target: { value: "Edition note." } });
    expectDirtySave(editionSave);
    expectCleanSave(bookSave);
    expect(editionSave).toHaveAccessibleName("instructions.manualInstructions.save.edition");

    fireEvent.change(book, { target: { value: "Book note." } });
    expectDirtySave(bookSave);

    for (const removed of [
      "instructions.explanation",
      "instructions.manualInstructions.title",
      "instructions.manualInstructions.explanation",
      "instructions.manualInstructions.hash",
      "instructions.manualInstructions.none",
    ]) {
      expect(screen.queryByText(removed)).not.toBeInTheDocument();
    }
    expect(screen.queryByText(/knowledge/i)).not.toBeInTheDocument();
    expect(screen.queryByTestId("knowledge-panel")).not.toBeInTheDocument();
    expect(screen.queryByTestId("knowledge-revision")).not.toBeInTheDocument();
    expect(screen.queryByTestId("knowledge-flow-panel")).not.toBeInTheDocument();
  });

  it("saves each home with its read hash, blocks both while pending, and adopts only command results", async () => {
    const pendingSave = deferred<Awaited<ReturnType<typeof commands.translationInstructionsSave>>>();
    vi.mocked(commands.translationInstructionsSave).mockReturnValueOnce(pendingSave.promise);
    const { onChanged } = renderPanel();
    const book = await screen.findByRole("textbox", { name: "instructions.manualInstructions.book" });
    const edition = screen.getByRole("textbox", { name: "instructions.manualInstructions.edition" });
    await waitFor(() => expect(book).toHaveValue("Keep the irony."));
    const saveBook = screen.getByRole("button", { name: "instructions.manualInstructions.save.book" });
    const saveEdition = screen.getByRole("button", { name: "instructions.manualInstructions.save.edition" });
    expectCleanSave(saveBook);
    expectCleanSave(saveEdition);

    fireEvent.change(book, { target: { value: "New book guidance." } });
    fireEvent.change(edition, { target: { value: "Edition guidance." } });
    expectDirtySave(saveBook);
    expectDirtySave(saveEdition);

    fireEvent.click(saveBook);
    await waitFor(() => expect(commands.translationInstructionsSave).toHaveBeenCalledWith(
      "/library/edition/manuscript.md",
      "/library",
      "book",
      "book-hash",
      "New book guidance.",
    ));
    expect(saveBook).toBeDisabled();
    expect(saveEdition).toBeDisabled();

    await act(async () => {
      pendingSave.resolve({
        status: "ok",
        data: view({
          book: { text: "New book guidance.", hash: "book-2" },
          edition: { text: "Use British spelling.", hash: "edition-hash" },
        }),
      });
    });
    await waitFor(() => expectCleanSave(saveBook));
    expect(onChanged).toHaveBeenCalledTimes(1);
    // The untouched edition draft stayed local and remains saveable against its read hash.
    expect(edition).toHaveValue("Edition guidance.");
    expectDirtySave(saveEdition);

    vi.mocked(commands.translationInstructionsSave).mockResolvedValueOnce({
      status: "ok",
      data: view({
        book: { text: "New book guidance.", hash: "book-2" },
        edition: { text: "Edition guidance.", hash: "edition-2" },
      }),
    });
    fireEvent.click(saveEdition);
    await waitFor(() => expect(commands.translationInstructionsSave).toHaveBeenLastCalledWith(
      "/library/edition/manuscript.md",
      "/library",
      "edition",
      "edition-hash",
      "Edition guidance.",
    ));
    await waitFor(() => expectCleanSave(saveEdition));
    expect(onChanged).toHaveBeenCalledTimes(2);

    // The next book save must use the command-returned hash, never a locally computed one.
    fireEvent.change(book, { target: { value: "Third book wording." } });
    vi.mocked(commands.translationInstructionsSave).mockResolvedValueOnce({
      status: "ok",
      data: view({
        book: { text: "Third book wording.", hash: "book-3" },
        edition: { text: "Edition guidance.", hash: "edition-2" },
      }),
    });
    fireEvent.click(saveBook);
    await waitFor(() => expect(commands.translationInstructionsSave).toHaveBeenLastCalledWith(
      "/library/edition/manuscript.md",
      "/library",
      "book",
      "book-2",
      "Third book wording.",
    ));
    await waitFor(() => expectCleanSave(saveBook));
    expect(onChanged).toHaveBeenCalledTimes(3);
    expect(screen.queryByText(/knowledge/i)).not.toBeInTheDocument();
  });

  it("surfaces a refused save without inventing a hash and retries against the read hash", async () => {
    vi.mocked(commands.translationInstructionsSave)
      .mockResolvedValueOnce({
        status: "error",
        error: "Manual instructions changed since they were loaded; reload and reconcile explicitly",
      })
      .mockResolvedValueOnce({
        status: "ok",
        data: view({ book: { text: "After retry.", hash: "book-retry" }, edition: { text: "Use British spelling.", hash: "edition-hash" } }),
      });
    const { onChanged } = renderPanel();
    const book = await screen.findByRole("textbox", { name: "instructions.manualInstructions.book" });
    await waitFor(() => expect(book).toHaveValue("Keep the irony."));
    const saveBook = screen.getByRole("button", { name: "instructions.manualInstructions.save.book" });
    expectCleanSave(saveBook);
    fireEvent.change(book, { target: { value: "Refused edit." } });
    expectDirtySave(saveBook);
    fireEvent.click(saveBook);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Manual instructions changed since they were loaded",
    );
    expect(onChanged).not.toHaveBeenCalled();
    expect(book).toHaveValue("Refused edit.");
    await waitFor(() => expectDirtySave(saveBook));

    fireEvent.change(book, { target: { value: "After retry." } });
    fireEvent.click(saveBook);
    await waitFor(() => expect(commands.translationInstructionsSave).toHaveBeenLastCalledWith(
      "/library/edition/manuscript.md",
      "/library",
      "book",
      "book-hash",
      "After retry.",
    ));
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
    await waitFor(() => expectCleanSave(saveBook));
    expect(book).toHaveValue("After retry.");
    expect(onChanged).toHaveBeenCalledTimes(1);
  });

  it("sends empty text to remove a home and adopts the null home from the command", async () => {
    vi.mocked(commands.translationInstructionsSave).mockResolvedValueOnce({
      status: "ok",
      data: view({ book: { text: "Keep the irony.", hash: "book-hash" }, edition: null }),
    });
    const { onChanged } = renderPanel();
    const edition = await screen.findByRole("textbox", { name: "instructions.manualInstructions.edition" });
    await waitFor(() => expect(edition).toHaveValue("Use British spelling."));
    const saveEdition = screen.getByRole("button", { name: "instructions.manualInstructions.save.edition" });
    expectCleanSave(saveEdition);
    fireEvent.change(edition, { target: { value: "" } });
    expectDirtySave(saveEdition);
    fireEvent.click(saveEdition);
    await waitFor(() => expect(commands.translationInstructionsSave).toHaveBeenCalledWith(
      "/library/edition/manuscript.md",
      "/library",
      "edition",
      "edition-hash",
      "",
    ));
    await waitFor(() => expect(edition).toHaveValue(""));
    await waitFor(() => expectCleanSave(saveEdition));
    expect(onChanged).toHaveBeenCalledTimes(1);
    expect(commands.translationInstructionsSave).toHaveBeenCalledTimes(1);
  });

  it("reloads the overlay projection after a manual instruction save inside the real EditionEditor", async () => {
    const workspace = {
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
        kind: "chapter" as const,
        source: "Source text.",
        text: "Accepted wording.",
        saved_text: "Accepted wording.",
        saved: true,
        accepted: true,
        edited_since_acceptance: false,
        retained: false,
        retired: false,
        observed_source_differs: false,
        acceptances: [{
          id: "current", accepted_at: "", source_manuscript: "", source: "", translation: "",
        }],
      }],
    };
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({
      status: "ok", data: { type: "opened", workspace },
    });
    vi.mocked(commands.translationInstructionsView).mockResolvedValue({
      status: "ok",
      data: view({ book: { text: "Initial guidance.", hash: "book-initial" } }),
    });
    vi.mocked(commands.translationInstructionsSave).mockResolvedValue({
      status: "ok",
      data: view({ book: { text: "Saved guidance.", hash: "book-saved" } }),
    });
    render(
      <EditionEditor
        bookPath="/library/edition/manuscript.md"
        libraryPath="/library"
        active
      />,
    );
    await screen.findByRole("textbox", { name: "editor.source" });
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.chapterTools" }), { button: 0 });
    expect(screen.queryByRole("tab", { name: "editor.toolsTab.knowledge" })).not.toBeInTheDocument();
    fireEvent.mouseDown(screen.getByRole("tab", { name: "editor.toolsTab.instructions" }), { button: 0 });
    const panel = await screen.findByTestId("instructions-panel");
    expect(panel).toBeVisible();
    expect(panel.closest("dialog")).toHaveClass("overflow-auto");
    const book = await screen.findByRole("textbox", { name: "instructions.manualInstructions.book" });
    await waitFor(() => expect(book).toHaveValue("Initial guidance."));
    const saveBook = screen.getByRole("button", { name: "instructions.manualInstructions.save.book" });
    expectCleanSave(saveBook);
    await waitFor(() => expect(commands.translationOverlays).toHaveBeenCalled());
    vi.mocked(commands.translationOverlays).mockClear();
    fireEvent.change(book, { target: { value: "Saved guidance." } });
    expectDirtySave(saveBook);
    fireEvent.click(saveBook);
    await waitFor(() => expect(commands.translationInstructionsSave).toHaveBeenCalledWith(
      "/library/edition/manuscript.md",
      "/library",
      "book",
      "book-initial",
      "Saved guidance.",
    ));
    await waitFor(() => expect(commands.translationOverlays).toHaveBeenCalled());
    expect(commands.translationOverlays).toHaveBeenCalledWith(
      "/library/edition/manuscript.md",
      "/library",
      "c0",
      "Source text.",
      "Accepted wording.",
    );
    expect(screen.queryByText("instructions.manualInstructions.hash")).not.toBeInTheDocument();
    expect(screen.queryByText("instructions.manualInstructions.none")).not.toBeInTheDocument();
    expect(screen.queryByTestId("knowledge-panel")).not.toBeInTheDocument();
    expect(screen.queryByTestId("knowledge-revision")).not.toBeInTheDocument();
  });
});
