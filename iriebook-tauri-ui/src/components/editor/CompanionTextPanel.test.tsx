import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  commands,
  type CompanionActionView,
  type CompanionFailureView,
  type CompanionProposalCardView,
  type CompanionTextView,
} from "../../bindings";
import { CompanionTextPanel } from "./CompanionTextPanel";

const mocked = vi.mocked(commands);

function view(overrides: Partial<CompanionTextView> = {}): CompanionTextView {
  return {
    revision: "revision-1",
    owner: { state: "ready", edition_id: "edition-1" },
    source_identity: { kind: "original", source_id: "source-1" },
    source_language: "ro",
    target_language: "en",
    title: {
      target: "title",
      state: { state: "present", baseline: { kind: "title", value: "Edition title" }, text: "Edition title", byte_len: 13, is_utf8: true },
    },
    blurb: {
      target: "blurb",
      state: { state: "present", baseline: { kind: "blurb", bytes: [66], sha256: "sha" }, text: "Edition blurb", byte_len: 13, is_utf8: true },
    },
    proposals: [],
    store_issue: null,
    translator: { state: { state: "ready", name: "Local", model: "deterministic/echo", reasoning_effort: null } },
    ...overrides,
  };
}

function proposal(overrides: Partial<CompanionProposalCardView> = {}): CompanionProposalCardView {
  return {
    key: "key-1",
    id: "11111111-1111-4111-8111-111111111111",
    target: "title",
    proposed_text: "Titlu",
    provider: "deterministic",
    model: "deterministic/echo",
    source_language: "ro",
    target_language: "en",
    review_language: "en",
    created_at: "2026-01-01T00:00:00Z",
    source_stale: false,
    target_stale: false,
    target_equals_suggestion: false,
    source_identity_matches: true,
    applied: false,
    application_id: null,
    applied_at: null,
    current_target: { kind: "title", value: "Edition title" },
    target_is_utf8: true,
    available: true,
    source_error: null,
    target_error: null,
    ...overrides,
  };
}

function action(
  overrides: Partial<CompanionTextView> = {},
  failure: CompanionFailureView | null = null,
): CompanionActionView {
  return { view: view(overrides), failure };
}

describe("CompanionTextPanel", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocked.companionTextView.mockResolvedValue({ status: "ok", data: view() });
    mocked.companionTextGenerate.mockResolvedValue({ status: "ok", data: action() });
    mocked.companionTextApply.mockResolvedValue({ status: "ok", data: action() });
    mocked.companionTextReject.mockResolvedValue({ status: "ok", data: action() });
  });

  afterEach(() => cleanup());

  it("reads on mount and never generates automatically", async () => {
    render(<CompanionTextPanel bookPath="/library/edition/manuscript.md" libraryPath="/library" active disabled={false} />);
    expect(await screen.findByText("Edition title")).toBeInTheDocument();
    expect(screen.getByText("Edition blurb")).toBeInTheDocument();
    expect(mocked.companionTextView).toHaveBeenCalledWith("/library/edition/manuscript.md", "/library");
    expect(mocked.companionTextGenerate).not.toHaveBeenCalled();
    expect(mocked.companionTextApply).not.toHaveBeenCalled();
  });

  it("generates only the explicitly chosen target and does not apply it", async () => {
    const user = userEvent.setup();
    render(<CompanionTextPanel bookPath="/library/edition/manuscript.md" libraryPath="/library" active disabled={false} />);
    await user.click(await screen.findByTestId("companion-generate-title"));
    expect(mocked.companionTextGenerate).toHaveBeenCalledWith(
      "/library/edition/manuscript.md",
      "/library",
      "title",
    );
    expect(mocked.companionTextApply).not.toHaveBeenCalled();
  });

  it("applies a pending proposal explicitly", async () => {
    const pending = proposal();
    mocked.companionTextView.mockResolvedValue({ status: "ok", data: view({ proposals: [pending] }) });
    const user = userEvent.setup();
    render(<CompanionTextPanel bookPath="/library/edition/manuscript.md" libraryPath="/library" active disabled={false} />);
    await user.click(await screen.findByTestId(`companion-apply-${pending.id}`));
    expect(mocked.companionTextApply).toHaveBeenCalledWith(
      "/library/edition/manuscript.md",
      "/library",
      { proposal_id: pending.id, intent: "normal", confirmed_target: null },
    );
  });

  it("keeps dismissal view-local and restores the proposal on remount", async () => {
    const pending = proposal();
    mocked.companionTextView.mockResolvedValue({ status: "ok", data: view({ proposals: [pending] }) });
    mocked.companionTextReject.mockResolvedValue({ status: "ok", data: action({ proposals: [pending] }) });
    const user = userEvent.setup();
    const first = render(<CompanionTextPanel bookPath="/library/edition/manuscript.md" libraryPath="/library" active disabled={false} />);
    await user.click(await screen.findByTestId(`companion-dismiss-${pending.id}`));
    await waitFor(() => expect(screen.queryByTestId(`companion-proposal-${pending.id}`)).not.toBeInTheDocument());
    expect(mocked.companionTextReject).toHaveBeenCalledWith(
      "/library/edition/manuscript.md",
      "/library",
      pending.id,
    );

    first.unmount();
    render(<CompanionTextPanel bookPath="/library/edition/manuscript.md" libraryPath="/library" active disabled={false} />);
    expect(await screen.findByTestId(`companion-proposal-${pending.id}`)).toBeInTheDocument();
  });

  it("requires an explicit current-text confirmation for overwrite", async () => {
    const stale = proposal({
      target_stale: true,
      current_target: { kind: "title", value: "Edited title" },
    });
    mocked.companionTextView.mockResolvedValue({ status: "ok", data: view({ proposals: [stale] }) });
    const user = userEvent.setup();
    render(<CompanionTextPanel bookPath="/library/edition/manuscript.md" libraryPath="/library" active disabled={false} />);
    await user.click(await screen.findByTestId(`companion-overwrite-${stale.id}`));
    expect(screen.getByTestId("companion-overwrite-dialog")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "translation.companion.confirmReplace" }));
    expect(mocked.companionTextApply).toHaveBeenCalledWith(
      "/library/edition/manuscript.md",
      "/library",
      { proposal_id: stale.id, intent: "overwrite_target", confirmed_target: stale.current_target },
    );
  });

  it("does not offer apply for source-stale or applied proposals", async () => {
    const stale = proposal({ key: "stale", id: "stale", source_stale: true });
    const applied = proposal({ key: "applied", id: "applied", applied: true });
    mocked.companionTextView.mockResolvedValue({
      status: "ok",
      data: view({ proposals: [stale, applied] }),
    });
    render(<CompanionTextPanel bookPath="/library/edition/manuscript.md" libraryPath="/library" active disabled={false} />);
    await screen.findByTestId("companion-proposal-stale");
    expect(screen.queryByTestId("companion-apply-stale")).not.toBeInTheDocument();
    expect(screen.queryByTestId("companion-apply-applied")).not.toBeInTheDocument();
    expect(screen.getAllByText("translation.companion.staleSource").length).toBeGreaterThan(0);
    expect(screen.getByText("translation.companion.appliedNoReapply")).toBeInTheDocument();
  });

  it("shows owner and missing-title guidance without offering a doomed action", async () => {
    mocked.companionTextView.mockResolvedValue({
      status: "ok",
      data: view({
        owner: { state: "unavailable", code: "owner_edition_missing" },
        title: { target: "title", state: { state: "unavailable", code: "owner_edition_missing" } },
        blurb: { target: "blurb", state: { state: "unavailable", code: "owner_edition_missing" } },
      }),
    });
    render(<CompanionTextPanel bookPath="/library/edition/manuscript.md" libraryPath="/library" active disabled={false} />);
    expect(await screen.findByTestId("companion-owner-unavailable")).toHaveTextContent(
      "translation.companion.failure.owner_edition_missing",
    );
    expect(screen.getByTestId("companion-generate-title")).toBeDisabled();

    cleanup();
    mocked.companionTextView.mockResolvedValue({
      status: "ok",
      data: view({
        title: { target: "title", state: { state: "unavailable", code: "metadata_title_missing" } },
      }),
    });
    render(<CompanionTextPanel bookPath="/library/edition/manuscript.md" libraryPath="/library" active disabled={false} />);
    expect(await screen.findByText("translation.companion.addTitleFirst")).toBeInTheDocument();
    expect(screen.getByTestId("companion-generate-title")).toBeDisabled();
  });

  it("shows typed action failures and the first-blurb guidance distinctly", async () => {
    mocked.companionTextView.mockResolvedValue({
      status: "ok",
      data: view({ blurb: { target: "blurb", state: { state: "missing_blurb" } } }),
    });
    mocked.companionTextGenerate.mockResolvedValue({
      status: "ok",
      data: { view: view({ blurb: { target: "blurb", state: { state: "missing_blurb" } } }), failure: { code: "source_blurb_empty", target: "blurb" } },
    });
    const user = userEvent.setup();
    render(<CompanionTextPanel bookPath="/library/edition/manuscript.md" libraryPath="/library" active disabled={false} />);
    expect(await screen.findByText("translation.companion.firstBlurb")).toBeInTheDocument();
    await user.click(screen.getByTestId("companion-generate-blurb"));
    expect(await screen.findByTestId("companion-failure")).toHaveTextContent(
      "translation.companion.failure.source_blurb_empty",
    );
  });
});
