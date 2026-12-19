import { useCallback, useEffect, useRef, useState } from "react";
import {
  commands,
  events,
  type AutoTranslationIntent,
  type AutoTranslationOutcomeView,
  type AutoTranslationPreviewView,
  type AutoTranslationProgressView,
} from "../bindings";

/** The two presentation gestures that select a core auto-translation intent. */
export type AutoTranslationScope =
  | { kind: "book" }
  | { kind: "chapter_draft"; chapter: string };

function intentFor(
  kind: AutoTranslationScope["kind"],
  chapter: string | null,
  includeExisting: boolean,
): AutoTranslationIntent | null {
  if (kind === "book") {
    return { kind: "translate_remaining", include_existing: includeExisting };
  }
  return chapter ? { kind: "draft_chapter", chapter } : null;
}

/**
 * The run is backend-owned. This hook only remembers the latest durable preview, progress
 * event, and terminal outcome; it never predicts a chapter's fate or drives a loop. The
 * caller selects one of the two closed intents; acceptance, scope resolution and every
 * other policy are decided by the manager, never here.
 */
export function useTranslationAuto(
  bookPath: string,
  libraryPath: string,
  enabled: boolean,
  revision: string,
  scope: AutoTranslationScope,
) {
  const scopeKind = scope.kind;
  const chapterId = scope.kind === "chapter_draft" ? scope.chapter : null;
  const [preview, setPreview] = useState<AutoTranslationPreviewView | null>(null);
  const [progress, setProgress] = useState<AutoTranslationProgressView | null>(null);
  const [outcome, setOutcome] = useState<AutoTranslationOutcomeView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [running, setRunning] = useState(false);
  const [includeExisting, setIncludeExisting] = useState(false);
  const runId = useRef<string | null>(null);
  const settledRun = useRef<string | null>(null);
  const previewSequence = useRef(0);
  const includeExistingRef = useRef(includeExisting);
  includeExistingRef.current = includeExisting;

  const loadPreview = useCallback(async (overwrite: boolean) => {
    const intent = intentFor(scopeKind, chapterId, overwrite);
    if (!intent) return null;
    const sequence = ++previewSequence.current;
    const result = await commands.translationAutoPreview({
      book_path: bookPath,
      library_path: libraryPath,
      intent,
    });
    if (sequence !== previewSequence.current) return null;
    if (result.status === "error") {
      setError(result.error);
      return null;
    }
    setError(null);
    setPreview(result.data);
    return result.data;
  }, [bookPath, libraryPath, scopeKind, chapterId]);

  useEffect(() => {
    if (!enabled || !libraryPath || running) return;
    // Autosave bumps the revision on every pause. Debounce the read-only plan so a long book
    // does not reassemble every completed attempt after each keystroke.
    const timer = setTimeout(() => void loadPreview(includeExistingRef.current), 400);
    return () => clearTimeout(timer);
  }, [enabled, libraryPath, revision, running, loadPreview]);

  useEffect(() => {
    if (!enabled) return;
    let alive = true;
    const unlisteners: Array<Promise<() => void>> = [];
    const remember = (view: AutoTranslationProgressView) => {
      if (!alive || view.book_path !== bookPath) return;
      if (view.state === "running") {
        if (settledRun.current === view.run_id) return;
        runId.current = view.run_id;
        setRunning(true);
        setOutcome(null);
      } else {
        settledRun.current = view.run_id;
        runId.current = null;
        setRunning(false);
      }
      setProgress(view);
    };
    // A remount during a run must recover the live handle, not show a stale empty panel.
    void commands.translationAutoStatus(bookPath).then(result => {
      if (!alive || result.status === "error" || !result.data) return;
      remember(result.data);
    });
    unlisteners.push(
      events.translationAutoProgressEvent.listen(event => remember(event.payload)),
    );
    unlisteners.push(
      events.translationAutoFinishedEvent.listen(event => {
        if (!alive || event.payload.book_path !== bookPath) return;
        settledRun.current = event.payload.run_id;
        runId.current = null;
        setRunning(false);
        setOutcome(event.payload);
        setProgress(previous => previous
          ? { ...previous, state: event.payload.state }
          : previous);
        setError(null);
        void loadPreview(includeExistingRef.current);
      }),
    );
    unlisteners.push(
      events.translationAutoFailedEvent.listen(event => {
        if (!alive || event.payload.book_path !== bookPath) return;
        runId.current = null;
        setRunning(false);
        setBusy(false);
        setError(event.payload.error);
      }),
    );
    return () => {
      alive = false;
      unlisteners.forEach(unlisten => void unlisten.then(off => off()));
    };
  }, [bookPath, enabled, loadPreview]);

  const start = useCallback(async () => {
    const intent = intentFor(scopeKind, chapterId, includeExistingRef.current);
    if (!intent) return null;
    setBusy(true);
    setError(null);
    setOutcome(null);
    setProgress(null);
    const result = await commands.translationAutoStart({
      book_path: bookPath,
      library_path: libraryPath,
      intent,
    });
    setBusy(false);
    if (result.status === "error") {
      runId.current = null;
      setRunning(false);
      setError(result.error);
      return null;
    }
    // A fast draft can finish before its start command replies.
    if (settledRun.current !== result.data) {
      runId.current = result.data;
      setRunning(true);
    }
    return result.data;
  }, [bookPath, libraryPath, scopeKind, chapterId]);

  const cancel = useCallback(async () => {
    if (!runId.current) return;
    const result = await commands.translationAutoCancel(bookPath, runId.current);
    if (result.status === "error") setError(result.error);
  }, [bookPath]);

  const chooseIncludeExisting = useCallback((value: boolean) => {
    if (scopeKind !== "book") return;
    includeExistingRef.current = value;
    setIncludeExisting(value);
    setOutcome(null);
    void loadPreview(value);
  }, [loadPreview, scopeKind]);

  return {
    preview,
    progress,
    outcome,
    error,
    busy,
    running,
    includeExisting,
    chooseIncludeExisting,
    start,
    cancel,
    reload: () => loadPreview(includeExistingRef.current),
  };
}
