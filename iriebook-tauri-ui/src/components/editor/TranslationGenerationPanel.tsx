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
}: {
  bookPath: string;
  libraryPath: string;
  chapterId: string;
  heading: string;
  disabled: boolean;
  /** Stopping must not be disabled by an in-flight settlement: a run can always be stopped. */
  stopDisabled?: boolean;
}) {
  const { t } = useTranslation();
  const generation = useTranslationGeneration(bookPath, libraryPath, chapterId, !disabled);
  const view = generation.view;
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

  return (
    <section aria-label={t("translation.generation.title")} data-testid="generation-section" className="flex flex-col gap-3">
      <h3>{t("translation.generation.forChapter", { heading })}</h3>
      {generation.error && <p role="alert" className="text-destructive">{generation.error}</p>}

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
        <dl aria-label={t("translation.generation.planSummary")} data-testid="plan-summary" className="grid grid-cols-2 gap-1">
          <dt>{t("translation.generation.passages")}</dt><dd>{generation.preview.summary.passage_count}</dd>
          <dt>{t("translation.generation.batches")}</dt><dd>{generation.preview.summary.batch_count}</dd>
          <dt>{t("translation.generation.availableInput")}</dt><dd>{generation.preview.summary.available_input}</dd>
          <dt>{t("translation.generation.estimator")}</dt><dd>{generation.preview.summary.estimator}</dd>
          <dt>{t("translation.generation.knowledge.protocolOverhead")}</dt><dd>{generation.preview.summary.protocol_overhead}</dd>
          {generation.preview.operation && <>
            <dt>{t("translation.generation.provider")}</dt><dd>{generation.preview.operation.provider}</dd>
            <dt>{t("translation.generation.model")}</dt><dd>{generation.preview.operation.model}</dd>
          </>}
        </dl>
      )}

      {view?.knowledge && (
        <dl aria-label={t("translation.generation.knowledge.title")} data-testid="knowledge-disclosure" className="grid grid-cols-2 gap-1">
          <dt>{t("translation.generation.knowledge.reserve")}</dt><dd>{view.knowledge.allowance_tokens}</dd>
          <dt>{t("translation.generation.knowledge.guidanceEntries")}</dt><dd>{view.knowledge.guidance_entries}</dd>
          <dt>{t("translation.generation.knowledge.activeTerminology")}</dt><dd>{view.knowledge.active_terminology}</dd>
        </dl>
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
          <ul aria-label={t("translation.generation.batchList")} className="flex flex-wrap gap-2">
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

      {generation.outcome && (
        <p role="status" data-testid="generation-outcome">
          {t(`translation.generation.state.${generation.outcome.state}`)}
        </p>
      )}
    </section>
  );
}
