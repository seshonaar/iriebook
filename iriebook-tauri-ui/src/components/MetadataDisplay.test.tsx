import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { setPublicationOptions } from "../contexts/actions";
import { commands, type BookMetadata, type BookOutputLink } from "../bindings";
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
        {
          format: "epub",
          display_name: "epub",
          path: "/tmp/book.epub",
          status: { state: "fresh", built_at: "2026-12-30T10:00:00Z" },
        },
        {
          format: "azw3",
          display_name: "azw3",
          path: "/tmp/book.azw3",
          status: { state: "unknown" },
        },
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

  it("places the tabs in the same toolbar in Metadata, Cover, PDF Profile, Style order", async () => {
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
    ).toEqual(["Metadata", "cover.open", "PDF Profile", "style.tab"]);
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

  it("keeps the style tab reachable from the compact toolbar", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.getBookStyleOptions).mockResolvedValueOnce({
      status: "ok",
      data: {
        title_page_series_star: "✦",
        scene_break: "❦",
        previous_books_enabled: true,
        previous_books_heading: "Cărțile anterioare",
      },
    });
    await renderDisplay();

    await user.click(screen.getByRole("tab", { name: "style.tab" }));
    expect(await screen.findByTestId("style-options")).toBeInTheDocument();
  });

  it("shows the friendly PDF profile summary and opens the editor", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.getBookPdfProfile).mockResolvedValueOnce({
      status: "ok",
      data: {
        active_profile: "bookbite",
        active_label: "Bookbite",
        width: "148mm",
        height: "210mm",
        identifier_display: "simple",
        profile_path: "/tmp/book/profiles/pdf/bookbite/profile.json",
      },
    });
    vi.mocked(commands.getBookPdfProfileDocument).mockResolvedValueOnce({
      status: "ok",
      data: {
        id: "bookbite",
        label: "Bookbite",
        page: { width: "148mm", height: "210mm" },
        title_page: { bottom_lines: [] },
        render: {},
        copyright: { type: "standard" },
        identifier_display: "simple",
        readonly: true,
      },
    });

    await renderDisplay();
    await user.click(screen.getByRole("tab", { name: "PDF Profile" }));

    const summary = screen.getByTestId("pdf-profile-summary");
    expect(summary).toHaveTextContent("Bookbite");
    expect(summary).toHaveTextContent("148mm × 210mm");
    expect(summary).toHaveTextContent("pdfProfile.book.globalProfile");

    await user.click(screen.getByTestId("pdf-profile-edit-open"));

    expect(await screen.findByTestId("pdf-profile-editor")).toBeInTheDocument();
    expect(commands.getBookPdfProfileDocument).toHaveBeenCalledWith("/tmp/book.md");
  });

  it("keeps the raw profile.json editor in the three-dots menu", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.getBookPdfProfile).mockResolvedValueOnce({
      status: "ok",
      data: {
        active_profile: "bookbite",
        active_label: "Bookbite",
        width: "148mm",
        height: "210mm",
        identifier_display: "simple",
        profile_path: "/tmp/book/profiles/pdf/bookbite/profile.json",
      },
    });

    await renderDisplay();
    await user.click(screen.getByRole("button", { name: "common.actions.more" }));

    const item = screen.getByTestId("pdf-profile-edit-json");
    expect(item).toHaveTextContent("pdfProfile.summary.editJson");

    await user.click(item);

    expect(commands.openFile).toHaveBeenCalledWith(
      "/tmp/book/profiles/pdf/bookbite/profile.json"
    );
  });

  it("refreshes output freshness after a publication option change", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.getBookOutputs).mockClear();
    vi.mocked(commands.getBookOutputs)
      .mockResolvedValueOnce({
        status: "ok",
        data: [
          {
            format: "epub",
            display_name: "epub",
            path: "/tmp/book.epub",
            status: { state: "fresh", built_at: "2026-12-30T10:00:00Z" },
          },
        ],
      })
      .mockResolvedValueOnce({
        status: "ok",
        data: [
          {
            format: "epub",
            display_name: "epub",
            path: "/tmp/book.epub",
            status: {
              state: "outdated",
              built_at: "2026-12-30T10:00:00Z",
              reasons: ["cover_embedding_changed"],
            },
          },
        ],
      });

    function Harness() {
      const { dispatch } = useAppContext();
      return (
        <>
          <button
            type="button"
            onClick={() =>
              dispatch(
                setPublicationOptions({
                  embed_cover: false,
                  epub: true,
                  pdf: true,
                  azw3: true,
                  pdf_profile: "draft_2_digital",
                })
              )
            }
          >
            toggle embed cover
          </button>
          <MetadataDisplay
            bookPath="/tmp/book.md"
            coverImagePath="/tmp/book/cover.jpg"
            workspaceRoot="/tmp/workspace"
            metadata={metadata}
            onReplaceCover={vi.fn()}
            onEdit={vi.fn()}
          />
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

    const link = await screen.findByRole("button", { name: "epub" });
    expect(link).toHaveClass("text-sky-300");

    await user.click(screen.getByRole("button", { name: "toggle embed cover" }));

    await waitFor(() => expect(commands.getBookOutputs).toHaveBeenCalledTimes(2));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "epub" })).toHaveClass("text-amber-300")
    );
  });

  it("renders the detail tabs before pending output freshness resolves", async () => {
    let resolveOutputs!: (value: { status: "ok"; data: BookOutputLink[] }) => void;
    const pending = new Promise<{ status: "ok"; data: BookOutputLink[] }>((resolve) => {
      resolveOutputs = resolve;
    });
    vi.mocked(commands.getBookOutputs).mockClear();
    vi.mocked(commands.getBookOutputs).mockReturnValueOnce(pending as never);

    await renderDisplay();

    expect(screen.getByRole("tablist")).toBeInTheDocument();
    expect(screen.getByTestId("metadata-view")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "epub" })).not.toBeInTheDocument();

    await act(async () => {
      resolveOutputs({
        status: "ok",
        data: [
          {
            format: "epub",
            display_name: "epub",
            path: "/tmp/book.epub",
            status: { state: "fresh", built_at: "2026-12-30T10:00:00Z" },
          },
        ],
      });
    });

    expect(await screen.findByRole("button", { name: "epub" })).toHaveClass("text-sky-300");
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
