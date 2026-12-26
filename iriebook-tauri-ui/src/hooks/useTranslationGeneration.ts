import { useCallback, useEffect, useRef, useState } from "react";
import {
  commands,
  events,
  type AssembledGenerationView,
  type GenerationOperationView,
  type GenerationOutcomeView,
  type GenerationPreviewView,
} from "../bindings";

/**
 * Generation is driven by two facts only: the record returned by a command, and the record
 * carried by an event. The hook never predicts a status and never keeps a second copy of the
 * plan; after any doubt it asks the backend for the record again.
 */
export function useTranslationGeneration(
  bookPath: string,
  libraryPath: string,
  chapterId: string,
  active: boolean,
) {
  const [operations, setOperations] = useState<GenerationOperationView[]>([]);
  const [preview, setPreview] = useState<GenerationPreviewView | null>(null);
  const [live, setLive] = useState<GenerationOperationView | null>(null);
  const [outcome, setOutcome] = useState<GenerationOutcomeView | null>(null);
  const [assembled, setAssembled] = useState<AssembledGenerationView | null>(null);
  const [assembledBusy, setAssembledBusy] = useState(false);
  const [assembledError, setAssembledError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const running = useRef<string | null>(null);
  const loadSequence = useRef(0);
  const assembledSequence = useRef(0);

  const reload = useCallback(async () => {
    const sequence = ++loadSequence.current;
    const result = await commands.translationGenerationOperations(bookPath);
    if (sequence !== loadSequence.current) return;
    if (result.status === "error") {
      setError(result.error);
      return;
    }
    setError(null);
    setOperations(result.data);
  }, [bookPath]);

  const loadAssembled = useCallback(async (operationId: string) => {
    const sequence = ++assembledSequence.current;
    setAssembledBusy(true);
    const result = await commands.translationGenerationAssembled(bookPath, operationId);
    if (sequence !== assembledSequence.current) return null;
    setAssembledBusy(false);
    if (result.status === "error") {
      setAssembledError(result.error);
      return null;
    }
    setAssembledError(null);
    setAssembled(result.data);
    return result.data;
  }, [bookPath]);

  useEffect(() => {
    assembledSequence.current += 1;
    setPreview(null);
    setLive(null);
    setOutcome(null);
    setAssembled(null);
    setAssembledBusy(false);
    setAssembledError(null);
    void reload();
  }, [reload, chapterId]);

  useEffect(() => {
    if (!active) return;
    const unlisteners: Array<Promise<() => void>> = [];
    // After a run settles, re-read the record through the backend. Settling can leave a batch
    // whose outcome recovery has not disclosed yet, and the panel must not keep showing the
    // pre-recovery state once the truth is available.
    const refresh = async (operation: string) => {
      try {
        const result = await commands.translationGenerationOperation(bookPath, operation);
        if (result.status === "ok") setLive(result.data);
      } catch {
        // The finished event already delivered the settled record; a failed refresh only means
        // recovery is disclosed on the next load instead of immediately.
      }
    };
    unlisteners.push(
      events.translationGenerationProgressEvent.listen(event => {
        if (event.payload.id !== running.current) return;
        setLive(event.payload);
      }),
    );
    unlisteners.push(
      events.translationGenerationFinishedEvent.listen(event => {
        if (event.payload.operation.id !== running.current) return;
        running.current = null;
        setBusy(false);
        setLive(event.payload.operation);
        setOutcome(event.payload);
        void reload();
        void refresh(event.payload.operation.id);
      }),
    );
    unlisteners.push(
      events.translationGenerationFailedEvent.listen(event => {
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
  }, [active, reload]);

  const latest = operations.find(operation => operation.chapter === chapterId) ?? null;
  const view = live ?? latest;

  useEffect(() => {
    if (!view || view.status !== "completed" || assembled?.operation === view.id) return;
    void loadAssembled(view.id);
  }, [view?.id, view?.status, assembled?.operation, loadAssembled]);

  const plan = useCallback(
    async () => {
      setBusy(true);
      setAssembled(null);
      setAssembledError(null);
      const result = await commands.translationGenerationPreview(bookPath, {
        chapter: chapterId,
        connection: null,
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
    [bookPath, libraryPath, chapterId, reload],
  );

  const start = useCallback(
    async (operationId: string) => {
      setBusy(true);
      setOutcome(null);
      setAssembled(null);
      setAssembledError(null);
      running.current = operationId;
      const result = await commands.translationGenerationStart(bookPath, operationId, null);
      if (result.status === "error") {
        running.current = null;
        setBusy(false);
        setError(result.error);
      }
    },
    [bookPath],
  );

  const cancel = useCallback(async () => {
    if (!view) return;
    const result = await commands.translationGenerationCancel(bookPath, view.id);
    if (result.status === "error") {
      setError(result.error);
      return;
    }
    setAssembled(null);
    setLive(result.data);
    void reload();
  }, [bookPath, reload, view]);

  const acknowledge = useCallback(
    async (batches: number[]) => {
      if (!view) return;
      setBusy(true);
      const result = await commands.translationGenerationAcknowledge(bookPath, view.id, batches);
      setBusy(false);
      if (result.status === "error") {
        setError(result.error);
        return;
      }
      setError(null);
      setLive(result.data);
      void reload();
    },
    [bookPath, reload, view],
  );

  const regenerate = useCallback(
    async (superseded: string) => {
      setBusy(true);
      setAssembled(null);
      setAssembledError(null);
      const result = await commands.translationGenerationRegenerate(bookPath, superseded, {
        chapter: chapterId,
        connection: null,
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
    [bookPath, libraryPath, chapterId, reload],
  );

  return { view, latest, preview, outcome, assembled, assembledBusy, assembledError, error, busy, plan, start, cancel, acknowledge, regenerate, reload, loadAssembled };
}
