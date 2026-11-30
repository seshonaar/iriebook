import { useCallback, useEffect, useRef, useState } from "react";
import {
  commands,
  events,
  type KnowledgeDecisionInput,
  type KnowledgeRevisionApprovalView,
  type KnowledgeRevisionOperationView,
  type KnowledgeRevisionStartView,
  type KnowledgeRevisionView,
} from "../bindings";

const EMPTY: KnowledgeRevisionView = { chapter: "", operations: [], latest: null, before_available: false };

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
  const failedStart = useRef<string | null>(null);

  const reload = useCallback(async () => {
    if (!active || !bookPath || !chapterRef.current) return;
    const result = await commands.translationKnowledgeRevisionView(bookPath, chapterRef.current);
    if (result.status === "error") {
      setError(result.error);
      return;
    }
    setView(result.data);
    setError(null);
  }, [active, bookPath]);

  useEffect(() => {
    setStartView(null);
    setApproval(null);
    void reload();
  }, [reload, chapter]);

  useEffect(() => {
    if (!active) return;
    const unlisteners = [
      events.knowledgeRevisionProgressEvent.listen(() => void reload()),
      events.knowledgeRevisionFinishedEvent.listen(() => {
        setBusy(false);
        void reload();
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
