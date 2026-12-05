//! Acceptance for the book viewer surfaces that were intentionally hidden.
//!
//! The reader no longer mounts the Publication readiness box for translation
//! books; `PublicationPanel` stays in the codebase but has no production mount
//! point. The Cover panel's legacy state labels are covered by
//! `CoverPanel.test.tsx`, which pins their absence while keeping the adoption
//! state.

import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { AppProvider } from "../contexts/AppContext";
import type { BookInfo } from "../bindings";
import { BookViewer } from "./BookViewer";

vi.mock("./MetadataDisplay", () => ({
  MetadataDisplay: () => <div data-testid="metadata-display" />,
}));

const translationBook: BookInfo = {
  path: "/library/rebeliunea/manuscript.md",
  display_name: "Rebeliunea călăreților",
  selected: false,
  cover_image_path: "/library/rebeliunea/cover.jpg",
  metadata: null,
  google_docs_sync_info: null,
  git_changed_files: [],
  identity: {
    type: "translation",
    edition_id: "edition",
    source_id: "source",
    name: "Romanian",
    source_language: "en",
    target_language: "ro",
    source_path: "/library/source/manuscript.md",
    issues: [],
  },
};

describe("BookViewer hidden surfaces", () => {
  afterEach(cleanup);

  it("does not mount Publication readiness for a translation book", async () => {
    render(
      <AppProvider>
        <BookViewer
          book={translationBook}
          allBooks={[translationBook]}
          workspaceRoot="/library"
        />
      </AppProvider>
    );

    expect(await screen.findByTestId("metadata-display")).toBeInTheDocument();
    expect(
      screen.queryByTestId("book-publication-readiness")
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText("translation.publication.title")
    ).not.toBeInTheDocument();
  });
});
