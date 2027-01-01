import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands, type EditorAction, type EditorAssignment, type EditorChapterInput, type EditorLiveAction, type EditorOpening, type EditorSessionStatus, type EditorWorkspace, type EditorWriteIntent } from "../bindings";
import { registerEditorialInput, type EditorialInputCapture } from "../editorialGitTransport";

/** Editor-local input/transport scheduling only. Each request delegates the entire
 * checkpoint + save/accept/Refresh workflow to Rust. No canonical state machine. */
export function useEditorialWorkspace(bookPath: string, active: boolean, libraryPath?: string, attached = true) {
  const { t } = useTranslation();
  const [view, setView] = useState<EditorWorkspace | null>(null);
  const [input, setInput] = useState<EditorChapterInput | null>(null);
  const [busy, setBusy] = useState(false);
  const [transportBusy, setTransportBusy] = useState(false);
  const transportHeld = useRef(false);
  const attachedRef = useRef(attached);
  attachedRef.current = attached;
  const reconnectRequired = useRef(false);
  const [needsReconnect, setNeedsReconnect] = useState(false);
  const livePaused = useRef(false);
  const [recoveryPaused, setRecoveryPaused] = useState(false);
  const [statusPaused, setStatusPaused] = useState(false);
  const statusGate = useRef(false);
  const [observedStatus, setObservedStatus] = useState<EditorSessionStatus | null>(null);
  const observedStatusRef = useRef<EditorSessionStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState<EditorOpening | null>(null);
  const [loadedDocuments, setLoadedDocuments] = useState<Record<string, string>>({});
  const openingRef = useRef<EditorOpening | null>(null);
  const current = useRef<EditorWorkspace | null>(null);
  const pending = useRef<(EditorChapterInput & { sequence: number }) | null>(null);
  const sequence = useRef(0);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const blocked = useRef(false);
  const alive = useRef(true);

  useEffect(() => {
    alive.current = true;
    return () => { alive.current = false; if (timer.current) clearTimeout(timer.current); };
  }, []);

  // Opening actions exist only before a live editor is attached. They cannot
  // replace transient typing or act as an implicit library-owner reconnect.
  const openAction = useCallback((operation: () => ReturnType<typeof commands.editorialInspectOpen>): Promise<void> => {
    if (transportHeld.current || !attachedRef.current) return Promise.resolve();
    const job = queue.current.then(async () => {
      if (!alive.current || current.current || pending.current) return;
      setBusy(true);
      try {
        const result = await operation();
        if (!alive.current) return;
        if (result.status === "error") { setError(result.error); return; }
        if (result.data.type === "opened") {
          current.current = result.data.workspace;
          setView(result.data.workspace);
          reconnectRequired.current = result.data.workspace.requires_reconnect;
          setNeedsReconnect(result.data.workspace.requires_reconnect);
          openingRef.current = null;
          setOpening(null);
          blocked.current = false;
        } else {
          openingRef.current = result.data;
          setOpening(result.data);
        }
        setError(null);
      } catch (error) { if (alive.current) setError(String(error)); }
      finally { if (alive.current) setBusy(false); }
    });
    queue.current = job;
    return job;
  }, []);

  const inspect = useCallback(() => openAction(() => commands.editorialInspectOpen(bookPath)), [bookPath, openAction]);
  const recover = useCallback(() => openAction(() => commands.editorialRecoverOpen(bookPath)), [bookPath, openAction]);
  // Explicit live reload after a backend-owned run has changed the shared session. It never
  // acknowledges pending typing, and it replaces the widget documents only when none exists.
  const reload = useCallback((): Promise<void> => {
    if (transportHeld.current || !attachedRef.current) return Promise.resolve();
    if (pending.current) {
      setError(t("translation.auto.pending"));
      return Promise.resolve();
    }
    const job = queue.current.then(async () => {
      if (!alive.current || !attachedRef.current || pending.current) return;
      setBusy(true);
      try {
        const result = await commands.editorialOpen(bookPath);
        if (!alive.current) return;
        if (result.status === "error") throw new Error(result.error);
        current.current = result.data;
        setView(result.data);
        reconnectRequired.current = result.data.requires_reconnect;
        setNeedsReconnect(result.data.requires_reconnect);
        setLoadedDocuments(previous => ({
          ...previous,
          ...Object.fromEntries(result.data.chapters.map(chapter => [chapter.id, result.data.revision])),
        }));
        blocked.current = false;
        setError(null);
      } catch (error) {
        if (alive.current) {
          blocked.current = true;
          setError(String(error));
        }
      } finally {
        if (alive.current) setBusy(false);
      }
    });
    queue.current = job;
    return job;
  }, [bookPath, t]);
  const resume = useCallback((checkpointId: string) => openAction(async () => {
    const result = await commands.editorialResume(bookPath, checkpointId);
    return result.status === "error" ? result : { status: "ok", data: { type: "opened", workspace: result.data } };
  }), [bookPath, openAction]);

  useEffect(() => {
    if (active && !current.current && !openingRef.current) void inspect();
  }, [active, inspect]);

  const write = useCallback((intent: EditorWriteIntent, autosaveSequence?: number): Promise<void> => {
    if (transportHeld.current || !attachedRef.current || reconnectRequired.current || livePaused.current || statusGate.current) return Promise.resolve();
    if (timer.current) { clearTimeout(timer.current); timer.current = null; }
    const job = queue.current.then(async () => {
      if (!alive.current || !current.current || !attachedRef.current || reconnectRequired.current || livePaused.current || statusGate.current) return;
      // A queued timer only authorizes saving the edit that has finished waiting.
      if (autosaveSequence !== undefined && (blocked.current || pending.current?.sequence !== autosaveSequence)) return;
      const captured = pending.current;
      const workspace = current.current;
      setBusy(true);
      try {
        const result = await commands.editorialSettle({
          edition_id: workspace.edition_id, expected_revision: workspace.revision,
          edit: captured ? { id: captured.id, text: captured.text } : null, intent,
        }, libraryPath ?? null);
        if (!alive.current) return;
        if (result.status === "error") throw new Error(result.error);
        current.current = result.data.workspace;
        setView(result.data.workspace);
        // Acknowledging an older keystroke must never erase newer local input.
        if (captured && pending.current?.sequence === captured.sequence) {
          pending.current = null;
          setInput(null);
        }
        blocked.current = result.data.operation_error != null;
        setError(result.data.operation_error ?? null);
      } catch (error) {
        if (!alive.current) return;
        blocked.current = true;
        setError(String(error));
      } finally { if (alive.current) setBusy(false); }
    });
    queue.current = job;
    return job;
  }, [libraryPath]);

  const scheduleAutosave = useCallback(() => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    const edit = pending.current;
    if (!edit || blocked.current || transportHeld.current || !attachedRef.current || reconnectRequired.current || livePaused.current || statusGate.current) return;
    timer.current = setTimeout(() => {
      timer.current = null;
      void write({ type: "save" }, edit.sequence);
    }, 500);
  }, [write]);

  const change = useCallback((id: string, text: string) => {
    pending.current = { id, text, sequence: ++sequence.current };
    setInput({ id, text });
    scheduleAutosave();
  }, [scheduleAutosave]);

  const applyReview = useCallback((revision: string, action: Extract<EditorAction, { type: "resolve" | "adopt" }>): Promise<void> => {
    if (transportHeld.current || !attachedRef.current || reconnectRequired.current || livePaused.current || statusGate.current) return Promise.resolve();
    if (timer.current) { clearTimeout(timer.current); timer.current = null; }
    const job = queue.current.then(async () => {
      if (!alive.current || !current.current || !attachedRef.current || reconnectRequired.current || livePaused.current || statusGate.current) return;
      // Never implicitly settle newer typing into an older reviewed snapshot.
      if (pending.current) { blocked.current = true; setError(t("editor.resolution.unsettled")); return; }
      setBusy(true);
      try {
        const result = await commands.editorialApply({ edition_id: current.current.edition_id, expected_revision: revision, action }, libraryPath ?? null);
        if (!alive.current) return;
        if (result.status === "error") throw new Error(result.error);
        current.current = result.data;
        setView(result.data);
        // This is an explicit review document load, not a same-key save acknowledgment.
        // Leave a widget containing newer typing (including undo history) alone.
        setLoadedDocuments(previous => ({ ...previous, ...Object.fromEntries(result.data.chapters
          .filter(chapter => chapter.id !== pending.current?.id).map(chapter => [chapter.id, result.data.revision])) }));
        blocked.current = false;
        setError(null);
      } catch (error) {
        if (!alive.current) return;
        blocked.current = true;
        setError(String(error));
      } finally { if (alive.current) setBusy(false); }
    });
    queue.current = job;
    return job;
  }, [t, libraryPath]);

  useEffect(() => {
    if (!attached) {
      if (timer.current) { clearTimeout(timer.current); timer.current = null; }
      if (current.current) { reconnectRequired.current = true; setNeedsReconnect(true); }
    }
  }, [attached]);

  const reconnect = useCallback((): Promise<void> => {
    if (!attachedRef.current || transportHeld.current || !libraryPath || statusGate.current) return Promise.resolve();
    const job = queue.current.then(async () => {
      if (!alive.current || !current.current) return;
      setBusy(true);
      try {
        const workspace = current.current;
        const result = await commands.editorialReconnect(libraryPath, { edition_id: workspace.edition_id, expected_revision: workspace.revision });
        if (!alive.current) return;
        if (result.status === "error") throw new Error(result.error);
        current.current = result.data;
        setView(result.data);
        // Read-only owner validation, not a document load or input acknowledgment.
        // Preserve pending input and widget undo; do not resume failed save retries.
        reconnectRequired.current = false; setNeedsReconnect(false);
        blocked.current = false; setError(null);
      } catch (error) { if (alive.current) { blocked.current = true; setError(String(error)); } }
      finally { if (alive.current) setBusy(false); }
    });
    queue.current = job;
    return job;
  }, [libraryPath]);

  const liveRecovery = useCallback((action: EditorLiveAction): Promise<void> => {
    if (!libraryPath || !attachedRef.current || transportHeld.current || reconnectRequired.current || statusGate.current) return Promise.resolve();
    // Pause immediately, including queued debounce work. No transient wording is
    // submitted/acknowledged by this separate recovery transport.
    livePaused.current = true; setRecoveryPaused(true);
    blocked.current = true;
    if (timer.current) { clearTimeout(timer.current); timer.current = null; }
    const job = queue.current.then(async () => {
      if (!alive.current || !current.current || !attachedRef.current) return;
      setBusy(true);
      try {
        const workspace = current.current;
        const result = await commands.editorialLiveRecovery(libraryPath, {
          edition_id: workspace.edition_id, expected_revision: workspace.revision, action,
        });
        if (!alive.current) return;
        if (result.status === "error") throw new Error(result.error);
        if (result.data.type === "opened") {
          current.current = result.data.workspace; setView(result.data.workspace);
          openingRef.current = null; setOpening(null);
          livePaused.current = false; setRecoveryPaused(false);
          // No document load, pending-input acknowledgment or automatic retry.
        } else { openingRef.current = result.data; setOpening(result.data); }
        setError(null);
      } catch (error) { if (alive.current) setError(String(error)); }
      finally { if (alive.current) setBusy(false); }
    });
    queue.current = job;
    return job;
  }, [libraryPath]);
  const inspectLive = useCallback(() => liveRecovery({ type: "inspect" }), [liveRecovery]);
  const recoverLive = useCallback(() => liveRecovery({ type: "recover" }), [liveRecovery]);
  const resumeLive = useCallback((checkpointId: string) => liveRecovery({ type: "resume", checkpoint_id: checkpointId }), [liveRecovery]);

  const inspectStatus = useCallback((): Promise<void> => {
    if (!libraryPath || !attachedRef.current || transportHeld.current) return Promise.resolve();
    statusGate.current = true; setStatusPaused(true); blocked.current = true;
    observedStatusRef.current = null; setObservedStatus(null);
    if (timer.current) { clearTimeout(timer.current); timer.current = null; }
    const job = queue.current.then(async () => {
      if (!alive.current || !current.current || !attachedRef.current) return;
      setBusy(true);
      try {
        const result = await commands.editorialInspectStatus(libraryPath, { edition_id: current.current.edition_id });
        if (!alive.current) return;
        if (result.status === "error") throw new Error(result.error);
        observedStatusRef.current = result.data; setObservedStatus(result.data); setError(null);
      } catch (error) { if (alive.current) setError(String(error)); }
      finally { if (alive.current) setBusy(false); }
    });
    queue.current = job; return job;
  }, [libraryPath]);

  const confirmStatus = useCallback((): Promise<void> => {
    if (!libraryPath || !attachedRef.current || transportHeld.current) return Promise.resolve();
    const captured = observedStatusRef.current;
    if (!captured) return Promise.resolve();
    const job = queue.current.then(async () => {
      if (!alive.current || !current.current || !attachedRef.current || observedStatusRef.current !== captured) return;
      setBusy(true);
      try {
        const result = await commands.editorialConfirmStatus(libraryPath, {
          edition_id: current.current.edition_id, checkpoint_id: current.current.checkpoint_id,
          expected_revision: captured.workspace.revision,
        });
        if (!alive.current) return;
        if (result.status === "error") throw new Error(result.error);
        current.current = result.data.workspace; setView(result.data.workspace);
        reconnectRequired.current = false; setNeedsReconnect(false);
        const paused = result.data.requires_resume || result.data.recovery_required;
        livePaused.current = paused; statusGate.current = false; setRecoveryPaused(paused); setStatusPaused(false);
        observedStatusRef.current = null; setObservedStatus(null);
        openingRef.current = null; setOpening(null); setError(null);
        // Confirming observed ownership acknowledges NO keystrokes and loads NO
        // document. Keep pending input/undo; next save or recovery step is explicit.
      } catch (error) { if (alive.current) setError(String(error)); }
      finally { if (alive.current) setBusy(false); }
    });
    queue.current = job; return job;
  }, [libraryPath]);

  const resolve = useCallback((revision: string, reviewId: string, chapters: EditorChapterInput[]) =>
    applyReview(revision, { type: "resolve", review_id: reviewId, chapters }), [applyReview]);
  const adopt = useCallback((revision: string, reviewId: string, assignments: EditorAssignment[]) =>
    applyReview(revision, { type: "adopt", review_id: reviewId, assignments }), [applyReview]);

  useEffect(() => {
    if (!libraryPath) return;
    return registerEditorialInput(libraryPath, async (): Promise<EditorialInputCapture | null> => {
      if (!attachedRef.current) return null;
      if (reconnectRequired.current) throw new Error(t("editor.connection.required"));
      if (statusGate.current) throw new Error(t("editor.status.paused"));
      if (livePaused.current) throw new Error(t("editor.live.paused"));
      transportHeld.current = true;
      setTransportBusy(true);
      if (timer.current) { clearTimeout(timer.current); timer.current = null; }
      const release = () => {
        transportHeld.current = false;
        if (!alive.current) return;
        setTransportBusy(false);
        scheduleAutosave();
      };
      try {
        await queue.current;
        if (!alive.current || !current.current) { release(); return null; }
        const captured = pending.current;
        const workspace = current.current;
        return {
          input: { edition_id: workspace.edition_id, expected_revision: workspace.revision,
            edit: captured ? { id: captured.id, text: captured.text } : null },
          acknowledge: outcome => {
            if (!alive.current) return;
            if (outcome.settlement) {
              current.current = outcome.settlement.workspace;
              setView(outcome.settlement.workspace);
              if (captured && pending.current?.sequence === captured.sequence) { pending.current = null; setInput(null); }
            }
            const error = outcome.error ?? outcome.settlement?.operation_error ?? null;
            blocked.current = error !== null;
            setError(error);
          },
          fail: error => { blocked.current = true; if (alive.current) setError(error); },
          release,
        };
      } catch (error) { release(); throw error; }
    });
  }, [libraryPath, scheduleAutosave, t]);

  // A finding was applied through the ordinary editor save path. Adopt the returned workspace,
  // and acknowledge local input only when the saved text is the input we already hold.
  const acceptAssessmentWrite = useCallback((workspace: EditorWorkspace, refused: boolean) => {
    current.current = workspace;
    setView(workspace);
    const saved = pending.current
      ? workspace.chapters.find(chapter => chapter.id === pending.current?.id)
      : undefined;
    if (pending.current && saved?.text === pending.current.text) {
      pending.current = null;
      setInput(null);
    }
    blocked.current = refused;
    if (!refused) setError(null);
    // A conflicting newer keystroke must not be replaced by the saved document.
    return !(pending.current && saved?.text !== pending.current.text);
  }, []);

  useEffect(() => {
    const warn = (event: BeforeUnloadEvent) => {
      if (pending.current) { event.preventDefault(); event.returnValue = ""; }
    };
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, []);

  return { view, opening, input, loadedDocuments, needsReconnect, reconnect, recoveryPaused, statusPaused, observedStatus, inspectStatus, confirmStatus, inspectLive, recoverLive, resumeLive, pending: input !== null, busy: busy || transportBusy, error, change, write, inspect, recover, reload, resume, resolve, adopt, acceptAssessmentWrite };
}
