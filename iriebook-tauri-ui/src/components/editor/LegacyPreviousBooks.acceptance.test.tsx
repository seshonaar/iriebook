//! Acceptance for the user-facing previous-books status vocabulary.
//!
//! Uses the real English locale so the retired unregistered status and the
//! inclusive no-previous-books wording are verified on the publication panel.

import { afterEach, describe, expect, it, vi } from "vitest";
vi.unmock("react-i18next");

import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import i18n from "../../i18n/config";
import {
  commands,
  type PublicationActionView,
  type PublicationRunView,
  type PublicationView,
} from "../../bindings";
import { PublicationPanel } from "./PublicationPanel";

function view(): PublicationView {
  return {
    context: {
      state: "ready",
      edition_id: "edition-1",
      source_id: "source-1",
      title: "Edition",
      language: {
        language: "en",
        support: "tested",
        selection: "edition",
        mismatch: null,
        invalid_metadata_language: null,
      },
      options: { embed_cover: true, epub: true, pdf: false, azw3: false },
    },
    readiness: {
      state: "ready",
      fingerprint: "fingerprint-1",
      facts: [],
      chapters: [
        {
          chapter: "chapter-1",
          published: true,
          excluded: false,
          retained: false,
          acceptance: "current",
          source_status: "current",
          affected: false,
          unresolved_change_ids: [],
          facts: [],
        },
      ],
      retained_pending_decision: [],
      empty_publication_content: false,
      published_chapter_count: 1,
      assessment: null,
      limitations: ["readiness_excludes_markdown_structure"],
      confirmation_required: false,
    },
    active_attempt: null,
    prepared_attempt: null,
    attempt_store_issue: null,
  };
}

function runWithSeries(series: PublicationRunView["series"]): PublicationRunView {
  return {
    attempt_id: "attempt-1",
    requested: { embed_cover: true, epub: true, pdf: false, azw3: false },
    produced: ["epub"],
    missing: [],
    unexpected: [],
    failure: null,
    complete: true,
    terminal: true,
    validation_error: null,
    structural_failure: false,
    readiness_unavailable: null,
    language: {
      language: "en",
      support: "tested",
      selection: "edition",
      mismatch: null,
      invalid_metadata_language: null,
    },
    limitations: ["readiness_excludes_markdown_structure"],
    publication_limitations: [],
    series,
    outputs: {
      markdown: "/edition/yard/fixed.md",
      summary: null,
      epub: "/edition/yard/book.epub",
      pdf: null,
      azw3: null,
    },
  };
}

function actionWithSeries(series: PublicationRunView["series"]): PublicationActionView {
  return {
    view: view(),
    prepared: null,
    run: runWithSeries(series),
    failure: null,
  };
}

describe("Legacy previous-books selection acceptance", () => {
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it("uses the inclusive no-previous-books wording and retains skipped-legacy facts without an unregistered status", async () => {
    vi.mocked(commands.publicationView).mockResolvedValue({ status: "ok", data: view() });
    vi.mocked(commands.publicationStart).mockResolvedValue({
      status: "ok",
      data: actionWithSeries({
        status: { status: "no_previous_books" },
        selected: [],
        issues: [],
        facts: [{ fact: "unregistered_candidates_skipped", count: 2 }],
      }),
    });

    await act(async () => {
      render(
        <I18nextProvider i18n={i18n}>
          <PublicationPanel
            bookPath="/edition/manuscript.md"
            libraryPath="/library"
            active
            disabled={false}
            dirty={false}
            revision="r1"
          />
        </I18nextProvider>,
      );
    });
    await screen.findByTestId("publication-readiness-ready");

    expect(i18n.exists("translation.publication.series.status.unregistered")).toBe(false);
    expect(i18n.t("translation.publication.series.status.no_previous_books")).toBe(
      "No earlier eligible book was found in this series.",
    );

    fireEvent.click(screen.getByTestId("publication-publish"));
    await waitFor(() => expect(commands.publicationStart).toHaveBeenCalledTimes(1));

    expect(
      await screen.findByText("No earlier eligible book was found in this series."),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("No eligible registered previous book was found."),
    ).not.toBeInTheDocument();
    expect(
      screen.getByText(
        "2 unregistered candidate(s) were skipped; this does not mean there were no previous books.",
      ),
    ).toBeInTheDocument();
  });
});
