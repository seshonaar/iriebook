import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type BookInfo } from "../bindings";
import { CreateEditionForm } from "./CreateEditionForm";

const source: BookInfo = { path: "/source.md", display_name: "Source", selected: true, metadata: { language: "ro" }, cover_image_path: null, google_docs_sync_info: null, git_changed_files: [] };

describe("CreateEditionForm", () => {
  beforeEach(() => vi.clearAllMocks());
  it("submits one typed creation request and returns the classified rescan", async () => {
    const onCreated = vi.fn();
    vi.mocked(commands.createTranslationEdition).mockResolvedValue({ status: "ok", data: { books: [], created_path: "/english/manuscript.md" } });
    render(<CreateEditionForm source={source} onCreated={onCreated} />);
    fireEvent.click(screen.getByRole("button", { name: "books.edition.create" }));
    fireEvent.change(screen.getByLabelText("books.edition.name"), { target: { value: "Literary English" } });
    fireEvent.change(screen.getByLabelText("books.edition.folder"), { target: { value: "english" } });
    fireEvent.change(screen.getByLabelText("books.edition.targetLanguage"), { target: { value: "en" } });
    fireEvent.click(screen.getByRole("button", { name: "books.edition.confirm" }));
    await waitFor(() => expect(onCreated).toHaveBeenCalledWith({ books: [], created_path: "/english/manuscript.md" }));
    expect(commands.createTranslationEdition).toHaveBeenCalledWith("/source.md", { name: "Literary English", folder_name: "english", source_language: "ro", target_language: "en" });
    expect(commands.createTranslationEdition).toHaveBeenCalledTimes(1);
  });
  it("does not offer creation from an edition", () => {
    render(<CreateEditionForm source={{ ...source, identity: { type: "translation", edition_id: "edition", source_id: "source", name: "English", source_language: "ro", target_language: "en", source_path: null, issues: [] } }} onCreated={vi.fn()} />);
    expect(screen.queryByRole("button", { name: "books.edition.create" })).not.toBeInTheDocument();
  });
  it("keeps entered fields on failure and does not publish a successful rescan", async () => {
    const onCreated = vi.fn();
    vi.mocked(commands.createTranslationEdition).mockResolvedValue({ status: "error", error: "Destination exists; files preserved" });
    render(<CreateEditionForm source={source} onCreated={onCreated} />);
    fireEvent.click(screen.getByRole("button", { name: "books.edition.create" }));
    for (const [label, value] of [["name", "English"], ["folder", "english"], ["targetLanguage", "en"]]) {
      fireEvent.change(screen.getByLabelText(`books.edition.${label}`), { target: { value } });
    }
    fireEvent.click(screen.getByRole("button", { name: "books.edition.confirm" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("files preserved");
    expect(screen.getByLabelText("books.edition.name")).toHaveValue("English");
    expect(onCreated).not.toHaveBeenCalled();
  });
});
