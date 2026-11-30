import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands } from "../../bindings";
import { Button } from "../ui/button";
import { useTranslationGeneration } from "../../hooks/useTranslationGeneration";
import { BatchProgress } from "./BatchProgress";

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
  const [beforeStatus, setBeforeStatus] = useState<"saving" | "saved" | null>(null);
  const view = generation.view;
  useEffect(() => {
    setApplied(false);
    setApplyError(null);
    setBeforeStatus(null);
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

  const setAsBefore = async () => {
    const draft = generation.assembled;
    if (!draft?.complete) return;
    setApplyError(null);
    setBeforeStatus("saving");
    try {
      const result = await commands.translationGenerationSetKnowledgeBefore(bookPath, draft.operation);
      if (result.status === "error") throw new Error(result.error);
      setBeforeStatus("saved");
    } catch (error) {
      setBeforeStatus(null);
      setApplyError(String(error));
    }
  };

  return (
    <section aria-label={t("translation.generation.title")} data-testid="generation-section" className="@container">
      <div className="grid items-start gap-4 @2xl:grid-cols-[minmax(0,1fr)_minmax(0,1.75fr)]">
        <section aria-label={t("translation.generation.controls")} className="min-w-0 space-y-3">
          <h3>{t("translation.generation.forChapter", { heading })}</h3>
          {generation.error && <p role="alert" className="text-destructive">{generation.error}</p>}

          <div className="flex flex-wrap gap-2">
            <Button type="button" aria-label={t("translation.generation.plan")} disabled={disabled || generation.busy}
              onClick={() => void generation.plan()}>
              {t("translation.generation.plan")}
            </Button>
            <Button type="button" aria-label={t("translation.generation.start")}
              disabled={disabled || running || !generation.preview?.operation}
              onClick={() => void generation.start(generation.preview!.operation!.id)}>
              {t("translation.generation.start")}
            </Button>
            {canResume && <Button type="button" aria-label={t("translation.generation.resume")} disabled={disabled || running}
              onClick={() => void generation.start(view.id)}>
              {t("translation.generation.resume")}
            </Button>}
            {canStop && <Button type="button" variant="outline" aria-label={t("translation.generation.stop")} disabled={stopDisabled ?? disabled}
              onClick={() => void generation.cancel()}>
              {t("translation.generation.stop")}
            </Button>}
            {canRegenerate && <Button type="button" variant="outline" aria-label={t("translation.generation.regenerate")}
              disabled={disabled || running} onClick={() => void generation.regenerate(view.id)}>
              {t("translation.generation.regenerate")}
            </Button>}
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
              <BatchProgress label={t("translation.generation.progressLabel")} completed={view.completed_batches}
                total={view.total_batches} running={view.status === "running" || view.status === "cancel_requested"} />
              <p data-testid="generation-attempt">{t("translation.generation.attemptNumber", { attempt: view.attempt })}</p>
              <details data-testid="batch-details">
                <summary className="cursor-pointer text-xs font-medium text-muted-foreground">
                  {t("translation.generation.batchDetails")}
                </summary>
                <ul aria-label={t("translation.generation.batchList")} className="mt-2 flex flex-wrap gap-2 text-[length:var(--manuscript-font-size,1rem)]">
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

          {applyError && <p role="alert" className="text-destructive">{applyError}</p>}
          {generation.assembled?.complete && (
            <div className="flex flex-wrap items-center gap-3">
              {onUseTranslation && <Button type="button" className="h-auto min-h-9 whitespace-normal text-left"
                disabled={disabled || generation.assembledBusy} onClick={() => void useGenerated()}>
                {hasExistingText
                  ? t("translation.generation.result.replace")
                  : t("translation.generation.result.use")}
              </Button>}
              <Button type="button" variant="outline"
                disabled={disabled || generation.assembledBusy || beforeStatus === "saving"} onClick={() => void setAsBefore()}>
                {t("translation.generation.result.setBefore")}
              </Button>
              {beforeStatus === "saved" && <span role="status" className="text-sm text-primary">{t("translation.generation.result.beforeSaved")}</span>}
              {applied && <span role="status" className="text-sm text-primary">{t("translation.generation.result.applied")}</span>}
            </div>
          )}

          {generation.outcome && (
            <p role="status" data-testid="generation-outcome">
              {t(`translation.generation.state.${generation.outcome.state}`)}
            </p>
          )}
        </section>

        <section aria-label={t("translation.generation.result.title")}
          data-testid={generation.assembled?.complete ? "generated-result" : undefined}
          className="min-w-0 space-y-3 rounded-lg border bg-muted/25 p-3">
          <h4 className="text-sm font-semibold">{t("translation.generation.result.title")}</h4>
          {generation.assembledError && <p role="alert" className="text-destructive">{generation.assembledError}</p>}
          {generation.assembledBusy && view?.status === "completed" && (
            <p role="status" className="text-sm text-muted-foreground">{t("translation.generation.result.loading")}</p>
          )}
          {generation.assembled?.complete && (
            <>
              <p className="text-xs text-muted-foreground">{t("translation.generation.result.explanation")}</p>
              <pre data-testid="generated-text" tabIndex={0}
                className="max-h-[55dvh] overflow-auto whitespace-pre-wrap rounded border bg-background p-3 text-[length:var(--manuscript-font-size,0.875rem)] [overflow-wrap:anywhere] focus-visible:outline-2 focus-visible:outline-ring">
                {generation.assembled.text}
              </pre>
            </>
          )}
          {generation.assembled && !generation.assembled.complete && (
            <p role="status" className="text-sm text-muted-foreground">
              {t("translation.generation.result.incomplete", {
                batches: generation.assembled.missing_batches.map(index => index + 1).join(", "),
              })}
            </p>
          )}
          {!generation.assembled && !generation.assembledBusy && !generation.assembledError && (
            <p className="text-sm text-muted-foreground">{t("translation.generation.result.empty")}</p>
          )}
        </section>
      </div>
    </section>
  );
}
