import { useCallback, useEffect, useRef, useState } from "react";
import {
  commands,
  events,
  type SourceCoverageView,
  type SourceRetirementRequest,
  type SourceUpdateApplyView,
  type SourceUpdateOperationView,
  type SourceUpdateOutcomeView,
  type SourceUpdatePreviewView,
  type SourceUpdateProposalView,
  type SourceUpdateResolutionRequest,
  type SourceUpdateAdvanceRequest,
} from "../bindings";

/**
 * Source freshness is driven by two facts only: the coverage projection and the durable
 * operation record. The hook never predicts a status and never keeps a second edge of the
 * change set; after any doubt it asks the backend for the record again.
 */
export function useTranslationSourceUpdate(bookPath: string, active: boolean, revision: string) {
  const [coverage, setCoverage] = useState<SourceCoverageView | null>(null);
  const [operations, setOperations] = useState<SourceUpdateOperationView[]>([]);
  const [preview, setPreview] = useState<SourceUpdatePreviewView | null>(null);
  const [proposal, setProposal] = useState<SourceUpdateProposalView | null>(null);
  // A completed run publishes a proposal without touching the editorial revision.
  // This counter is the signal that the proposal projection must be re-read.
  const [proposalRevision, setProposalRevision] = useState(0);
  const [live, setLive] = useState<SourceUpdateOperationView | null>(null);
  const [outcome, setOutcome] = useState<SourceUpdateOutcomeView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const running = useRef<string | null>(null);
  const loadSequence = useRef(0);
  const proposalSequence = useRef(0);

  const reload = useCallback(async () => {
    const sequence = ++loadSequence.current;
    const [coverageResult, operationsResult] = await Promise.all([
      commands.translationSourceCoverage(bookPath),
      commands.translationSourceUpdateOperations(bookPath),
    ]);
    if (sequence !== loadSequence.current) return;
    if (coverageResult.status === "error") {
      setError(coverageResult.error);
      return;
    }
    if (operationsResult.status === "error") {
      setError(operationsResult.error);
      return;
    }
    setError(null);
    setCoverage(coverageResult.data);
    setOperations(operationsResult.data);
  }, [bookPath]);

  // Coverage is a projection of the last explicit observation. A settled editor
  // revision is the one signal that the observation, adoption or working text moved;
  // without this the force-mounted panel would keep its first snapshot forever.
  useEffect(() => {
    if (!active) return;
    setPreview(null);
    setProposal(null);
    setLive(null);
    setOutcome(null);
    void reload();
  }, [active, reload, revision]);

  useEffect(() => {
    if (!active) return;
    const unlisteners: Array<Promise<() => void>> = [];
    const refresh = async (operation: string) => {
      try {
        const result = await commands.translationSourceUpdateOperation(bookPath, operation);
        if (result.status === "ok") setLive(result.data);
      } catch {
        // The finished event already delivered the settled record; a failed refresh only
        // means recovery is disclosed on the next load instead of immediately.
      }
    };
    unlisteners.push(
      events.translationSourceUpdateProgressEvent.listen(event => {
        if (event.payload.id !== running.current) return;
        setLive(event.payload);
      }),
    );
    unlisteners.push(
      events.translationSourceUpdateFinishedEvent.listen(event => {
        const operation = event.payload.operation;
        if (operation && operation.id !== running.current) return;
        if (!operation && running.current === null) return;
        running.current = null;
        setBusy(false);
        if (operation) setLive(operation);
        setOutcome(event.payload);
        setProposalRevision(value => value + 1);
        void reload();
        if (operation) void refresh(operation.id);
      }),
    );
    unlisteners.push(
      events.translationSourceUpdateFailedEvent.listen(event => {
        if (running.current === null) return;
        running.current = null;
        setBusy(false);
        setError(event.payload);
        void reload();
      }),
    );
    return () => {
      unlisteners.forEach(unlisten => void unlisten.then(off => off()));
    };
  }, [active, bookPath, reload]);

  const loadProposal = useCallback(
    async (chapter: string) => {
      const sequence = ++proposalSequence.current;
      const result = await commands.translationSourceProposal(bookPath, chapter);
      if (sequence !== proposalSequence.current) return null;
      if (result.status === "error") {
        setError(result.error);
        setProposal(null);
        return null;
      }
      setError(null);
      setProposal(result.data);
      return result.data;
    },
    [bookPath],
  );

  const latestFor = useCallback(
    (chapter: string) => operations.find(operation => operation.chapter === chapter) ?? null,
    [operations],
  );

  const plan = useCallback(
    async (chapter: string, libraryPath: string, connection: string | null = null) => {
      setBusy(true);
      const result = await commands.translationSourceUpdatePreview(bookPath, {
        chapter,
        connection,
        library_path: libraryPath,
      });
      setBusy(false);
      if (result.status === "error") {
        setError(result.error);
        return null;
      }
      setError(null);
      setPreview(result.data);
      if (result.data.operation) {
        setLive(result.data.operation);
        void reload();
      }
      return result.data;
    },
    [bookPath, reload],
  );

  const start = useCallback(
    async (operationId: string, connection: string | null = null) => {
      setBusy(true);
      setOutcome(null);
      running.current = operationId;
      const result = await commands.translationSourceUpdateStart(
        bookPath,
        operationId,
        connection,
      );
      if (result.status === "error") {
        running.current = null;
        setBusy(false);
        setError(result.error);
      }
    },
    [bookPath],
  );

  const cancel = useCallback(
    async (operationId: string) => {
      const result = await commands.translationSourceUpdateCancel(bookPath, operationId);
      if (result.status === "error") {
        setError(result.error);
        return;
      }
      setLive(result.data);
      void reload();
    },
    [bookPath, reload],
  );

  const acknowledge = useCallback(
    async (operationId: string, batches: number[]) => {
      setBusy(true);
      const result = await commands.translationSourceUpdateAcknowledge(
        bookPath,
        operationId,
        batches,
      );
      setBusy(false);
      if (result.status === "error") {
        setError(result.error);
        return;
      }
      setError(null);
      setLive(result.data);
      void reload();
    },
    [bookPath, reload],
  );

  const applyEdit = useCallback(
    async (
      workspace: { edition_id: string; revision: string },
      operation: string,
      edit: string,
    ): Promise<SourceUpdateApplyView | null> => {
      setBusy(true);
      const result = await commands.translationSourceApply(bookPath, {
        edition_id: workspace.edition_id,
        expected_revision: workspace.revision,
        operation,
        edit,
      });
      setBusy(false);
      if (result.status === "error") {
        setError(result.error);
        return null;
      }
      setError(null);
      return result.data;
    },
    [bookPath],
  );

  const resolveManually = useCallback(
    async (request: SourceUpdateResolutionRequest) => {
      setBusy(true);
      const result = await commands.translationSourceResolve(bookPath, request);
      setBusy(false);
      if (result.status === "error") {
        setError(result.error);
        return null;
      }
      setError(null);
      return result.data;
    },
    [bookPath],
  );

  const advance = useCallback(
    async (request: SourceUpdateAdvanceRequest) => {
      setBusy(true);
      const result = await commands.translationSourceAdvance(bookPath, request);
      setBusy(false);
      if (result.status === "error") {
        setError(result.error);
        return null;
      }
      setError(null);
      return result.data;
    },
    [bookPath],
  );

  const retire = useCallback(
    async (request: SourceRetirementRequest) => {
      setBusy(true);
      const result = await commands.translationSourceRetire(bookPath, request);
      setBusy(false);
      if (result.status === "error") {
        setError(result.error);
        return null;
      }
      setError(null);
      await reload();
      return result.data;
    },
    [bookPath, reload],
  );

  return {
    coverage,
    operations,
    preview,
    proposal,
    proposalRevision,
    live,
    outcome,
    error,
    busy,
    latestFor,
    loadProposal,
    plan,
    start,
    cancel,
    acknowledge,
    applyEdit,
    resolveManually,
    advance,
    retire,
    reload,
  };
}
