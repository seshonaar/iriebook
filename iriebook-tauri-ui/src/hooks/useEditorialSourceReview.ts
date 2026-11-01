import { useEffect, useRef, useState } from "react";
import { commands, type EditorAssignment, type EditorReviewRequest, type EditorSourcePlan, type EditorSourcePreview } from "../bindings";

/** Read-only, revision-pinned IPC for an explicitly opened source-review form.
 * Components are keyed by checkpoint/review revision; late responses cannot revive
 * plans invalidated by newer form choices or a departed review. */
export function useEditorialSourceReview(request: EditorReviewRequest, libraryPath?: string) {
  const [preview, setPreview] = useState<EditorSourcePreview | null>(null);
  const [plan, setPlan] = useState<EditorSourcePlan | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const alive = useRef(true);
  const sequence = useRef(0);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);

  const invalidate = () => { ++sequence.current; setPlan(null); setBusy(false); };
  const inspect = async () => {
    const captured = ++sequence.current;
    setPreview(null); setPlan(null); setBusy(true); setError(null);
    try {
      const result = await commands.editorialSourcePreview(request, libraryPath ?? null);
      if (!alive.current || captured !== sequence.current) return;
      if (result.status === "error") { setError(result.error); return; }
      setPreview(result.data);
    } catch (error) { if (alive.current && captured === sequence.current) setError(String(error)); }
    finally { if (alive.current && captured === sequence.current) setBusy(false); }
  };
  const validate = async (assignments: EditorAssignment[]) => {
    const captured = ++sequence.current;
    setPlan(null); setBusy(true); setError(null);
    try {
      const result = await commands.editorialSourcePlan(request, assignments, libraryPath ?? null);
      if (!alive.current || captured !== sequence.current) return;
      if (result.status === "error") { setError(result.error); return; }
      setPlan(result.data);
    } catch (error) { if (alive.current && captured === sequence.current) setError(String(error)); }
    finally { if (alive.current && captured === sequence.current) setBusy(false); }
  };
  return { preview, plan, busy, error, inspect, validate, invalidate };
}
