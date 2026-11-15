import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useTranslationGeneration } from "../../hooks/useTranslationGeneration";

/**
 * Generation surface for one chapter. It shows the record the backend returned and offers
 * only explicit acts: plan, run or resume, stop, acknowledge, regenerate.
 */
export function TranslationGenerationPanel({
  bookPath,
  libraryPath,
  chapterId,
  heading,
  disabled,
  stopDisabled,
  hasExistingText = false,
  onUseTranslation,
}: {
  bookPath: string;
  libraryPath: string;
  chapterId: string;
  heading: string;
  disabled: boolean;
  /** Stopping must not be disabled by an in-flight settlement: a run can always be stopped. */
  stopDisabled?: boolean;
  hasExistingText?: boolean;
  onUseTranslation?: (text: string) => Promise<void>;
}) {
  const { t } = useTranslation();
  const generation = useTranslationGeneration(bookPath, libraryPath, chapterId, !disabled);
  const [applied, setApplied] = useState(false);
  const [applyError, setApplyError] = useState<string | null>(null);
  const view = generation.view;
  useEffect(() => {
    setApplied(false);
    setApplyError(null);
  }, [generation.assembled?.operation, view?.id]);
  const running = view?.status === "running" || generation.busy;
  const canResume = view && (view.status === "planned" || view.status === "incomplete") && view.resumable_batches.length > 0;
  const canStop = view && (view.status === "running" || view.status === "planned" || view.status === "incomplete");
  // A regeneration supersedes the attempt it targets, so it must not be offered while that
  // attempt is running: the backend refuses it on ownership, and the surface should not invite
  // an act it will refuse.
  const canRegenerate = view
    && view.status !== "superseded"
    && view.status !== "running"
    && view.status !== "cancel_requested";

  const useGenerated = async () => {
    if (!generation.assembled?.complete || !onUseTranslation) return;
    setApplyError(null);
    try {
      await onUseTranslation(generation.assembled.text);
      setApplied(true);
    } catch (error) {
      setApplyError(String(error));
    }
  };

  return (
    <section aria-label={t("translation.generation.title")} data-testid="generation-section" className="flex flex-col gap-3">
      <h3>{t("translation.generation.forChapter", { heading })}</h3>
      {generation.error && <p role="alert" className="text-destructive">{generation.error}</p>}
      {generation.assembledError && <p role="alert" className="text-destructive">{generation.assembledError}</p>}

      <div className="flex flex-wrap gap-2">
        <button type="button" aria-label={t("translation.generation.plan")} disabled={disabled || generation.busy}
          onClick={() => void generation.plan()}>
          {t("translation.generation.plan")}
        </button>
        <button type="button" aria-label={t("translation.generation.start")}
          disabled={disabled || running || !generation.preview?.operation}
          onClick={() => void generation.start(generation.preview!.operation!.id)}>
          {t("translation.generation.start")}
        </button>
        {canResume && <button type="button" aria-label={t("translation.generation.resume")} disabled={disabled || running}
          onClick={() => void generation.start(view.id)}>
          {t("translation.generation.resume")}
        </button>}
        {canStop && <button type="button" aria-label={t("translation.generation.stop")} disabled={stopDisabled ?? disabled}
          onClick={() => void generation.cancel()}>
          {t("translation.generation.stop")}
        </button>}
        {canRegenerate && <button type="button" aria-label={t("translation.generation.regenerate")}
          disabled={disabled || running} onClick={() => void generation.regenerate(view.id)}>
          {t("translation.generation.regenerate")}
        </button>}
      </div>

      {generation.preview?.refusal && (
        <div role="status" aria-label={t("translation.generation.refused")}>
          <p>{generation.preview.refusal.message}</p>
          <p>{t(`translation.generation.reason.${generation.preview.refusal.reason}`)}</p>
        </div>
      )}

      {generation.preview?.summary && (
        <section data-testid="plan-summary" className="rounded-lg border bg-muted/30 p-3">
          <p className="text-sm font-medium">{t("translation.generation.ready")}</p>
          {generation.preview.operation && (
            <p className="mt-1 text-xs text-muted-foreground">
              {t("translation.generation.using", {
                provider: generation.preview.operation.provider,
                model: generation.preview.operation.model,
              })}
            </p>
          )}
          <details className="mt-2">
            <summary className="cursor-pointer text-xs font-medium text-muted-foreground">
              {t("translation.generation.technicalDetails")}
            </summary>
            <dl aria-label={t("translation.generation.planSummary")} className="mt-2 grid grid-cols-2 gap-1 text-xs">
              <dt>{t("translation.generation.passages")}</dt><dd>{generation.preview.summary.passage_count}</dd>
              <dt>{t("translation.generation.batches")}</dt><dd>{generation.preview.summary.batch_count}</dd>
              <dt>{t("translation.generation.availableInput")}</dt><dd>{generation.preview.summary.available_input}</dd>
              <dt>{t("translation.generation.estimator")}</dt><dd>{generation.preview.summary.estimator}</dd>
              <dt>{t("translation.generation.knowledge.protocolOverhead")}</dt><dd>{generation.preview.summary.protocol_overhead}</dd>
            </dl>
            {view?.knowledge && (
              <dl aria-label={t("translation.generation.knowledge.title")} data-testid="knowledge-disclosure" className="mt-2 grid grid-cols-2 gap-1 text-xs">
                <dt>{t("translation.generation.knowledge.reserve")}</dt><dd>{view.knowledge.allowance_tokens}</dd>
                <dt>{t("translation.generation.knowledge.guidanceEntries")}</dt><dd>{view.knowledge.guidance_entries}</dd>
                <dt>{t("translation.generation.knowledge.activeTerminology")}</dt><dd>{view.knowledge.active_terminology}</dd>
              </dl>
            )}
          </details>
        </section>
      )}

      {view && (
        <section aria-label={t("translation.generation.attempt")} className="flex flex-col gap-2">
          <p role="status">
            <span data-testid="generation-status">{t(`translation.generation.state.${view.status}`)}</span>
            {" · "}
            <span data-testid="generation-progress">
              {t("translation.generation.progress", { completed: view.completed_batches, total: view.total_batches })}
            </span>
          </p>
          <p data-testid="generation-attempt">{t("translation.generation.attemptNumber", { attempt: view.attempt })}</p>
          <details data-testid="batch-details">
            <summary className="cursor-pointer text-xs font-medium text-muted-foreground">
              {t("translation.generation.batchDetails")}
            </summary>
            <ul aria-label={t("translation.generation.batchList")} className="mt-2 flex flex-wrap gap-2">
              {view.batches.map(batch => (
                <li key={batch.index} data-testid={`batch-${batch.index}`} data-batch-state={batch.state}>
                  {batch.index + 1}: {t(`translation.generation.batchState.${batch.state}`)}
                  {batch.knowledge && <span data-testid={`batch-knowledge-${batch.index}`}>
                    {" · "}{t("translation.generation.knowledge.batch", {
                      selected: batch.knowledge.selected_tokens,
                      included: batch.knowledge.terminology_included,
                      omitted: batch.knowledge.terminology_omitted,
                      irrelevant: batch.knowledge.terminology_irrelevant,
                    })}
                  </span>}
                </li>
              ))}
            </ul>
          </details>
          {view.unknown_batches.length > 0 && (
            <div role="alert" aria-label={t("translation.generation.unknown")} className="flex flex-col gap-2">
              <p>{t("translation.generation.unknownExplanation", { batches: view.unknown_batches.map(index => index + 1).join(", ") })}</p>
              <button type="button" disabled={disabled}
                onClick={() => void generation.acknowledge(view.unknown_batches)}>
                {t("translation.generation.acknowledge")}
              </button>
            </div>
          )}
        </section>
      )}

      {generation.assembledBusy && view?.status === "completed" && (
        <p role="status">{t("translation.generation.result.loading")}</p>
      )}

      {generation.assembled?.complete && (
        <section data-testid="generated-result" className="flex flex-col gap-2 rounded-lg border bg-card p-3">
          <div>
            <h4 className="text-sm font-semibold">{t("translation.generation.result.title")}</h4>
            <p className="text-xs text-muted-foreground">{t("translation.generation.result.explanation")}</p>
          </div>
          <pre data-testid="generated-text" className="max-h-64 overflow-auto whitespace-pre-wrap rounded border bg-background p-3 text-sm">
            {generation.assembled.text}
          </pre>
          {applyError && <p role="alert" className="text-destructive">{applyError}</p>}
          {onUseTranslation && (
            <div className="flex flex-wrap items-center gap-3">
              <button type="button" disabled={disabled || generation.assembledBusy} onClick={() => void useGenerated()}>
                {hasExistingText
                  ? t("translation.generation.result.replace")
                  : t("translation.generation.result.use")}
              </button>
              {applied && <span role="status" className="text-sm text-primary">{t("translation.generation.result.applied")}</span>}
            </div>
          )}
        </section>
      )}

      {generation.assembled && !generation.assembled.complete && (
        <p role="status" className="text-sm text-muted-foreground">
          {t("translation.generation.result.incomplete", {
            batches: generation.assembled.missing_batches.map(index => index + 1).join(", "),
          })}
        </p>
      )}

      {generation.outcome && (
        <p role="status" data-testid="generation-outcome">
          {t(`translation.generation.state.${generation.outcome.state}`)}
        </p>
      )}
    </section>
  );
}
