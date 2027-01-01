import { useCallback, useEffect, useRef, useState } from "react";
import {
  commands,
  events,
  type AssessmentApplyView,
  type AssessmentOperationView,
  type AssessmentPreviewView,
  type AssessmentStartView,
  type AssessmentView,
} from "../bindings";

export interface AssessmentApplyState {
  state: "idle" | "applied" | "stale" | "refused" | "report_changed";
  message: string | null;
}

/**
 * Assessment surfaces read the durable report from a command and re-read after every event.
 * Preview tokens and apply states are presentation state only; the backend remains the sole
 * owner of report truth, range checks and the editor save path.
 */
export function useTranslationAssessment(
  bookPath: string,
  libraryPath: string,
  chapterId: string,
  currentText: string,
  revision: string,
  active: boolean,
) {
  const [view, setView] = useState<AssessmentView | null>(null);
  const [live, setLive] = useState<AssessmentOperationView | null>(null);
  const [startResult, setStartResult] = useState<{
    chapterId: string;
    revision: string;
    view: AssessmentStartView;
  } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [running, setRunning] = useState<string | null>(null);
  const [applyStates, setApplyStates] = useState<Record<string, AssessmentApplyState>>({});
  const currentTextRef = useRef(currentText);
  currentTextRef.current = currentText;
  const loadSequence = useRef(0);
  const runningRef = useRef<string | null>(null);
  runningRef.current = running;
  const startingRef = useRef(false);
  const failedStart = useRef<string | null>(null);
  const settledStart = useRef(false);
  const revisionRef = useRef(revision);

  const reload = useCallback(async (text = currentTextRef.current) => {
    const sequence = ++loadSequence.current;
    const result = await commands.translationAssessmentView(bookPath, libraryPath, chapterId, text);
    if (sequence !== loadSequence.current) return;
    if (result.status === "error") {
      setError(result.error);
      return;
    }
    setView(result.data);
    setError(null);
    const tracked = runningRef.current;
    if (tracked) {
      const operation = result.data.operations.find(candidate => candidate.id === tracked);
      if (operation && !["planned", "running", "cancel_requested"].includes(operation.status)) {
        setRunning(null);
      }
    }
  }, [bookPath, libraryPath, chapterId]);

  useEffect(() => {
    setStartResult(null);
    setLive(null);
    setApplyStates({});
    revisionRef.current = revision;
    void reload();
  }, [reload, chapterId]);

  // An ordinary editor save is a durable fact change. Re-project applicability and the outdated
  // facts against it without polling while the user is still typing.
  useEffect(() => {
    if (revisionRef.current === revision) return;
    revisionRef.current = revision;
    void reload();
  }, [revision, reload]);

  useEffect(() => {
    if (!active) return;
    const unlisteners: Array<Promise<() => void>> = [];
    unlisteners.push(
      events.translationAssessmentProgressEvent.listen(event => {
        const operation = event.payload;
        if (operation.chapter !== chapterId || (operation.id !== runningRef.current && !startingRef.current)) return;
        if (startingRef.current) setRunning(operation.id);
        setLive(operation);
      }),
    );
    unlisteners.push(
      events.translationAssessmentFinishedEvent.listen(event => {
        const operation = event.payload.operation;
        if (operation.chapter !== chapterId || (operation.id !== runningRef.current && !startingRef.current)) return;
        settledStart.current = true;
        startingRef.current = false;
        setRunning(null);
        setBusy(false);
        setLive(null);
        void reload();
      }),
    );
    unlisteners.push(
      events.translationAssessmentFailedEvent.listen(event => {
        failedStart.current = event.payload;
        settledStart.current = true;
        startingRef.current = false;
        setRunning(null);
        setBusy(false);
        setLive(null);
        // Reload the durable state first, then restore the failure reason; reload normally
        // clears the error when the read itself succeeds.
        void reload().then(() => setError(event.payload));
      }),
    );
    return () => {
      unlisteners.forEach(unlisten => void unlisten.then(off => off()));
    };
  }, [active, chapterId, reload]);

  const start = useCallback(async () => {
    setBusy(true);
    setError(null);
    setStartResult(null);
    setLive(null);
    startingRef.current = true;
    failedStart.current = null;
    settledStart.current = false;
    const result = await commands.translationAssessmentStart(bookPath, {
      chapter: chapterId,
      connection: null,
      library_path: libraryPath,
    });
    startingRef.current = false;
    setBusy(false);
    if (result.status === "error") {
      setError(result.error);
      return null;
    }
    setStartResult({ chapterId, revision, view: result.data });
    const failure = failedStart.current;
    const settled = settledStart.current;
    failedStart.current = null;
    settledStart.current = false;
    if (failure) {
      // The run settled before the start command returned. Do not re-enable the run control
      // from the planned view or erase the actual reason with a successful reload.
      setError(failure);
      return result.data;
    }
    if (!settled && result.data.state === "planned" && result.data.operation) {
      const operation = result.data.operation;
      setRunning(operation.id);
      setLive(previous => previous?.id === operation.id ? previous : operation);
    }
    if (!settled) void reload();
    return result.data;
  }, [bookPath, chapterId, libraryPath, reload, revision]);

  const cancel = useCallback(async (operation: AssessmentOperationView) => {
    setBusy(true);
    const result = await commands.translationAssessmentCancel(bookPath, operation.id);
    setBusy(false);
    if (result.status === "error") {
      setError(result.error);
      return;
    }
    setRunning(null);
    setLive(null);
    void reload();
  }, [bookPath, reload]);

  const acknowledge = useCallback(async (operation: AssessmentOperationView, batches: number[]) => {
    setBusy(true);
    const result = await commands.translationAssessmentAcknowledge(bookPath, operation.id, batches);
    setBusy(false);
    if (result.status === "error") {
      setError(result.error);
      return;
    }
    void reload();
  }, [bookPath, reload]);

  const preview = useCallback(async (
    findingId: string,
    reportOperation: string,
  ): Promise<AssessmentPreviewView | null> => {
    const result = await commands.translationAssessmentPreview(
      bookPath,
      chapterId,
      reportOperation,
      findingId,
      currentTextRef.current,
    );
    if (result.status === "error") {
      setError(result.error);
      return null;
    }
    setError(null);
    if (result.data.state === "report_changed") {
      setApplyStates(previous => ({
        ...previous,
        [findingId]: { state: "report_changed", message: null },
      }));
      void reload();
      return null;
    }
    return result.data;
  }, [bookPath, chapterId, reload]);

  const apply = useCallback(async (
    findingId: string,
    token: string,
    expectedRevision: string,
  ): Promise<AssessmentApplyView | null> => {
    setBusy(true);
    const result = await commands.translationAssessmentApply(
      bookPath,
      findingId,
      token,
      expectedRevision,
      currentTextRef.current,
    );
    setBusy(false);
    if (result.status === "error") {
      setError(result.error);
      setApplyStates(previous => ({ ...previous, [findingId]: { state: "refused", message: result.error } }));
      return null;
    }
    setError(null);
    setApplyStates(previous => ({
      ...previous,
      [findingId]: { state: result.data.state as AssessmentApplyState["state"], message: result.data.message ?? null },
    }));
    return result.data;
  }, [bookPath, reload]);

  return {
    view,
    operation: (live?.chapter === chapterId && live.id === running ? live : view?.operations[0]) ?? null,
    startResult: startResult?.chapterId === chapterId && startResult.revision === revision ? startResult.view : null,
    busy,
    error,
    running,
    applyStates,
    start,
    cancel,
    acknowledge,
    preview,
    apply,
    reload,
  };
}
