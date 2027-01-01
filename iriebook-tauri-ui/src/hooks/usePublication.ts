import { useCallback, useEffect, useRef, useState } from "react";
import {
  commands,
  type PublicationActionView,
  type PublicationAcknowledgementView,
  type PublicationFailureView,
  type PublicationPreviewView,
  type PublicationRunView,
  type PublicationView,
  type PreparedAttemptView,
} from "../bindings";

/**
 * Publication readiness and consent state. Every backend action is one command; the component
 * never decides whether confirmation is required, never prepares/confirms on its own, and never
 * hashes a fingerprint.
 */
export function usePublication(
  bookPath: string,
  libraryPath: string,
  active: boolean,
  revision: string,
) {
  const [view, setView] = useState<PublicationView | null>(null);
  const [prepared, setPrepared] = useState<PreparedAttemptView | null>(null);
  const [run, setRun] = useState<PublicationRunView | null>(null);
  const [preview, setPreview] = useState<PublicationPreviewView | null>(null);
  const [failure, setFailure] = useState<PublicationFailureView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const preparedRef = useRef<PreparedAttemptView | null>(null);

  useEffect(() => {
    preparedRef.current = prepared;
  }, [prepared]);

  const load = useCallback(async () => {
    setBusy(true);
    try {
      const result = await commands.publicationView(bookPath, libraryPath);
      if (result.status === "error") {
        setError(result.error);
        return;
      }
      setError(null);
      setView(result.data);
      setPrepared(result.data.prepared_attempt ?? null);
    } catch (caught) {
      setError(String(caught));
    } finally {
      setBusy(false);
    }
  }, [bookPath, libraryPath]);

  useEffect(() => {
    setView(null);
    setPrepared(null);
    setRun(null);
    setPreview(null);
    setFailure(null);
    setError(null);
    if (active) void load();
  }, [active, load, revision]);

  useEffect(
    () => () => {
      const current = preparedRef.current;
      if (current) {
        void commands.publicationAbandon(bookPath, libraryPath, current.id);
      }
    },
    [active, bookPath, libraryPath],
  );

  const applyAction = useCallback((action: PublicationActionView) => {
    setView(action.view);
    setPrepared(action.prepared ?? null);
    setRun(action.run ?? null);
    setPreview(null);
    setFailure(action.failure ?? null);
    setError(null);
  }, []);

  const start = useCallback(
    async (acknowledgement: PublicationAcknowledgementView) => {
      setBusy(true);
      try {
        const result = await commands.publicationStart(
          bookPath,
          libraryPath,
          acknowledgement,
        );
        if (result.status === "error") {
          setError(result.error);
          return null;
        }
        applyAction(result.data);
        return result.data;
      } catch (caught) {
        setError(String(caught));
        return null;
      } finally {
        setBusy(false);
      }
    },
    [applyAction, bookPath, libraryPath],
  );

  const confirm = useCallback(
    async (acknowledgement: PublicationAcknowledgementView) => {
      if (!prepared) return null;
      setBusy(true);
      try {
        const result = await commands.publicationConfirm(
          bookPath,
          libraryPath,
          prepared.id,
          acknowledgement,
        );
        if (result.status === "error") {
          setError(result.error);
          return null;
        }
        applyAction(result.data);
        return result.data;
      } catch (caught) {
        setError(String(caught));
        return null;
      } finally {
        setBusy(false);
      }
    },
    [applyAction, bookPath, libraryPath, prepared],
  );

  const resume = useCallback(
    async (attemptId: string) => {
      setBusy(true);
      try {
        const result = await commands.publicationResume(bookPath, libraryPath, attemptId);
        if (result.status === "error") {
          setError(result.error);
          return null;
        }
        applyAction(result.data);
        return result.data;
      } catch (caught) {
        setError(String(caught));
        return null;
      } finally {
        setBusy(false);
      }
    },
    [applyAction, bookPath, libraryPath],
  );

  const abandon = useCallback(
    async (attemptId: string) => {
      setBusy(true);
      try {
        const result = await commands.publicationAbandon(bookPath, libraryPath, attemptId);
        if (result.status === "error") {
          setError(result.error);
          return null;
        }
        applyAction(result.data);
        return result.data;
      } catch (caught) {
        setError(String(caught));
        return null;
      } finally {
        setBusy(false);
      }
    },
    [applyAction, bookPath, libraryPath],
  );

  const runPreview = useCallback(async () => {
    setBusy(true);
    try {
      const result = await commands.publicationPreview(bookPath, libraryPath);
      if (result.status === "error") {
        setError(result.error);
        return null;
      }
      setPreview(result.data);
      setError(null);
      return result.data;
    } catch (caught) {
      setError(String(caught));
      return null;
    } finally {
      setBusy(false);
    }
  }, [bookPath, libraryPath]);

  const clearFailure = useCallback(() => setFailure(null), []);

  return {
    view,
    prepared,
    run,
    preview,
    failure,
    error,
    busy,
    load,
    start,
    confirm,
    resume,
    abandon,
    previewRun: runPreview,
    clearFailure,
  };
}
