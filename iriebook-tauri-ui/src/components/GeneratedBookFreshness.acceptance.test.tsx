//! Acceptance for generated book freshness on the book-detail toolbar.
//!
//! Uses the real English locale resources (the shared test setup mocks
//! `useTranslation` as an identity function elsewhere) so tooltip text,
//! every stale reason, state colors/icons, output opening, and refresh after
//! publication-option or cover-path changes are verified end to end.

import { afterEach, describe, expect, it, vi } from "vitest";
vi.unmock("react-i18next");

import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { I18nextProvider } from "react-i18next";
import i18n from "../i18n/config";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { setPublicationOptions } from "../contexts/actions";
import { commands, type BookMetadata, type BookOutputLink, type PublicationOutputStaleReason } from "../bindings";
import { MetadataDisplay } from "./MetadataDisplay";

vi.mock("./BookCoverTab", () => ({
  BookCoverTab: () => <div data-testid="book-cover-tab" />,
}));

vi.mock("./CoverImage", () => ({
  CoverImage: () => <div data-testid="cover-image" />,
}));

const metadata = {
  title: "Synthetic Book",
  author: "Synthetic Author",
} as BookMetadata;

const ALL_REASONS: Array<[PublicationOutputStaleReason, string]> = [
  ["manuscript_changed", "Manuscript changed"],
  ["metadata_changed", "Metadata or language changed"],
  ["cover_changed", "Cover changed"],
  ["cover_embedding_changed", "Embed cover setting changed"],
  ["content_images_changed", "Content images changed"],
  ["book_config_changed", "Replacement rules changed"],
  ["copyright_changed", "Copyright text changed"],
  ["pdf_profile_changed", "PDF profile changed"],
  ["generator_changed", "IrieBook generator changed"],
  ["output_changed", "Output file was modified outside IrieBook"],
];

function freshOutput(overrides: Partial<BookOutputLink> = {}): BookOutputLink {
  return {
    format: "epub",
    path: "/tmp/synthetic-book/yard/synthetic-author-synthetic-book.epub",
    display_name: "epub",
    status: { state: "fresh", built_at: "2026-12-30T10:00:00Z" },
    ...overrides,
  };
}

function outdatedOutput(overrides: Partial<BookOutputLink> = {}): BookOutputLink {
  return {
    format: "pdf",
    path: "/tmp/synthetic-book/yard/draft_2_digital/synthetic-author-synthetic-book.pdf",
    display_name: "Draft2Digital",
    status: {
      state: "outdated",
      built_at: "2026-12-30T10:00:00Z",
      reasons: ALL_REASONS.map(([reason]) => reason),
    },
    ...overrides,
  };
}

function unknownOutput(overrides: Partial<BookOutputLink> = {}): BookOutputLink {
  return {
    format: "azw3",
    path: "/tmp/synthetic-book/yard/synthetic-author-synthetic-book.azw3",
    display_name: "azw3",
    status: { state: "unknown" },
    ...overrides,
  };
}

function tree(bookPath: string, coverImagePath: string) {
  return (
    <I18nextProvider i18n={i18n}>
      <AppProvider>
        <MetadataDisplay
          bookPath={bookPath}
          coverImagePath={coverImagePath}
          workspaceRoot="/tmp/synthetic-workspace"
          metadata={metadata}
          onReplaceCover={vi.fn()}
          onEdit={vi.fn()}
        />
      </AppProvider>
    </I18nextProvider>
  );
}

async function renderDisplay(
  outputs: BookOutputLink[],
  bookPath = "/tmp/synthetic-book/book.md",
  coverImagePath = "/tmp/synthetic-book/cover.jpg"
) {
  vi.mocked(commands.getBookOutputs).mockResolvedValueOnce({
    status: "ok",
    data: outputs,
  });
  let view!: ReturnType<typeof render>;
  await act(async () => {
    view = render(tree(bookPath, coverImagePath));
  });
  return view;
}

describe("Generated book freshness acceptance", () => {
  afterEach(() => {
    cleanup();
    vi.mocked(commands.getBookOutputs).mockReset();
    vi.mocked(commands.openFile).mockClear();
  });

  it("renders fresh, outdated, and unknown links with the documented colors, icons, and English tooltips", async () => {
    const user = userEvent.setup();
    await renderDisplay([freshOutput(), outdatedOutput(), unknownOutput()]);

    const fresh = await screen.findByRole("button", { name: "epub" });
    const outdated = screen.getByRole("button", { name: "Draft2Digital" });
    const unknown = screen.getByRole("button", { name: "azw3" });

    expect(fresh).toHaveClass("text-sky-300", "hover:text-sky-200");
    expect(fresh).toHaveAttribute("data-output-status", "fresh");
    expect(fresh.getAttribute("title")).toContain("Up to date");
    expect(fresh.getAttribute("title")).toContain("Built:");
    expect(fresh.getAttribute("title")).not.toContain("metadata.outputs");
    expect(within(fresh).queryByTestId("book-output-outdated-icon")).not.toBeInTheDocument();
    expect(within(fresh).queryByTestId("book-output-unknown-icon")).not.toBeInTheDocument();

    expect(outdated).toHaveClass("text-amber-300", "hover:text-amber-200");
    expect(outdated).toHaveAttribute("data-output-status", "outdated");
    expect(within(outdated).getByTestId("book-output-outdated-icon")).toBeInTheDocument();
    expect(within(outdated).queryByTestId("book-output-unknown-icon")).not.toBeInTheDocument();
    const outdatedTitle = outdated.getAttribute("title") ?? "";
    expect(outdatedTitle).toContain("Outdated");
    expect(outdatedTitle).toContain("Built:");
    expect(outdatedTitle).not.toContain("metadata.outputs");
    for (const [, label] of ALL_REASONS) {
      expect(outdatedTitle).toContain(label);
    }

    expect(unknown).toHaveClass("text-muted-foreground", "hover:text-foreground");
    expect(unknown).toHaveAttribute("data-output-status", "unknown");
    expect(within(unknown).getByTestId("book-output-unknown-icon")).toBeInTheDocument();
    expect(within(unknown).queryByTestId("book-output-outdated-icon")).not.toBeInTheDocument();
    expect(unknown.getAttribute("title")).toBe(
      "Build record unavailable — rebuild to verify"
    );

    await user.click(fresh);
    expect(commands.openFile).toHaveBeenCalledWith(freshOutput().path);
  });

  it("renders the detail panel immediately while freshness is pending and applies statuses when resolved", async () => {
    let resolveOutputs!: (value: { status: "ok"; data: BookOutputLink[] }) => void;
    const pending = new Promise<{ status: "ok"; data: BookOutputLink[] }>((resolve) => {
      resolveOutputs = resolve;
    });
    vi.mocked(commands.getBookOutputs).mockReturnValueOnce(pending as never);

    await act(async () => {
      render(tree("/tmp/synthetic-book/book.md", "/tmp/synthetic-book/cover.jpg"));
    });

    expect(screen.getByRole("tablist")).toBeInTheDocument();
    expect(screen.getByTestId("metadata-view")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "epub" })).not.toBeInTheDocument();

    await act(async () => {
      resolveOutputs({ status: "ok", data: [freshOutput()] });
    });

    const link = await screen.findByRole("button", { name: "epub" });
    expect(link).toHaveClass("text-sky-300");
    expect(link).toHaveAttribute("data-output-status", "fresh");
    expect(link.getAttribute("title")).toContain("Up to date");
  });

  it("reloads output statuses after a publication option change", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.getBookOutputs)
      .mockResolvedValueOnce({ status: "ok", data: [freshOutput()] })
      .mockResolvedValueOnce({
        status: "ok",
        data: [
          freshOutput({
            status: {
              state: "outdated",
              built_at: "2026-12-30T10:00:00Z",
              reasons: ["cover_embedding_changed"],
            },
          }),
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
            bookPath="/tmp/synthetic-book/book.md"
            coverImagePath="/tmp/synthetic-book/cover.jpg"
            workspaceRoot="/tmp/synthetic-workspace"
            metadata={metadata}
            onReplaceCover={vi.fn()}
            onEdit={vi.fn()}
          />
        </>
      );
    }

    await act(async () => {
      render(
        <I18nextProvider i18n={i18n}>
          <AppProvider>
            <Harness />
          </AppProvider>
        </I18nextProvider>
      );
    });

    const link = await screen.findByRole("button", { name: "epub" });
    expect(link).toHaveClass("text-sky-300");

    await user.click(screen.getByRole("button", { name: "toggle embed cover" }));

    await waitFor(() => expect(commands.getBookOutputs).toHaveBeenCalledTimes(2));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "epub" })).toHaveClass("text-amber-300")
    );
    const refreshed = screen.getByRole("button", { name: "epub" });
    expect(refreshed.getAttribute("title")).toContain("Outdated");
    expect(refreshed.getAttribute("title")).toContain("Embed cover setting changed");
    expect(commands.getBookOutputs).toHaveBeenLastCalledWith("/tmp/synthetic-book/book.md");
  });

  it("reloads output statuses when the cover path changes", async () => {
    const view = await renderDisplay([freshOutput()], "/tmp/synthetic-book/book.md", "/tmp/synthetic-book/cover.jpg");
    const link = await screen.findByRole("button", { name: "epub" });
    expect(link).toHaveClass("text-sky-300");

    vi.mocked(commands.getBookOutputs).mockResolvedValueOnce({
      status: "ok",
      data: [
        freshOutput({
          status: {
            state: "outdated",
            built_at: "2026-12-30T10:00:00Z",
            reasons: ["cover_changed"],
          },
        }),
      ],
    });

    await act(async () => {
      view.rerender(tree("/tmp/synthetic-book/book.md", "/tmp/synthetic-book/replaced-cover.jpg"));
    });

    await waitFor(() => expect(commands.getBookOutputs).toHaveBeenCalledTimes(2));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "epub" })).toHaveClass("text-amber-300")
    );
    const refreshed = screen.getByRole("button", { name: "epub" });
    expect(refreshed.getAttribute("title")).toContain("Outdated");
    expect(refreshed.getAttribute("title")).toContain("Cover changed");
  });
});
