//! Independent acceptance for latest-request-wins translation projections
//! (production b165a18, hardened by ab93d16).
//!
//! The translation load path now runs on blocking workers, so responses can arrive
//! out of order. Each affected hook is driven with deferred command results: a newer
//! chapter/revision/read must keep its projection even when an older read resolves
//! later with stale data or a stale error.

import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  commands,
  type AssembledGenerationView,
  type AssessmentView,
  type ConnectionSettingsView,
  type GenerationOperationView,
  type InstructionsView,
  type KnowledgeView,
  type OverlayView,
  type Result,
  type SourceCoverageView,
  type SourceUpdateOperationView,
  type SourceUpdateProposalView,
} from "../bindings";
import { useTranslationAssessment } from "./useTranslationAssessment";
import { useTranslationConnections } from "./useTranslationConnections";
import { useTranslationGeneration } from "./useTranslationGeneration";
import { useTranslationKnowledge } from "./useTranslationKnowledge";
import { useTranslationOverlays } from "./useTranslationOverlays";
import { useTranslationSourceUpdate } from "./useTranslationSourceUpdate";

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>(done => { resolve = done; });
  return { promise, resolve };
}

function assessmentView(chapter: string): AssessmentView {
  return { chapter, operations: [], report: null, uninterpretable: null };
}

function overlayView(snapshot: string): OverlayView {
  return { source_snapshot_id: snapshot, translation_snapshot_id: snapshot, spans: [] };
}

function connectionSettings(revision: string): ConnectionSettingsView {
  return {
    revision,
    connections: [],
    roles: { translator: null, assessor: null, knowledge: null },
  };
}

function generationOperation(
  overrides: Partial<GenerationOperationView>,
): GenerationOperationView {
  return {
    id: "operation-default",
    chapter: "chapter-1",
    attempt: 1,
    supersedes: null,
    status: "planned",
    provider: "stub",
    model: "stub",
    created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:00:00Z",
    total_batches: 1,
    completed_batches: 0,
    resumable_batches: [],
    failed_batches: [],
    rejected_batches: [],
    unknown_batches: [],
    acknowledged_batches: [],
    knowledge: null,
    batches: [],
    ...overrides,
  };
}

function assembled(operation: string, text: string): AssembledGenerationView {
  return {
    operation,
    chapter: "chapter-2",
    status: "completed",
    complete: true,
    text,
    missing_batches: [],
    rejected_batches: [],
  };
}

function coverage(currentCount: number): SourceCoverageView {
  return {
    chapters: [],
    current_count: currentCount,
    stale_count: 0,
    unknown_count: 0,
    affected_count: 0,
    retained_count: 0,
    retired_count: 0,
  };
}

function proposal(chapter: string): SourceUpdateProposalView {
  return {
    operation: `operation-${chapter}`,
    chapter,
    working_snapshot: `snapshot-${chapter}`,
    provider: "stub",
    model: "stub",
    created_at: "2026-01-01T00:00:00Z",
    changes: [],
    resolved_count: 0,
    unresolved_count: 0,
    stale_resolution_count: 0,
    can_advance: false,
  };
}

describe("translation projection latest-response acceptance", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("keeps the latest assessment chapter when an older read fails late", async () => {
    const first = deferred<Result<AssessmentView, string>>();
    const second = deferred<Result<AssessmentView, string>>();
    vi.mocked(commands.translationAssessmentView).mockImplementation((_book, _library, chapter) =>
      chapter === "chapter-1" ? first.promise : second.promise);

    const { result, rerender } = renderHook(
      ({ chapter }) =>
        useTranslationAssessment(
          "/library/edition/manuscript.md",
          "/library",
          chapter,
          "Chapter text.",
          "revision-1",
          true,
        ),
      { initialProps: { chapter: "chapter-1" } },
    );
    await waitFor(() => expect(commands.translationAssessmentView).toHaveBeenCalledTimes(1));
    rerender({ chapter: "chapter-2" });
    await waitFor(() => expect(commands.translationAssessmentView).toHaveBeenCalledTimes(2));

    await act(async () => {
      second.resolve({ status: "ok", data: assessmentView("chapter-2") });
    });
    await waitFor(() => expect(result.current.view?.chapter).toBe("chapter-2"));

    await act(async () => {
      first.resolve({ status: "error", error: "stale assessment failure" });
      await Promise.resolve();
    });
    await act(async () => { await Promise.resolve(); });

    expect(result.current.view?.chapter).toBe("chapter-2");
    expect(result.current.error).toBeNull();
  });

  it("keeps the latest overlay projection when an older chapter read fails late", async () => {
    const first = deferred<Result<OverlayView, string>>();
    const second = deferred<Result<OverlayView, string>>();
    vi.mocked(commands.translationOverlays).mockImplementation((_book, _library, chapter) =>
      chapter === "chapter-1" ? first.promise : second.promise);

    const { result, rerender } = renderHook(
      ({ chapter }) =>
        useTranslationOverlays(
          "/library/edition/manuscript.md",
          "/library",
          chapter,
          "Source text.",
          "Translation text.",
          "revision-1",
          true,
        ),
      { initialProps: { chapter: "chapter-1" } },
    );
    await waitFor(() => expect(commands.translationOverlays).toHaveBeenCalledTimes(1));
    rerender({ chapter: "chapter-2" });
    await waitFor(() => expect(commands.translationOverlays).toHaveBeenCalledTimes(2));

    await act(async () => {
      second.resolve({ status: "ok", data: overlayView("latest-snapshot") });
    });
    await waitFor(() =>
      expect(result.current.view?.source_snapshot_id).toBe("latest-snapshot"),
    );

    await act(async () => {
      first.resolve({ status: "error", error: "stale overlay failure" });
      await Promise.resolve();
    });
    await act(async () => { await Promise.resolve(); });

    expect(result.current.view?.source_snapshot_id).toBe("latest-snapshot");
    expect(result.current.error).toBeNull();
  });

  it("ignores stale knowledge instructions and entries after a newer reload succeeds", async () => {
    const firstInstructions = deferred<Result<InstructionsView, string>>();
    const secondInstructions = deferred<Result<InstructionsView, string>>();
    const firstKnowledge = deferred<Result<KnowledgeView, string>>();
    const secondKnowledge = deferred<Result<KnowledgeView, string>>();
    const instructions = [firstInstructions, secondInstructions];
    const knowledge = [firstKnowledge, secondKnowledge];
    let instructionCall = 0;
    let knowledgeCall = 0;
    vi.mocked(commands.translationInstructionsView).mockImplementation(() =>
      instructions[instructionCall++].promise);
    vi.mocked(commands.translationKnowledgeView).mockImplementation(() =>
      knowledge[knowledgeCall++].promise);

    const { result } = renderHook(() =>
      useTranslationKnowledge(
        "/library/edition/manuscript.md",
        "/library",
        true,
      ),
    );
    await waitFor(() => expect(commands.translationInstructionsView).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(commands.translationKnowledgeView).toHaveBeenCalledTimes(1));

    let secondReload!: Promise<void>;
    await act(async () => {
      secondReload = result.current.reload();
    });
    await waitFor(() => expect(commands.translationInstructionsView).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(commands.translationKnowledgeView).toHaveBeenCalledTimes(2));

    await act(async () => {
      secondInstructions.resolve({
        status: "ok",
        data: { book: { text: "Latest instruction", hash: "hash-latest" }, edition: null },
      });
      secondKnowledge.resolve({
        status: "ok",
        data: { revision: "knowledge-latest", entries: [] },
      });
      await secondReload;
    });
    await waitFor(() =>
      expect(result.current.instructions.book?.hash).toBe("hash-latest"),
    );
    expect(result.current.knowledge.revision).toBe("knowledge-latest");

    await act(async () => {
      firstInstructions.resolve({ status: "error", error: "stale instructions failure" });
      firstKnowledge.resolve({ status: "error", error: "stale knowledge failure" });
      await Promise.all([firstInstructions.promise, firstKnowledge.promise]);
      await Promise.resolve();
    });
    await act(async () => { await Promise.resolve(); });

    expect(result.current.instructions.book?.hash).toBe("hash-latest");
    expect(result.current.knowledge.revision).toBe("knowledge-latest");
    expect(result.current.error).toBeNull();
  });

  it("keeps the latest connection settings when an older reload fails late", async () => {
    const first = deferred<Result<ConnectionSettingsView, string>>();
    const second = deferred<Result<ConnectionSettingsView, string>>();
    let call = 0;
    vi.mocked(commands.translationConnectionsView).mockImplementation(() =>
      (call++ === 0 ? first : second).promise);

    const { result } = renderHook(() => useTranslationConnections(true));
    await waitFor(() => expect(commands.translationConnectionsView).toHaveBeenCalledTimes(1));

    let secondReload!: Promise<void>;
    await act(async () => {
      secondReload = result.current.reload();
    });
    await waitFor(() => expect(commands.translationConnectionsView).toHaveBeenCalledTimes(2));

    await act(async () => {
      second.resolve({ status: "ok", data: connectionSettings("revision-latest") });
      await secondReload;
    });
    await waitFor(() => expect(result.current.view?.revision).toBe("revision-latest"));
    expect(result.current.busy).toBe(false);

    await act(async () => {
      first.resolve({ status: "error", error: "stale settings failure" });
      await Promise.resolve();
    });
    await act(async () => { await Promise.resolve(); });

    expect(result.current.view?.revision).toBe("revision-latest");
    expect(result.current.error).toBeNull();
    expect(result.current.busy).toBe(false);
  });

  it("keeps the latest generation operations and assembled draft across out-of-order reads", async () => {
    const firstOperations = deferred<Result<GenerationOperationView[], string>>();
    const secondOperations = deferred<Result<GenerationOperationView[], string>>();
    let operationCall = 0;
    vi.mocked(commands.translationGenerationOperations).mockImplementation(() =>
      (operationCall++ === 0 ? firstOperations : secondOperations).promise);

    const oldAssembled = deferred<Result<AssembledGenerationView, string>>();
    const newAssembled = deferred<Result<AssembledGenerationView, string>>();
    vi.mocked(commands.translationGenerationAssembled).mockImplementation((_book, operationId) =>
      operationId === "operation-old" ? oldAssembled.promise : newAssembled.promise);

    const { result, rerender } = renderHook(
      ({ chapter }) =>
        useTranslationGeneration(
          "/library/edition/manuscript.md",
          "/library",
          chapter,
          true,
        ),
      { initialProps: { chapter: "chapter-1" } },
    );
    await waitFor(() =>
      expect(commands.translationGenerationOperations).toHaveBeenCalledTimes(1),
    );
    rerender({ chapter: "chapter-2" });
    await waitFor(() =>
      expect(commands.translationGenerationOperations).toHaveBeenCalledTimes(2),
    );

    await act(async () => {
      secondOperations.resolve({
        status: "ok",
        data: [generationOperation({ id: "operation-latest", chapter: "chapter-2" })],
      });
    });
    await waitFor(() => expect(result.current.latest?.id).toBe("operation-latest"));

    await act(async () => {
      firstOperations.resolve({ status: "error", error: "stale operations failure" });
      await Promise.resolve();
    });
    await act(async () => { await Promise.resolve(); });

    expect(result.current.latest?.id).toBe("operation-latest");
    expect(result.current.error).toBeNull();

    let oldLoad!: Promise<AssembledGenerationView | null>;
    let newLoad!: Promise<AssembledGenerationView | null>;
    await act(async () => {
      oldLoad = result.current.loadAssembled("operation-old");
      newLoad = result.current.loadAssembled("operation-latest");
    });
    expect(result.current.assembledBusy).toBe(true);

    await act(async () => {
      newAssembled.resolve({
        status: "ok",
        data: assembled("operation-latest", "Latest assembled draft."),
      });
      await expect(newLoad).resolves.toMatchObject({ operation: "operation-latest" });
    });
    await waitFor(() => expect(result.current.assembled?.operation).toBe("operation-latest"));
    expect(result.current.assembledBusy).toBe(false);

    await act(async () => {
      oldAssembled.resolve({ status: "error", error: "stale assembled failure" });
      await expect(oldLoad).resolves.toBeNull();
    });
    await act(async () => { await Promise.resolve(); });

    expect(result.current.assembled?.operation).toBe("operation-latest");
    expect(result.current.assembled?.text).toBe("Latest assembled draft.");
    expect(result.current.assembledError).toBeNull();
    expect(result.current.assembledBusy).toBe(false);
  });

  it("keeps the latest source coverage and proposal projections when older reads resolve late", async () => {
    const firstCoverage = deferred<Result<SourceCoverageView, string>>();
    const secondCoverage = deferred<Result<SourceCoverageView, string>>();
    const firstOperations = deferred<Result<SourceUpdateOperationView[], string>>();
    const secondOperations = deferred<Result<SourceUpdateOperationView[], string>>();
    const coverageQueue = [firstCoverage, secondCoverage];
    const operationsQueue = [firstOperations, secondOperations];
    let coverageCall = 0;
    let operationsCall = 0;
    vi.mocked(commands.translationSourceCoverage).mockImplementation(() =>
      coverageQueue[coverageCall++].promise);
    vi.mocked(commands.translationSourceUpdateOperations).mockImplementation(() =>
      operationsQueue[operationsCall++].promise);

    const firstProposal = deferred<Result<SourceUpdateProposalView | null, string>>();
    const secondProposal = deferred<Result<SourceUpdateProposalView | null, string>>();
    vi.mocked(commands.translationSourceProposal).mockImplementation((_book, chapter) =>
      chapter === "chapter-1" ? firstProposal.promise : secondProposal.promise);

    const { result, rerender } = renderHook(
      ({ revision }) =>
        useTranslationSourceUpdate("/library/edition/manuscript.md", true, revision),
      { initialProps: { revision: "revision-1" } },
    );
    await waitFor(() => expect(commands.translationSourceCoverage).toHaveBeenCalledTimes(1));
    await waitFor(() =>
      expect(commands.translationSourceUpdateOperations).toHaveBeenCalledTimes(1),
    );

    rerender({ revision: "revision-2" });
    await waitFor(() => expect(commands.translationSourceCoverage).toHaveBeenCalledTimes(2));
    await waitFor(() =>
      expect(commands.translationSourceUpdateOperations).toHaveBeenCalledTimes(2),
    );

    await act(async () => {
      secondCoverage.resolve({ status: "ok", data: coverage(2) });
      secondOperations.resolve({ status: "ok", data: [] });
    });
    await waitFor(() => expect(result.current.coverage?.current_count).toBe(2));

    await act(async () => {
      firstCoverage.resolve({ status: "error", error: "stale coverage failure" });
      firstOperations.resolve({ status: "error", error: "stale operations failure" });
      await Promise.all([firstCoverage.promise, firstOperations.promise]);
      await Promise.resolve();
    });
    await act(async () => { await Promise.resolve(); });

    expect(result.current.coverage?.current_count).toBe(2);
    expect(result.current.error).toBeNull();

    let oldLoad!: Promise<SourceUpdateProposalView | null>;
    let newLoad!: Promise<SourceUpdateProposalView | null>;
    await act(async () => {
      oldLoad = result.current.loadProposal("chapter-1");
      newLoad = result.current.loadProposal("chapter-2");
    });
    await act(async () => {
      secondProposal.resolve({ status: "ok", data: proposal("chapter-2") });
      await expect(newLoad).resolves.toMatchObject({ chapter: "chapter-2" });
    });
    await waitFor(() => expect(result.current.proposal?.chapter).toBe("chapter-2"));

    await act(async () => {
      firstProposal.resolve({ status: "error", error: "stale proposal failure" });
      await expect(oldLoad).resolves.toBeNull();
    });
    await act(async () => { await Promise.resolve(); });

    expect(result.current.proposal?.chapter).toBe("chapter-2");
    expect(result.current.error).toBeNull();
  });
});
