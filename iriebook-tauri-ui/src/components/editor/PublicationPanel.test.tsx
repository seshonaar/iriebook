import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type PublicationActionView, type PublicationPreviewView, type PublicationView, type PreparedAttemptView } from "../../bindings";
import { PublicationPanel } from "./PublicationPanel";

function language() {
  return {
    language: "en",
    support: "tested" as const,
    selection: "edition" as const,
    mismatch: null,
    invalid_metadata_language: null,
  };
}

function chapter() {
  return {
    chapter: "chapter-1",
    published: true,
    excluded: false,
    retained: false,
    acceptance: "current" as const,
    source_status: "current" as const,
    affected: false,
    unresolved_change_ids: [],
    facts: [],
  };
}

function view(overrides: Partial<PublicationView> = {}): PublicationView {
  return {
    context: {
      state: "ready",
      edition_id: "edition-1",
      source_id: "source-1",
      title: "Edition",
      language: language(),
      options: { embed_cover: true, epub: true, pdf: false, azw3: false },
    },
    readiness: {
      state: "ready",
      fingerprint: "fingerprint-1",
      facts: ["unknown_source_coverage"],
      chapters: [chapter()],
      retained_pending_decision: [],
      empty_publication_content: false,
      published_chapter_count: 1,
      assessment: null,
      limitations: ["readiness_excludes_markdown_structure"],
      confirmation_required: true,
    },
    active_attempt: null,
    prepared_attempt: null,
    attempt_store_issue: null,
    ...overrides,
  };
}

function warningFreeView(): PublicationView {
  const base = view();
  return {
    ...base,
    readiness: base.readiness?.state === "ready"
      ? { ...base.readiness, facts: [], confirmation_required: false }
      : base.readiness,
  };
}

function prepared(overrides: Partial<PreparedAttemptView> = {}): PreparedAttemptView {
  return {
    id: "attempt-1",
    edition_id: "edition-1",
    request: { embed_cover: true, epub: true, pdf: false, azw3: false },
    readiness_fingerprint: "fingerprint-1",
    readiness_requires_confirmation: true,
    readiness_unavailable: null,
    ...overrides,
  };
}

function action(overrides: Partial<PublicationActionView> = {}): PublicationActionView {
  return {
    view: view(),
    prepared: null,
    run: null,
    failure: null,
    ...overrides,
  };
}

function run(overrides: Partial<NonNullable<PublicationActionView["run"]>> = {}) {
  return {
    attempt_id: "attempt-1",
    requested: { embed_cover: true, epub: true, pdf: false, azw3: false },
    produced: ["epub" as const],
    missing: [],
    unexpected: [],
    failure: null,
    complete: true,
    terminal: true,
    validation_error: null,
    structural_failure: false,
    readiness_unavailable: null,
    language: language(),
    limitations: ["readiness_excludes_markdown_structure" as const],
    publication_limitations: [],
    series: null,
    outputs: {
      markdown: "/edition/yard/fixed.md",
      summary: null,
      epub: "/edition/yard/book.epub",
      pdf: null,
      azw3: null,
    },
    ...overrides,
  };
}

function preview(runValue = run({ attempt_id: null, terminal: false })): PublicationPreviewView {
  return { context: view().context, run: runValue, failure: null };
}

describe("PublicationPanel", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.publicationView).mockResolvedValue({ status: "ok", data: view() });
    vi.mocked(commands.publicationStart).mockResolvedValue({ status: "ok", data: action({ run: run() }) });
    vi.mocked(commands.publicationConfirm).mockResolvedValue({ status: "ok", data: action({ run: run() }) });
    vi.mocked(commands.publicationResume).mockResolvedValue({ status: "ok", data: action({ run: run() }) });
    vi.mocked(commands.publicationAbandon).mockResolvedValue({ status: "ok", data: action() });
    vi.mocked(commands.publicationPreview).mockResolvedValue({ status: "ok", data: preview() });
  });

  it("renders warnings, language, fingerprint and the structural limitation", async () => {
    render(<PublicationPanel bookPath="/edition/manuscript.md" libraryPath="/library" active disabled={false} dirty={false} revision="r1" />);
    expect(await screen.findByTestId("publication-readiness-ready")).toBeInTheDocument();
    expect(screen.getByTestId("publication-fingerprint")).toHaveTextContent("fingerprint-1");
    expect(
      screen.getAllByText("translation.publication.fact.unknown_source_coverage").length,
    ).toBeGreaterThan(0);
    expect(
      screen.getByText(
        "translation.publication.limitation.readiness_excludes_markdown_structure",
      ),
    ).toBeInTheDocument();
    expect(screen.getByTestId("publication-confirmation-required")).toBeInTheDocument();
    expect(screen.getByTestId("publication-context")).toHaveTextContent(
      "translation.publication.language.support.tested",
    );
  });

  it("runs a warning-free publish through one start action and never calls confirm", async () => {
    vi.mocked(commands.publicationView).mockResolvedValue({ status: "ok", data: warningFreeView() });
    render(<PublicationPanel bookPath="/edition/manuscript.md" libraryPath="/library" active disabled={false} dirty={false} revision="r1" />);
    await screen.findByTestId("publication-readiness-ready");
    fireEvent.click(screen.getByTestId("publication-publish"));
    await waitFor(() => expect(commands.publicationStart).toHaveBeenCalledTimes(1));
    expect(commands.publicationConfirm).not.toHaveBeenCalled();
    expect(await screen.findByTestId("publication-run")).toBeInTheDocument();
  });

  it("shows the prepared attempt and confirms with the exposed fingerprint", async () => {
    const preparedAttempt = prepared();
    vi.mocked(commands.publicationStart).mockResolvedValue({
      status: "ok",
      data: action({ prepared: preparedAttempt }),
    });
    render(<PublicationPanel bookPath="/edition/manuscript.md" libraryPath="/library" active disabled={false} dirty={false} revision="r1" />);
    await screen.findByTestId("publication-readiness-ready");
    fireEvent.click(screen.getByTestId("publication-publish"));
    expect(await screen.findByTestId("publication-confirm-dialog")).toBeInTheDocument();
    expect(screen.getByTestId("publication-confirm-fingerprint")).toHaveTextContent("fingerprint-1");
    expect(commands.publicationStart).toHaveBeenCalledWith(
      "/edition/manuscript.md",
      "/library",
      { fingerprint: null, acknowledge_readiness_unavailable: false },
    );
    fireEvent.click(screen.getByTestId("publication-confirm"));
    await waitFor(() => expect(commands.publicationConfirm).toHaveBeenCalledWith(
      "/edition/manuscript.md",
      "/library",
      "attempt-1",
      { fingerprint: "fingerprint-1", acknowledge_readiness_unavailable: false },
    ));
  });

  it("renders ContextMismatch as readiness unavailable and requires an explicit acknowledgement", async () => {
    const unavailable = view({
      readiness: {
        state: "unavailable",
        reason: { reason: "context_mismatch" },
      },
    });
    vi.mocked(commands.publicationView).mockResolvedValue({ status: "ok", data: unavailable });
    vi.mocked(commands.publicationStart)
      .mockResolvedValueOnce({
        status: "ok",
        data: action({
          view: unavailable,
          failure: {
            code: { code: "readiness_unavailable_acknowledgement_required" },
            message: null,
          },
        }),
      })
      .mockResolvedValueOnce({ status: "ok", data: action({ view: unavailable, run: run() }) });
    render(<PublicationPanel bookPath="/edition/manuscript.md" libraryPath="/library" active disabled={false} dirty={false} revision="r1" />);
    expect(await screen.findByTestId("publication-readiness-unavailable")).toBeInTheDocument();
    expect(
      screen.getByText("translation.publication.readinessUnavailable.title"),
    ).toBeInTheDocument();
    expect(
      screen.getByText("translation.publication.reason.context_mismatch"),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("publication-publish"));
    expect(await screen.findByTestId("publication-unavailable-dialog")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("publication-acknowledge-unavailable"));
    await waitFor(() => expect(commands.publicationStart).toHaveBeenLastCalledWith(
      "/edition/manuscript.md",
      "/library",
      { fingerprint: null, acknowledge_readiness_unavailable: true },
    ));
  });

  it("previews without opening a confirmation path", async () => {
    render(<PublicationPanel bookPath="/edition/manuscript.md" libraryPath="/library" active disabled={false} dirty={false} revision="r1" />);
    await screen.findByTestId("publication-readiness-ready");
    fireEvent.click(screen.getByTestId("publication-preview"));
    await waitFor(() => expect(commands.publicationPreview).toHaveBeenCalledTimes(1));
    expect(commands.publicationStart).not.toHaveBeenCalled();
    expect(await screen.findByTestId("publication-preview-run")).toBeInTheDocument();
  });

  it("points a structural validation failure back to the readiness limitation", async () => {
    vi.mocked(commands.publicationStart).mockResolvedValue({
      status: "ok",
      data: action({
        run: run({
          complete: false,
          terminal: false,
          failure: "execution_failed",
          validation_error: "single quote found",
          structural_failure: true,
        }),
      }),
    });
    render(<PublicationPanel bookPath="/edition/manuscript.md" libraryPath="/library" active disabled={false} dirty={false} revision="r1" />);
    await screen.findByTestId("publication-readiness-ready");
    fireEvent.click(screen.getByTestId("publication-publish"));
    expect(
      await screen.findByText("translation.publication.run.structuralFailure"),
    ).toBeInTheDocument();
    expect(
      screen.getAllByText(
        "translation.publication.limitation.readiness_excludes_markdown_structure",
      ).length,
    ).toBeGreaterThan(0);
  });

  it("never claims there were no previous books when unregistered candidates were skipped", async () => {
    vi.mocked(commands.publicationStart).mockResolvedValue({
      status: "ok",
      data: action({
        run: run({
          series: {
            status: { status: "no_previous_books" },
            selected: [],
            issues: [],
            facts: [{ fact: "unregistered_candidates_skipped", count: 2 }],
          },
        }),
      }),
    });
    render(<PublicationPanel bookPath="/edition/manuscript.md" libraryPath="/library" active disabled={false} dirty={false} revision="r1" />);
    await screen.findByTestId("publication-readiness-ready");
    fireEvent.click(screen.getByTestId("publication-publish"));
    expect(
      await screen.findByText("translation.publication.series.unregisteredSkipped"),
    ).toBeInTheDocument();
  });

  it("distinguishes nothing published from an empty manuscript", async () => {
    const base = view();
    vi.mocked(commands.publicationView).mockResolvedValue({
      status: "ok",
      data: {
        ...base,
        readiness: {
          ...(base.readiness as Extract<NonNullable<PublicationView["readiness"]>, { state: "ready" }>),
          empty_publication_content: true,
          published_chapter_count: 0,
        },
      },
    });
    const first = render(<PublicationPanel bookPath="/edition/manuscript.md" libraryPath="/library" active disabled={false} dirty={false} revision="r1" />);
    expect(await screen.findByTestId("publication-empty")).toHaveTextContent(
      "translation.publication.empty.nothingPublished",
    );
    first.unmount();

    vi.mocked(commands.publicationView).mockResolvedValue({
      status: "ok",
      data: {
        ...base,
        readiness: {
          ...(base.readiness as Extract<NonNullable<PublicationView["readiness"]>, { state: "ready" }>),
          empty_publication_content: true,
          published_chapter_count: 1,
        },
      },
    });
    render(<PublicationPanel bookPath="/edition/manuscript.md" libraryPath="/library" active disabled={false} dirty={false} revision="r1" />);
    expect(await screen.findByTestId("publication-empty")).toHaveTextContent(
      "translation.publication.empty.manuscriptEmpty",
    );
  });

  it("shows a typed store issue and disables publication without disabling preview", async () => {
    vi.mocked(commands.publicationView).mockResolvedValue({
      status: "ok",
      data: view({
        attempt_store_issue: {
          code: { code: "attempt_store_unavailable" },
          message: "no store",
        },
      }),
    });
    render(<PublicationPanel bookPath="/edition/manuscript.md" libraryPath="/library" active disabled={false} dirty={false} revision="r1" />);
    expect(await screen.findByTestId("publication-store-issue")).toBeInTheDocument();
    expect(screen.getByTestId("publication-publish")).toBeDisabled();
    expect(screen.getByTestId("publication-preview")).not.toBeDisabled();
  });

  it("disables preview and publish while the editor has unsaved changes", async () => {
    render(<PublicationPanel bookPath="/edition/manuscript.md" libraryPath="/library" active disabled={false} dirty revision="r1" />);
    await screen.findByTestId("publication-readiness-ready");
    expect(screen.getByTestId("publication-publish")).toBeDisabled();
    expect(screen.getByTestId("publication-preview")).toBeDisabled();
    expect(screen.getByTestId("publication-dirty")).toBeInTheDocument();
  });

  it("offers resume and abandon for an unresolved active attempt", async () => {
    const active = {
      id: "attempt-2",
      edition_id: "edition-1",
      state: { state: "planned" as const },
      request: { embed_cover: true, epub: true, pdf: false, azw3: false },
      readiness_fingerprint: "fingerprint-1",
      readiness_requires_confirmation: true,
      readiness_unavailable: null,
      confirmation: null,
      confirmation_status: { status: "missing" as const },
      created_at: "2026-11-13T00:00:00Z",
      updated_at: "2026-11-13T00:00:00Z",
    };
    vi.mocked(commands.publicationView).mockResolvedValue({
      status: "ok",
      data: view({ active_attempt: active }),
    });
    render(<PublicationPanel bookPath="/edition/manuscript.md" libraryPath="/library" active disabled={false} dirty={false} revision="r1" />);
    expect(await screen.findByTestId("publication-active-attempt")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("publication-resume"));
    await waitFor(() => expect(commands.publicationResume).toHaveBeenCalledWith(
      "/edition/manuscript.md",
      "/library",
      "attempt-2",
    ));
  });
});
