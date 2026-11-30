import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../ui/button";
import { commands, type KnowledgeImportDecisionInput } from "../../bindings";
import { useKnowledgeImport } from "../../hooks/useKnowledgeImport";

/**
 * Donor import is one reviewed action per entry; copying edition instructions is a separate
 * action with a different effect (replace, not add). The dialog never combines them.
 */
export function TranslationKnowledgeImport({
  bookPath,
  libraryPath,
  editionInstructionHash,
  active,
  onKnowledgeChanged,
  onInstructionsChanged,
}: {
  bookPath: string;
  libraryPath: string;
  editionInstructionHash: string | null;
  active: boolean;
  onKnowledgeChanged?: () => void;
  onInstructionsChanged?: () => void;
}) {
  const { t } = useTranslation();
  const importer = useKnowledgeImport(bookPath, libraryPath, onKnowledgeChanged, onInstructionsChanged);
  const [open, setOpen] = useState(false);
  const [copyOpen, setCopyOpen] = useState(false);
  const [donorPath, setDonorPath] = useState("");
  const [copyDonorPath, setCopyDonorPath] = useState("");
  const [decisions, setDecisions] = useState<Record<string, boolean>>({});

  const chooseDonor = async (copy = false) => {
    const result = await commands.selectFile(t("knowledge.import.chooseTitle"), [["Markdown", ["md"]]]);
    if (result.status === "ok" && result.data) {
      if (copy) setCopyDonorPath(result.data);
      else {
        setDonorPath(result.data);
        setDecisions({});
      }
    }
  };

  const preview = async () => {
    const next = await importer.load(donorPath);
    if (next) {
      setDecisions(Object.fromEntries(next.entries.map(entry => [entry.id, false])));
    }
  };

  const allDecided = importer.preview?.entries.every(entry => decisions[entry.id] !== undefined) ?? false;
  const adoptDecisions = (): KnowledgeImportDecisionInput[] =>
    (importer.preview?.entries ?? []).flatMap(entry =>
      decisions[entry.id] === undefined ? [] : [{ entry: entry.id, accepted: decisions[entry.id] }]);

  return (
    <section aria-label={t("knowledge.import.title")} data-testid="knowledge-import" className="flex flex-col gap-3 rounded border p-3">
      <div className="flex flex-wrap items-center gap-3">
        <h4>{t("knowledge.import.title")}</h4>
        <button type="button" disabled={!active} onClick={() => setOpen(value => !value)}>
          {open ? t("knowledge.import.close") : t("knowledge.import.open")}
        </button>
        <button type="button" disabled={!active} onClick={() => setCopyOpen(value => !value)}>
          {copyOpen ? t("knowledge.import.closeCopy") : t("knowledge.import.copyOpen")}
        </button>
      </div>
      <p>{t("knowledge.import.explanation")}</p>
      {open && (
        <div role="dialog" aria-label={t("knowledge.import.dialogTitle")} className="flex flex-col gap-3">
          <p>{t("knowledge.import.separateActions")}</p>
          <label className="flex flex-col gap-1">
            <span>{t("knowledge.import.donorPath")}</span>
            <input value={donorPath} onChange={event => setDonorPath(event.target.value)}
              placeholder={t("knowledge.import.donorPlaceholder")} />
          </label>
          <div className="flex flex-wrap gap-2">
            <button type="button" disabled={!active} onClick={() => void chooseDonor()}>
              {t("knowledge.import.choose")}
            </button>
            <Button type="button" disabled={!active || importer.busy || !donorPath}
              onClick={() => void preview()}>
              {t("knowledge.import.preview")}
            </Button>
          </div>
          {importer.error && <p role="alert" className="text-destructive">{importer.error}</p>}
          {importer.preview && (
            <div data-testid="knowledge-import-preview" data-donor={importer.preview.donor_edition}>
              <p>{t("knowledge.import.donorSummary", {
                donor: importer.preview.donor_target_language,
                receiver: importer.preview.receiver_target_language,
              })}</p>
              <p>{t("knowledge.import.reimportWarning")}</p>
              {importer.preview.entries.length === 0 && <p>{t("knowledge.import.empty")}</p>}
              <ul className="flex flex-col gap-2">
                {importer.preview.entries.map(entry => (
                  <li key={entry.id} data-testid={`knowledge-import-entry-${entry.id}`}
                    data-language-specific={entry.language_specific} className="flex flex-col gap-1 rounded border p-2">
                    <div className="flex flex-wrap items-center gap-2">
                      <strong>{t(`knowledge.category.${entry.category}`)}</strong>
                      <span>{t(`knowledge.status.${entry.status}`)}</span>
                      {entry.language_specific && <span data-testid="knowledge-import-language-flag">{t("knowledge.import.languageSpecific")}</span>}
                      <label className="flex items-center gap-1">
                        <input type="checkbox" checked={decisions[entry.id] ?? false}
                          onChange={event => setDecisions(previous => ({ ...previous, [entry.id]: event.target.checked }))} />
                        {t("knowledge.import.acceptEntry")}
                      </label>
                    </div>
                    {entry.text && <p className="whitespace-pre-wrap">{entry.text}</p>}
                    {entry.source_term !== null && (
                      <p>{t("knowledge.entries.terminology", { source: entry.source_term, preferred: entry.preferred ?? "" })}</p>
                    )}
                    <p>{entry.rationale}</p>
                  </li>
                ))}
              </ul>
              <div className="flex flex-wrap gap-2">
                <Button type="button" disabled={importer.busy || !allDecided}
                  onClick={() => void importer.adopt(adoptDecisions())}>
                  {t("knowledge.import.adopt")}
                </Button>
              </div>
            </div>
          )}
          {importer.outcome && (
            <div role="status" data-testid="knowledge-import-outcome" data-state={importer.outcome.state}>
              <p>{t(`knowledge.import.outcome.${importer.outcome.state}`, { entry: importer.outcome.unknown_entry ?? "" })}</p>
              {importer.outcome.imported.length > 0 && <p>{t("knowledge.import.importedCount", { count: importer.outcome.imported.length })}</p>}
            </div>
          )}
        </div>
      )}
      {copyOpen && (
        <div role="dialog" aria-label={t("knowledge.import.copyDialogTitle")} className="flex flex-col gap-3">
          <p>{t("knowledge.import.copyExplanation")}</p>
          <label className="flex flex-col gap-1">
            <span>{t("knowledge.import.donorPath")}</span>
            <input value={copyDonorPath} onChange={event => setCopyDonorPath(event.target.value)}
              placeholder={t("knowledge.import.donorPlaceholder")} />
          </label>
          <div className="flex flex-wrap gap-2">
            <button type="button" disabled={!active} onClick={() => void chooseDonor(true)}>
              {t("knowledge.import.choose")}
            </button>
            <Button type="button" disabled={!active || importer.busy || !copyDonorPath}
              onClick={() => void importer.copyInstructions(copyDonorPath, editionInstructionHash)}>
              {t("knowledge.import.copyInstructions")}
            </Button>
          </div>
          {importer.copyOutcome && (
            <div role="status" data-testid="knowledge-instruction-copy-outcome" data-state={importer.copyOutcome.state}>
              <p>{t(`knowledge.import.copyOutcome.${importer.copyOutcome.state}`)}</p>
            </div>
          )}
        </div>
      )}
    </section>
  );
}
