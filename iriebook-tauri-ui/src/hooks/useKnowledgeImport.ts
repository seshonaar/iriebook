import { useCallback, useState } from "react";
import {
  commands,
  type KnowledgeImportDecisionInput,
  type KnowledgeImportOutcomeView,
  type KnowledgeImportPreviewView,
  type ManualInstructionCopyView,
} from "../bindings";

export function useKnowledgeImport(
  bookPath: string,
  libraryPath: string,
  onKnowledgeChanged?: () => void,
  onInstructionsChanged?: () => void,
) {
  const [preview, setPreview] = useState<KnowledgeImportPreviewView | null>(null);
  const [outcome, setOutcome] = useState<KnowledgeImportOutcomeView | null>(null);
  const [copyOutcome, setCopyOutcome] = useState<ManualInstructionCopyView | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(
    async (donorPath: string) => {
      setBusy(true);
      setError(null);
      setOutcome(null);
      setCopyOutcome(null);
      try {
        const result = await commands.translationKnowledgeImportPreview(bookPath, donorPath);
        if (result.status === "error") {
          setError(result.error);
          setPreview(null);
          return null;
        }
        setPreview(result.data);
        return result.data;
      } catch (cause) {
        setError(String(cause));
        setPreview(null);
        return null;
      } finally {
        setBusy(false);
      }
    },
    [bookPath],
  );

  const adopt = useCallback(
    async (donorPath: string, decisions: KnowledgeImportDecisionInput[]) => {
      if (!preview) return null;
      setBusy(true);
      setError(null);
      try {
        const result = await commands.translationKnowledgeImportAdopt(
          bookPath,
          donorPath,
          preview.donor_revision,
          preview.receiver_revision,
          decisions,
        );
        if (result.status === "error") {
          setError(result.error);
          return null;
        }
        setOutcome(result.data);
        if (result.data.state === "imported" || result.data.state === "no_change") {
          onKnowledgeChanged?.();
        }
        return result.data;
      } catch (cause) {
        setError(String(cause));
        return null;
      } finally {
        setBusy(false);
      }
    },
    [bookPath, onKnowledgeChanged, preview],
  );

  const copyInstructions = useCallback(
    async (donorPath: string, expectedReceiver: string | null) => {
      setBusy(true);
      setError(null);
      try {
        const result = await commands.translationKnowledgeImportCopyInstructions(
          bookPath,
          libraryPath,
          donorPath,
          expectedReceiver,
        );
        if (result.status === "error") {
          setError(result.error);
          return null;
        }
        setCopyOutcome(result.data);
        onInstructionsChanged?.();
        return result.data;
      } catch (cause) {
        setError(String(cause));
        return null;
      } finally {
        setBusy(false);
      }
    },
    [bookPath, libraryPath, onInstructionsChanged],
  );

  return { preview, outcome, copyOutcome, busy, error, load, adopt, copyInstructions };
}
