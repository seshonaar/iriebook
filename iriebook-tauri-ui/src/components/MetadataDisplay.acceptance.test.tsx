//! Acceptance for the compact book-detail toolbar.
//!
//! Complements `MetadataDisplay.test.tsx` with the remaining surface: the
//! pencil keeps an sr-only accessible label for the native script selector, and
//! all three tabs switch to their panes in the toolbar order.

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { AppProvider } from "../contexts/AppContext";
import type { BookMetadata } from "../bindings";
import { MetadataDisplay } from "./MetadataDisplay";
import bindingsSource from "../bindings.ts?raw";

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

function display(bookPath: string) {
  return (
    <AppProvider>
      <MetadataDisplay
        key={bookPath}
        bookPath={bookPath}
        coverImagePath={bookPath.replace(".md", "/cover.jpg")}
        workspaceRoot="/tmp/workspace"
        metadata={metadata}
        onReplaceCover={vi.fn()}
        onEdit={vi.fn()}
      />
    </AppProvider>
  );
}

async function renderDisplay() {
  let view!: ReturnType<typeof render>;
  await act(async () => {
    view = render(display("/tmp/book.md"));
  });
  return view;
}

/// Labels may arrive translated or as i18n keys depending on test load order;
/// the stable facts are four tabs with the cover trigger second.
function assertOrder(tabs: HTMLElement[]) {
  expect(tabs).toHaveLength(4);
  expect(tabs[1]).toBe(screen.getByTestId("cover-panel-open"));
  expect(tabs[3]).toBe(screen.getByTestId("style-tab-open"));
  expect(tabs[0].textContent?.toLowerCase()).toContain("metadata");
  expect(tabs[2].textContent?.toLowerCase()).toContain("pdf");
}

describe("MetadataDisplay toolbar acceptance", () => {
  afterEach(cleanup);

  it("keeps the Edit Metadata label sr-only inside the floating pencil", async () => {
    await renderDisplay();

    const view = screen.getByTestId("metadata-view");
    const pencil = within(view).getByRole("button", {
      name: "books.viewer.editMetadata",
    });
    const label = within(pencil).getByText("books.viewer.editMetadata");

    expect(pencil).toHaveClass("absolute", "right-0", "top-0");
    expect(label).toHaveClass("sr-only");
    expect(pencil.parentElement).toBe(view);
  });

  it("keeps Cover selected when another book is opened", async () => {
    const user = userEvent.setup();
    const view = await renderDisplay();

    await user.click(within(screen.getByRole("tablist")).getAllByRole("tab")[1]);
    expect(screen.getByTestId("book-cover-tab")).toBeInTheDocument();

    await act(async () => {
      view.rerender(display("/tmp/other-book.md"));
    });

    const tabs = within(screen.getByRole("tablist")).getAllByRole("tab");
    expect(tabs[1]).toHaveAttribute("data-state", "active");
    expect(screen.getByTestId("book-cover-tab")).toBeInTheDocument();
    expect(screen.queryByTestId("metadata-view")).not.toBeInTheDocument();
  });

  it("keeps PDF Profile selected when another book is opened", async () => {
    const user = userEvent.setup();
    const view = await renderDisplay();

    await user.click(within(screen.getByRole("tablist")).getAllByRole("tab")[2]);
    expect(screen.getByTestId("pdf-profile-summary")).toBeInTheDocument();

    await act(async () => {
      view.rerender(display("/tmp/other-book.md"));
    });

    const tabs = within(screen.getByRole("tablist")).getAllByRole("tab");
    expect(tabs[2]).toHaveAttribute("data-state", "active");
    expect(screen.getByTestId("pdf-profile-summary")).toBeInTheDocument();
    expect(screen.queryByText("PDF embedded cover")).not.toBeInTheDocument();
    expect(screen.queryByText("Print cover")).not.toBeInTheDocument();
    expect(screen.queryByTestId("pdf-cover-note")).not.toBeInTheDocument();
    expect(screen.queryAllByTestId("cover-image")).toHaveLength(0);
  });

  it("removes the PDF-profile cover replacement surface", () => {
    expect(bindingsSource).not.toContain("replaceBookPdfProfileImage");
    expect(bindingsSource).not.toContain("replace_book_pdf_profile_image");
    expect(bindingsSource).not.toContain("PdfProfileImageKind");
  });

  it("switches Metadata, Cover, PDF Profile, and Style panes in the toolbar order", async () => {
    const user = userEvent.setup();
    await renderDisplay();

    const tabs = within(screen.getByRole("tablist")).getAllByRole("tab");
    assertOrder(tabs);

    expect(screen.getByTestId("metadata-view")).toBeInTheDocument();

    await user.click(tabs[1]);
    expect(screen.getByTestId("book-cover-tab")).toBeInTheDocument();
    expect(screen.queryByTestId("metadata-view")).not.toBeInTheDocument();

    await user.click(tabs[2]);
    expect(screen.getByTestId("pdf-profile-summary")).toBeInTheDocument();
    expect(screen.queryByText("PDF embedded cover")).not.toBeInTheDocument();
    expect(screen.queryByText("Print cover")).not.toBeInTheDocument();
    expect(screen.queryByTestId("pdf-cover-note")).not.toBeInTheDocument();
    expect(screen.queryAllByTestId("cover-image")).toHaveLength(0);

    await user.click(tabs[3]);
    expect(await screen.findByTestId("style-options")).toBeInTheDocument();
    expect(screen.queryByTestId("pdf-profile-summary")).not.toBeInTheDocument();

    await user.click(tabs[0]);
    expect(screen.getByTestId("metadata-view")).toBeInTheDocument();
    expect(screen.queryByTestId("book-cover-tab")).not.toBeInTheDocument();
  });
});
