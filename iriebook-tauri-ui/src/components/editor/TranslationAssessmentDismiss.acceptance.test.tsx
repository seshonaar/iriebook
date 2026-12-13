import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type AssessmentView, type BookInfo, type EditorWorkspace, type OverlaySpan } from "../../bindings";
import { useAppContext, type AppState } from "../../contexts/AppContext";
import { TranslationsPanel } from "../TranslationsPanel";

vi.mock("../../contexts/AppContext", () => ({ useAppContext: vi.fn() }));

/**
 * Acceptance for `1e6fc6b`: dismissal is view state for one review session.
 *
 * The editor is deliberately kept mounted while the user moves between main tabs,
 * editions and libraries, so a dismissal survives in-session navigation. Only a new
 * app process starts a new review session and brings the skipped finding back. These
 * two boundaries are the contract at docs/translation-assessment-review.md; the
 * durable report is never read or written by either path.
 */

const TEXT = "One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n";
const edition: BookInfo = {
  path: "/novel/translations/en/manuscript.md", display_name: "English", selected: false, metadata: {},
  cover_image_path: null, google_docs_sync_info: null, git_changed_files: [],
  identity: { type: "translation", edition_id: "edition", source_id: "source", name: "English",
    source_language: "ro", target_language: "en", source_path: "/novel/original.md", issues: [] },
};

const workspace: EditorWorkspace = {
  requires_reconnect: false, edition_id: "edition", checkpoint_id: "checkpoint", revision: "r1",
  saved_revision: "r1", dirty: false, review: null, source_matches_at_last_refresh: false,
  chapters: [{ id: "c0", kind: "chapter", heading: "One", source: "Source", text: TEXT, saved_text: TEXT,
    saved: true, accepted: false, edited_since_acceptance: false, retained: false, retired: false,
    observed_source_differs: false, acceptances: [] }],
};

const start = TEXT.indexOf("The lantern burned low.");
const span: OverlaySpan = {
  id: "finding:first", side: "translation", kind: "finding", start, end: start + 21,
  snapshot_id: "snapshot", detail: "First issue.", suggested_text: null, finding_id: "first",
  knowledge_id: null, category: "phrasing", severity: "minor", target: "The lantern burned low.",
  applicability: "ready", source_term: null, preferred: null, change_id: null, action: null, target_state: null,
};

const assessment: AssessmentView = {
  chapter: "c0", operations: [], uninterpretable: null,
  report: {
    operation: "operation-1", provider: "fake", model: "deterministic", created_at: "2026-01-01T00:00:00Z",
    coverage: "complete", missing_batches: [], output_limited_batches: [], rejected_finding_count: 0,
    verdict: "needs_attention", planned_batches: 1, stale: false, changed_facts: [],
    findings: [{ id: "first", batch: 0, category: "phrasing", severity: "minor", target: "The lantern burned low.",
      rationale: "First issue.", suggestion: "Alt.", applicability: "ready", range_start: start,
      range_end: start + 21, navigation_start: start, navigation_end: start + 21, context_matches: true,
      snapshot_id: "snapshot" }],
  },
};

function state(activeTab: "translations" | "books"): AppState {
  return { books: [edition], viewedBookIndex: 0, selectedFolder: "/novel", activeTab } as unknown as AppState;
}

function mockContext(activeTab: "translations" | "books") {
  vi.mocked(useAppContext).mockReturnValue({ state: state(activeTab), dispatch: vi.fn() });
}

async function dismissFirstFinding() {
  const row = await screen.findByTestId("assessment-finding-first");
  fireEvent.click(within(row).getByText("translation.assessment.dismiss"));
  await waitFor(() => expect(screen.queryByTestId("assessment-finding-first")).not.toBeInTheDocument());
  expect(screen.getByTestId("assessment-dismissed")).toBeInTheDocument();
}

describe("dismissal session boundary", () => {
  beforeEach(() => {
    // jsdom does not provide the geometry CodeMirror uses to reveal a selection.
    Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
    Range.prototype.getBoundingClientRect = () => new DOMRect();
    vi.clearAllMocks();
    vi.mocked(commands.editorialInspectOpen).mockResolvedValue({ status: "ok", data: { type: "opened", workspace } });
    vi.mocked(commands.translationAssessmentView).mockResolvedValue({ status: "ok", data: assessment });
    vi.mocked(commands.translationOverlays).mockResolvedValue({
      status: "ok", data: { source_snapshot_id: "source", translation_snapshot_id: "snapshot", spans: [span] },
    });
  });

  it("keeps a dismissal while the mounted editor moves between tabs", async () => {
    mockContext("translations");
    const rendered = render(<TranslationsPanel />);
    await dismissFirstFinding();

    mockContext("books");
    rendered.rerender(<TranslationsPanel />);
    mockContext("translations");
    rendered.rerender(<TranslationsPanel />);

    expect(screen.queryByTestId("assessment-finding-first")).not.toBeInTheDocument();
    expect(screen.getByTestId("assessment-dismissed")).toBeInTheDocument();
  });

  it("brings a dismissed finding back when a new app process starts", async () => {
    mockContext("translations");
    const first = render(<TranslationsPanel />);
    await dismissFirstFinding();
    first.unmount();

    render(<TranslationsPanel />);

    expect(await screen.findByTestId("assessment-finding-first")).toBeInTheDocument();
    expect(screen.queryByTestId("assessment-dismissed")).not.toBeInTheDocument();
  });
});
