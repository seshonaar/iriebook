import { useCallback, useEffect, useRef, useState } from "react";
import { commands, events, type OverlayView } from "../bindings";

/** The overlay command is the only source of ranges, labels and priority. The hook never
 * searches text; it re-reads after a durable editor revision, assessment settlement, or an
 * explicit knowledge edit. */
export function useTranslationOverlays(
  bookPath: string,
  libraryPath: string,
  chapterId: string,
  sourceText: string,
  translationText: string,
  revision: string,
  active: boolean,
) {
  const [view, setView] = useState<OverlayView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const sourceRef = useRef(sourceText);
  const translationRef = useRef(translationText);
  const requestSequence = useRef(0);
  sourceRef.current = sourceText;
  translationRef.current = translationText;

  const reload = useCallback(async () => {
    const sequence = ++requestSequence.current;
    if (!libraryPath || !chapterId) return;
    const result = await commands.translationOverlays(
      bookPath,
      libraryPath,
      chapterId,
      sourceRef.current,
      translationRef.current,
    );
    if (sequence !== requestSequence.current) return;
    if (result.status === "error") {
      setError(result.error);
      return;
    }
    setError(null);
    setView(result.data);
  }, [bookPath, libraryPath, chapterId]);

  useEffect(() => {
    void reload();
  }, [reload, revision, chapterId]);

  useEffect(() => {
    if (!active) return;
    const unlisten = events.translationAssessmentFinishedEvent.listen(() => {
      void reload();
    });
    // A completed source-update operation may publish a proposal with exact targets;
    // refresh the overlay projection without waiting for an unrelated editor revision.
    const sourceUpdate = events.translationSourceUpdateFinishedEvent.listen(() => {
      void reload();
    });
    return () => {
      void unlisten.then(off => off());
      void sourceUpdate.then(off => off());
    };
  }, [active, reload]);

  return { view, error, reload };
}
