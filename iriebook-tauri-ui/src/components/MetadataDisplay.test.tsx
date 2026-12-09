import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { AppProvider } from "../contexts/AppContext";
import { commands, type BookMetadata } from "../bindings";
import { MetadataDisplay } from "./MetadataDisplay";

vi.mock("./BookCoverTab", () => ({
  BookCoverTab: () => <div data-testid="book-cover-tab" />,
}));

vi.mock("./CoverImage", () => ({
  CoverImage: () => <div data-testid="cover-image" />,
}));

const metadata = {
  title: "Quiet Harbour",
  author: "A. Writer",
} as BookMetadata;

async function renderDisplay(onEdit = vi.fn()) {
  await act(async () => {
    render(
      <AppProvider>
        <MetadataDisplay
          bookPath="/tmp/book.md"
          coverImagePath="/tmp/book/cover.jpg"
          workspaceRoot="/tmp/workspace"
          metadata={metadata}
          onReplaceCover={vi.fn()}
          onEdit={onEdit}
        />
      </AppProvider>
    );
  });
  return { onEdit };
}

describe("MetadataDisplay", () => {
  afterEach(cleanup);

  it("keeps the folder action icon-only and drops the View Book label", async () => {
    vi.mocked(commands.getBookOutputs).mockResolvedValueOnce({
      status: "ok",
      data: [
        { format: "epub", display_name: "epub", path: "/tmp/book.epub" },
        { format: "azw3", display_name: "azw3", path: "/tmp/book.azw3" },
      ],
    });

    await renderDisplay();

    const folder = screen.getByRole("button", {
      name: "common.actions.openFolder",
    });
    expect(folder).toHaveTextContent("");
    expect(folder).toHaveAttribute("title", "common.actions.openFolder");

    expect(await screen.findByRole("button", { name: "epub" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "azw3" })).toBeInTheDocument();
    expect(screen.queryByText("books.viewer.viewBook")).not.toBeInTheDocument();
  });

  it("places the tabs in the same toolbar in Metadata, Cover, PDF Profile order", async () => {
    await renderDisplay();

    const tablist = screen.getByRole("tablist");
    const folder = screen.getByRole("button", {
      name: "common.actions.openFolder",
    });

    expect(tablist.parentElement).toContainElement(folder);
    expect(
      within(tablist)
        .getAllByRole("tab")
        .map((tab) => tab.textContent)
    ).toEqual(["Metadata", "cover.open", "PDF Profile"]);
  });

  it("puts the metadata pencil in the metadata view and calls onEdit", async () => {
    const user = userEvent.setup();
    const { onEdit } = await renderDisplay();

    const panel = screen.getByRole("tabpanel");
    const view = within(panel).getByTestId("metadata-view");
    const pencil = within(view).getByRole("button", {
      name: "books.viewer.editMetadata",
    });

    expect(pencil.parentElement).toBe(view);
    expect(pencil).toHaveClass("absolute", "right-0", "top-0");
    expect(pencil).toHaveAttribute("title", "books.viewer.editMetadata");
    await user.click(pencil);
    expect(onEdit).toHaveBeenCalledTimes(1);
  });

  it("keeps the cover tab reachable from the compact toolbar", async () => {
    const user = userEvent.setup();
    await renderDisplay();

    await user.click(screen.getByRole("tab", { name: "cover.open" }));
    expect(screen.getByTestId("book-cover-tab")).toBeInTheDocument();
  });

  it("shows the shared PDF profile without a per-book picker", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.getBookPdfProfile).mockResolvedValueOnce({
      status: "ok",
      data: {
        active_profile: "bookbite",
        available_profiles: [],
        active_label: "Bookbite",
        width: "148mm",
        height: "210mm",
        identifier_display: "simple",
        profile_path: "/tmp/book/profiles/pdf/bookbite/profile.json",
      },
    });

    await renderDisplay();
    await user.click(screen.getByRole("tab", { name: "PDF Profile" }));

    expect(screen.getByText("Bookbite (148mm x 210mm)")).toBeInTheDocument();
    expect(screen.getByText("pdfProfile.book.globalProfile")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Edit profile.json" })).toBeEnabled();
  });

  it("keeps the selected detail tab when the viewer remounts", async () => {
    const user = userEvent.setup();

    function Harness() {
      const [visible, setVisible] = useState(true);
      return (
        <>
          <button type="button" onClick={() => setVisible((value) => !value)}>
            remount viewer
          </button>
          {visible && (
            <MetadataDisplay
              bookPath="/tmp/book.md"
              coverImagePath="/tmp/book/cover.jpg"
              workspaceRoot="/tmp/workspace"
              metadata={metadata}
              onReplaceCover={vi.fn()}
              onEdit={vi.fn()}
            />
          )}
        </>
      );
    }

    await act(async () => {
      render(
        <AppProvider>
          <Harness />
        </AppProvider>
      );
    });

    await user.click(screen.getByRole("tab", { name: "cover.open" }));
    expect(screen.getByTestId("book-cover-tab")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "remount viewer" }));
    await user.click(screen.getByRole("button", { name: "remount viewer" }));

    expect(
      await screen.findByRole("tab", { name: "cover.open" })
    ).toHaveAttribute("aria-selected", "true");
    expect(screen.getByTestId("book-cover-tab")).toBeInTheDocument();
  });
});
