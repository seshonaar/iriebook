import { useCallback, useEffect, useRef, useState } from "react";
import { commands, type InstructionsView } from "../bindings";

const EMPTY_INSTRUCTIONS: InstructionsView = { book: null, edition: null };

/**
 * Reads and writes the two durable manual-instruction homes. Views come only from command
 * results; the hook never predicts a new hash after a refusal.
 */
export function useTranslationInstructions(
  bookPath: string,
  libraryPath: string,
  active: boolean,
  onChanged?: () => void,
) {
  const [instructions, setInstructions] = useState<InstructionsView>(EMPTY_INSTRUCTIONS);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const loadSequence = useRef(0);

  const reload = useCallback(async () => {
    const sequence = ++loadSequence.current;
    if (!active || !libraryPath) return;
    const result = await commands.translationInstructionsView(bookPath, libraryPath);
    if (sequence !== loadSequence.current) return;
    if (result.status === "error") {
      setError(result.error);
      return;
    }
    setInstructions(result.data);
    setError(null);
  }, [active, bookPath, libraryPath]);

  useEffect(() => {
    void reload();
  }, [reload]);

  const saveInstructions = useCallback(
    async (level: "book" | "edition", expectedHash: string | null, text: string) => {
      setBusy(true);
      try {
        const result = await commands.translationInstructionsSave(
          bookPath,
          libraryPath,
          level,
          expectedHash,
          text,
        );
        if (result.status === "error") {
          setError(result.error);
          return;
        }
        setInstructions(result.data);
        setError(null);
        onChanged?.();
      } catch (cause) {
        setError(String(cause));
      } finally {
        setBusy(false);
      }
    },
    [bookPath, libraryPath, onChanged],
  );

  return {
    instructions,
    busy,
    error,
    reload,
    saveInstructions,
  };
}
