import { useCallback, useEffect, useRef, useState } from "react";
import {
  commands,
  type CompanionActionView,
  type CompanionApplyRequestView,
  type CompanionFailureView,
  type CompanionProposalCardView,
  type CompanionTargetView,
  type CompanionTextView,
} from "../bindings";

/**
 * Companion text is read from the backend on activation and after every explicit action.
 * Dismissal is component memory only: it is never persisted and is cleared on remount, book
 * change, deactivation, or a changed view revision.
 */
export function useCompanionText(
  bookPath: string,
  libraryPath: string,
  active: boolean,
) {
  const [view, setView] = useState<CompanionTextView | null>(null);
  const [failure, setFailure] = useState<CompanionFailureView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [dismissed, setDismissed] = useState<Set<string>>(new Set());
  const lastRevision = useRef<string | null>(null);

  const load = useCallback(async () => {
    setBusy(true);
    try {
      const result = await commands.companionTextView(bookPath, libraryPath);
      if (result.status === "error") {
        setError(result.error);
        return;
      }
      setError(null);
      setView(result.data);
      setFailure(null);
    } catch (caught) {
      setError(String(caught));
    } finally {
      setBusy(false);
    }
  }, [bookPath, libraryPath]);

  useEffect(() => {
    setView(null);
    setFailure(null);
    setError(null);
    setDismissed(new Set());
    lastRevision.current = null;
    if (active) void load();
  }, [active, load]);

  useEffect(() => {
    if (!view) return;
    if (lastRevision.current !== null && lastRevision.current !== view.revision) {
      setDismissed(new Set());
    }
    lastRevision.current = view.revision;
  }, [view]);

  const applyAction = useCallback((result: CompanionActionView) => {
    setView(result.view);
    setFailure(result.failure);
    setError(null);
  }, []);

  const generate = useCallback(
    async (target: CompanionTargetView) => {
      setBusy(true);
      try {
        const result = await commands.companionTextGenerate(bookPath, libraryPath, target);
        if (result.status === "error") {
          setError(result.error);
          return;
        }
        applyAction(result.data);
      } catch (caught) {
        setError(String(caught));
      } finally {
        setBusy(false);
      }
    },
    [applyAction, bookPath, libraryPath],
  );

  const apply = useCallback(
    async (request: CompanionApplyRequestView) => {
      setBusy(true);
      try {
        const result = await commands.companionTextApply(bookPath, libraryPath, request);
        if (result.status === "error") {
          setError(result.error);
          return;
        }
        applyAction(result.data);
      } catch (caught) {
        setError(String(caught));
      } finally {
        setBusy(false);
      }
    },
    [applyAction, bookPath, libraryPath],
  );

  const dismiss = useCallback(
    async (proposal: CompanionProposalCardView) => {
      setBusy(true);
      try {
        const result = await commands.companionTextReject(bookPath, libraryPath, proposal.id);
        if (result.status === "error") {
          setError(result.error);
          return;
        }
        setView(result.data.view);
        setFailure(result.data.failure);
        setError(null);
        if (result.data.failure === null) {
          setDismissed(current => new Set(current).add(proposal.key));
        }
      } catch (caught) {
        setError(String(caught));
      } finally {
        setBusy(false);
      }
    },
    [bookPath, libraryPath],
  );

  const clearFailure = useCallback(() => setFailure(null), []);

  return {
    view,
    failure,
    error,
    busy,
    dismissed,
    load,
    generate,
    apply,
    dismiss,
    clearFailure,
  };
}
