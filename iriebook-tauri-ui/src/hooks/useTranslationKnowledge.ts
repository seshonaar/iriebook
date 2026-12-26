import { useCallback, useEffect, useRef, useState } from "react";
import {
  commands,
  type InstructionsView,
  type KnowledgeEntryDraft,
  type KnowledgeView,
} from "../bindings";

const EMPTY_INSTRUCTIONS: InstructionsView = { book: null, edition: null };
const EMPTY_KNOWLEDGE: KnowledgeView = { revision: null, entries: [] };

/**
 * Reads and writes the two durable knowledge facts. Views come only from command results; the
 * hook never predicts a new revision after a refusal.
 */
export function useTranslationKnowledge(
  bookPath: string,
  libraryPath: string,
  active: boolean,
  onChanged?: () => void,
) {
  const [instructions, setInstructions] = useState<InstructionsView>(EMPTY_INSTRUCTIONS);
  const [knowledge, setKnowledge] = useState<KnowledgeView>(EMPTY_KNOWLEDGE);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const loadSequence = useRef(0);

  const reload = useCallback(async () => {
    const sequence = ++loadSequence.current;
    if (!active || !libraryPath) return;
    const [nextInstructions, nextKnowledge] = await Promise.all([
      commands.translationInstructionsView(bookPath, libraryPath),
      commands.translationKnowledgeView(bookPath),
    ]);
    if (sequence !== loadSequence.current) return;
    if (nextInstructions.status === "error") {
      setError(nextInstructions.error);
      return;
    }
    if (nextKnowledge.status === "error") {
      setError(nextKnowledge.error);
      return;
    }
    setInstructions(nextInstructions.data);
    setKnowledge(nextKnowledge.data);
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

  const mutate = useCallback(
    async (
      operation: () => Promise<
        { status: "ok"; data: KnowledgeView } | { status: "error"; error: string }
      >,
    ) => {
      setBusy(true);
      try {
        const result = await operation();
        if (result.status === "error") {
          setError(result.error);
          return false;
        }
        setKnowledge(result.data);
        setError(null);
        onChanged?.();
        return true;
      } catch (cause) {
        setError(String(cause));
        return false;
      } finally {
        setBusy(false);
      }
    },
    [onChanged],
  );

  const add = useCallback(
    (draft: KnowledgeEntryDraft) =>
      mutate(() =>
        commands.translationKnowledgeAdd(bookPath, knowledge.revision, draft),
      ),
    [bookPath, knowledge.revision, mutate],
  );

  const replace = useCallback(
    (id: string, draft: KnowledgeEntryDraft) =>
      mutate(() =>
        commands.translationKnowledgeReplace(bookPath, knowledge.revision, id, draft),
      ),
    [bookPath, knowledge.revision, mutate],
  );

  const setStatus = useCallback(
    (id: string, status: "active" | "disabled") =>
      mutate(() =>
        commands.translationKnowledgeSetStatus(
          bookPath,
          knowledge.revision,
          id,
          status,
        ),
      ),
    [bookPath, knowledge.revision, mutate],
  );

  const remove = useCallback(
    (id: string) =>
      mutate(() =>
        commands.translationKnowledgeRemove(bookPath, knowledge.revision, id),
      ),
    [bookPath, knowledge.revision, mutate],
  );

  return {
    instructions,
    knowledge,
    busy,
    error,
    reload,
    saveInstructions,
    add,
    replace,
    setStatus,
    remove,
  };
}
