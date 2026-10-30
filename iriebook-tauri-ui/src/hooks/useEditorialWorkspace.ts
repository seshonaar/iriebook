import { useCallback, useEffect, useRef, useState } from "react";
import { commands, type EditorChapterInput, type EditorWorkspace, type EditorWriteIntent } from "../bindings";

/** Editor-local input/transport scheduling only. Each request delegates the entire
 * checkpoint + save/accept/Refresh workflow to Rust. No canonical state machine. */
export function useEditorialWorkspace(bookPath: string, active: boolean) {
  const [view, setView] = useState<EditorWorkspace | null>(null);
  const [input, setInput] = useState<EditorChapterInput | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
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

  useEffect(() => {
    if (!active || current.current) return;
    let cancelled = false;
    setBusy(true);
    commands.editorialOpen(bookPath).then(result => {
      if (cancelled) return;
      if (result.status === "error") { setError(result.error); return; }
      current.current = result.data;
      setView(result.data);
      setError(null);
    }).catch(error => { if (!cancelled) setError(String(error)); })
      .finally(() => { if (!cancelled) setBusy(false); });
    return () => { cancelled = true; };
  }, [active, bookPath]);

  const write = useCallback((intent: EditorWriteIntent, automatic = false): Promise<void> => {
    if (timer.current) { clearTimeout(timer.current); timer.current = null; }
    const job = queue.current.then(async () => {
      if (!alive.current || !current.current || (automatic && (blocked.current || !pending.current))) return;
      const captured = pending.current;
      const workspace = current.current;
      setBusy(true);
      try {
        const result = await commands.editorialSettle({
          edition_id: workspace.edition_id, expected_revision: workspace.revision,
          edit: captured ? { id: captured.id, text: captured.text } : null, intent,
        });
        if (!alive.current) return;
        if (result.status === "error") throw new Error(result.error);
        current.current = result.data.workspace;
        setView(result.data.workspace);
        // Acknowledging an older keystroke must never erase newer local input.
        if (captured && pending.current?.sequence === captured.sequence) {
          pending.current = null;
          setInput(null);
        }
        blocked.current = result.data.operation_error !== null;
        setError(result.data.operation_error);
      } catch (error) {
        if (!alive.current) return;
        blocked.current = true;
        setError(String(error));
      } finally { if (alive.current) setBusy(false); }
    });
    queue.current = job;
    return job;
  }, []);

  const change = useCallback((id: string, text: string) => {
    const value = { id, text, sequence: ++sequence.current };
    pending.current = value;
    setInput({ id, text });
    if (timer.current) clearTimeout(timer.current);
    if (!blocked.current) timer.current = setTimeout(() => { void write({ type: "save" }, true); }, 500);
  }, [write]);

  useEffect(() => {
    const warn = (event: BeforeUnloadEvent) => {
      if (pending.current) { event.preventDefault(); event.returnValue = ""; }
    };
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, []);

  return { view, input, pending: input !== null, busy, error, change, write };
}
