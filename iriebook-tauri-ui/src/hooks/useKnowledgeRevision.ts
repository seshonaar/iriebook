import { useCallback, useEffect, useRef, useState } from "react";
import {
  commands,
  events,
  type KnowledgeDecisionInput,
  type KnowledgeRevisionApprovalView,
  type KnowledgeRevisionOperationView,
  type KnowledgeRevisionRecordView,
  type KnowledgeRevisionStartView,
  type KnowledgeRevisionView,
} from "../bindings";

const EMPTY: KnowledgeRevisionView = { chapter: "", operations: [], latest: null, before_available: false };

export function isKnowledgeRevisionRunning(status: string | undefined) {
  return status === "planned" || status === "running" || status === "cancel_requested";
}

export function isKnowledgeRevisionFinished(record: KnowledgeRevisionRecordView | null | undefined) {
  return record?.status === "applied" || record?.status === "no_change";
}

export function knowledgeReviewForAcceptance(view: KnowledgeRevisionView, chapter: string, acceptance: string | null) {
  const matches = view.chapter === chapter && acceptance !== null;
  const record = matches && view.latest?.acceptance === acceptance ? view.latest : null;
  const operation = matches ? view.operations.find(candidate => candidate.acceptance === acceptance) ?? null : null;
  return { record, operation, running: isKnowledgeRevisionRunning(operation?.status) };
}

/**
 * Review state comes only from command results and post-event reloads. The hook never predicts
 * a decision set, baseline or new knowledge revision.
 */
export function useKnowledgeRevision(
  bookPath: string,
  libraryPath: string,
  chapter: string,
  active: boolean,
  onChanged?: () => void,
) {
  const [view, setView] = useState<KnowledgeRevisionView>(EMPTY);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [startView, setStartView] = useState<KnowledgeRevisionStartView | null>(null);
  const [approval, setApproval] = useState<KnowledgeRevisionApprovalView | null>(null);
  const chapterRef = useRef(chapter);
  chapterRef.current = chapter;
  const loadSequence = useRef(0);
  const failedStart = useRef<string | null>(null);

  const reload = useCallback(async () => {
    if (!active || !bookPath || !chapterRef.current) return;
    const chapter = chapterRef.current;
    const sequence = ++loadSequence.current;
    try {
      const result = await commands.translationKnowledgeRevisionView(bookPath, chapter);
      if (sequence !== loadSequence.current || chapter !== chapterRef.current) return;
      if (result.status === "error") throw new Error(result.error);
      setView(result.data);
      setError(null);
    } catch (cause) {
      if (sequence === loadSequence.current && chapter === chapterRef.current) setError(String(cause));
    }
  }, [active, bookPath]);

  useEffect(() => {
    setStartView(null);
    setApproval(null);
    void reload();
    return () => { loadSequence.current += 1; };
  }, [reload, chapter]);

  useEffect(() => {
    if (!active) return;
    const unlisteners = [
      events.knowledgeRevisionProgressEvent.listen(({ payload }) => {
        if (payload.chapter === chapterRef.current) void reload();
      }),
      events.knowledgeRevisionFinishedEvent.listen(({ payload }) => {
        if (payload.operation.chapter === chapterRef.current) void reload();
      }),
      events.knowledgeRevisionFailedEvent.listen(payload => {
        failedStart.current = payload.payload;
        setBusy(false);
        void reload().then(() => setError(payload.payload));
      }),
    ];
    return () => {
      unlisteners.forEach(unlisten => void unlisten.then(off => off()));
    };
  }, [active, reload]);

  const start = useCallback(
    async (acceptance: string) => {
      setBusy(true);
      setError(null);
      setApproval(null);
      failedStart.current = null;
      try {
        const result = await commands.translationKnowledgeRevisionStart(bookPath, {
          chapter,
          acceptance,
          library_path: libraryPath,
          connection: null,
        });
        if (result.status === "error") {
          setError(result.error);
          return null;
        }
        setStartView(result.data);
        const failure = failedStart.current;
        failedStart.current = null;
        if (failure) {
          setError(failure);
          return result.data;
        }
        await reload();
        return result.data;
      } catch (cause) {
        setError(String(cause));
        return null;
      } finally {
        setBusy(false);
      }
    },
    [bookPath, chapter, libraryPath, reload],
  );

  const apply = useCallback(
    async (operation: string, decisions: KnowledgeDecisionInput[]) => {
      setBusy(true);
      setError(null);
      try {
        const result = await commands.translationKnowledgeRevisionApply(
          bookPath,
          libraryPath,
          operation,
          decisions,
        );
        if (result.status === "error") {
          setError(result.error);
          return null;
        }
        setApproval(result.data);
        await reload();
        onChanged?.();
        return result.data;
      } catch (cause) {
        setError(String(cause));
        return null;
      } finally {
        setBusy(false);
      }
    },
    [bookPath, libraryPath, onChanged, reload],
  );

  const reconcile = useCallback(
    async (operation: string) => {
      setBusy(true);
      setError(null);
      try {
        const result = await commands.translationKnowledgeRevisionReconcile(
          bookPath,
          libraryPath,
          operation,
        );
        if (result.status === "error") {
          setError(result.error);
          return null;
        }
        setApproval(result.data);
        await reload();
        onChanged?.();
        return result.data;
      } catch (cause) {
        setError(String(cause));
        return null;
      } finally {
        setBusy(false);
      }
    },
    [bookPath, libraryPath, onChanged, reload],
  );

  const cancel = useCallback(
    async (operation: KnowledgeRevisionOperationView) => {
      setBusy(true);
      const result = await commands.translationKnowledgeRevisionCancel(bookPath, operation.id);
      setBusy(false);
      if (result.status === "error") {
        setError(result.error);
        return;
      }
      await reload();
    },
    [bookPath, reload],
  );

  return { view, busy, error, startView, approval, reload, start, apply, reconcile, cancel };
}
