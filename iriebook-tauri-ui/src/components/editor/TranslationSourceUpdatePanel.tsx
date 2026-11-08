import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { EditorWorkspace } from "../../bindings";
import { useTranslationSourceUpdate } from "../../hooks/useTranslationSourceUpdate";

/**
 * Edition-level source freshness. It lists the chapters that need a narrow update, offers
 * the explicit operation controls, and keeps retain/retire as separate publication facts.
 * Every durable decision is one shared-Rust call; this component only renders records.
 */
export function TranslationSourceUpdatePanel({
  bookPath,
  libraryPath,
  workspace,
  active,
  disabled,
  stopDisabled,
  onWorkspace,
}: {
  bookPath: string;
  libraryPath: string;
  workspace: EditorWorkspace;
  active: boolean;
  disabled: boolean;
  stopDisabled?: boolean;
  onWorkspace: (workspace: EditorWorkspace) => void;
}) {
  const { t } = useTranslation();
  const source = useTranslationSourceUpdate(bookPath, active);
  const [selected, setSelected] = useState<string | null>(null);
  const coverage = source.coverage;
  const affected = coverage?.chapters.find(chapter => chapter.status === "stale" && !chapter.retained && !chapter.retired);
  const selectedChapter = selected && coverage?.chapters.some(chapter => chapter.chapter === selected)
    ? selected
    : affected?.chapter ?? null;
  const selectedCoverage = coverage?.chapters.find(chapter => chapter.chapter === selectedChapter) ?? null;
  const latest = selectedChapter ? source.latestFor(selectedChapter) : null;
  const view = source.live?.chapter === selectedChapter ? source.live : latest;
  const visiblePreview = source.preview && (!source.preview.operation || source.preview.operation.chapter === selectedChapter)
    ? source.preview
    : null;
  const visibleOutcome = source.outcome && (!source.outcome.operation || source.outcome.operation.chapter === selectedChapter)
    ? source.outcome
    : null;
  const running = view?.status === "running" || source.busy;
  const canResume = view && (view.status === "planned" || view.status === "incomplete") && view.resumable_batches.length > 0;
  const canStop = view && (view.status === "running" || view.status === "planned" || view.status === "incomplete");
  const publicationDisabled = disabled || workspace.dirty || workspace.review !== null;
  const selectedHeading = (chapterId: string) => {
    const chapter = workspace.chapters.find(item => item.id === chapterId);
    return chapter?.heading ?? t("editor.kind.chapter");
  };

  useEffect(() => {
    if (!coverage || selected) return;
    const first = coverage.chapters.find(chapter => chapter.status === "stale" && !chapter.retained && !chapter.retired);
    if (first) setSelected(first.chapter);
  }, [coverage, selected]);

  const retire = async (chapter: string, retired: boolean) => {
    const next = await source.retire({
      edition_id: workspace.edition_id,
      expected_revision: workspace.revision,
      chapter,
      retired,
    });
    if (next) onWorkspace(next);
  };

  return (
    <section aria-label={t("translation.sourceUpdate.title")} data-testid="source-update-section" className="flex flex-col gap-3">
      <h3>{t("translation.sourceUpdate.title")}</h3>
      <p>{t("translation.sourceUpdate.explanation")}</p>
      {source.error && <p role="alert" className="text-destructive">{source.error}</p>}

      {coverage && (
        <dl aria-label={t("translation.sourceUpdate.counts")} data-testid="source-coverage-counts" className="grid grid-cols-2 gap-1 sm:grid-cols-3">
          <dt>{t("translation.sourceUpdate.count.current")}</dt><dd>{coverage.current_count}</dd>
          <dt>{t("translation.sourceUpdate.count.stale")}</dt><dd>{coverage.stale_count}</dd>
          <dt>{t("translation.sourceUpdate.count.unknown")}</dt><dd>{coverage.unknown_count}</dd>
          <dt>{t("translation.sourceUpdate.count.affected")}</dt><dd>{coverage.affected_count}</dd>
          <dt>{t("translation.sourceUpdate.count.retained")}</dt><dd>{coverage.retained_count}</dd>
          <dt>{t("translation.sourceUpdate.count.retired")}</dt><dd>{coverage.retired_count}</dd>
        </dl>
      )}

      {coverage && (
        <ul aria-label={t("translation.sourceUpdate.chapters")} className="flex flex-col gap-1">
          {coverage.chapters.map(chapter => {
            const heading = selectedHeading(chapter.chapter);
            const canRetire = chapter.retained && !chapter.retired;
            return (
              <li key={chapter.chapter} data-testid={`source-coverage-${chapter.chapter}`}
                data-status={chapter.status} data-retained={chapter.retained} data-retired={chapter.retired}
                className="rounded border px-2 py-1">
                <button type="button" aria-current={chapter.chapter === selectedChapter ? "true" : undefined}
                  disabled={disabled} onClick={() => setSelected(chapter.chapter)}>
                  {heading}
                </button>
                {" · "}
                <span>{t(`translation.sourceUpdate.status.${chapter.status}`)}</span>
                {" · "}
                <span>{t("translation.sourceUpdate.unresolved", { count: chapter.unresolved_count })}</span>
                {chapter.retained && <span> · {t("translation.sourceUpdate.retained")}</span>}
                {chapter.retired && <span> · {t("translation.sourceUpdate.retired")}</span>}
                {chapter.status === "stale" && !chapter.retained && !chapter.retired && (
                  <button type="button" className="ml-2" disabled={disabled}
                    aria-label={t("translation.sourceUpdate.planFor", { heading })}
                    onClick={() => { setSelected(chapter.chapter); void source.plan(chapter.chapter, libraryPath); }}>
                    {t("translation.sourceUpdate.plan")}
                  </button>
                )}
                {canRetire && (
                  <button type="button" className="ml-2" disabled={publicationDisabled}
                    data-testid={`source-retire-${chapter.chapter}`}
                    aria-label={t("translation.sourceUpdate.retireFor", { heading })}
                    onClick={() => void retire(chapter.chapter, true)}>
                    {t("translation.sourceUpdate.retire")}
                  </button>
                )}
                {chapter.retired && (
                  <button type="button" className="ml-2" disabled={publicationDisabled}
                    data-testid={`source-restore-${chapter.chapter}`}
                    aria-label={t("translation.sourceUpdate.restoreFor", { heading })}
                    onClick={() => void retire(chapter.chapter, false)}>
                    {t("translation.sourceUpdate.restore")}
                  </button>
                )}
              </li>
            );
          })}
        </ul>
      )}

      {selectedChapter && selectedCoverage && (
        <section aria-label={t("translation.sourceUpdate.updateTitle", { heading: selectedHeading(selectedChapter) })}
          data-testid="source-update-detail" className="flex flex-col gap-2">
          <h4>{t("translation.sourceUpdate.updateTitle", { heading: selectedHeading(selectedChapter) })}</h4>
          {selectedCoverage.changes.length === 0 && <p>{t("translation.sourceUpdate.noChanges")}</p>}
          {selectedCoverage.changes.length > 0 && (
            <ul aria-label={t("translation.sourceUpdate.changes")} className="flex flex-col gap-1">
              {selectedCoverage.changes.map(change => (
                <li key={change.id} data-testid={`source-change-${change.id}`} data-kind={change.kind}
                  data-resolved={change.resolved}>
                  <span>{t(`translation.sourceUpdate.change.${change.kind}`)}</span>
                  {" · "}
                  <span>{change.resolved
                    ? t(`translation.sourceUpdate.resolution.${change.resolution}`)
                    : t("translation.sourceUpdate.resolution.unresolved")}</span>
                </li>
              ))}
            </ul>
          )}

          <div className="flex flex-wrap gap-2">
            <button type="button" aria-label={t("translation.sourceUpdate.plan")}
              disabled={disabled || source.busy}
              onClick={() => void source.plan(selectedChapter, libraryPath)}>
              {t("translation.sourceUpdate.plan")}
            </button>
            <button type="button" aria-label={t("translation.sourceUpdate.start")}
              disabled={disabled || running || !visiblePreview?.operation}
              onClick={() => visiblePreview?.operation && void source.start(visiblePreview.operation.id)}>
              {t("translation.sourceUpdate.start")}
            </button>
            {canResume && <button type="button" aria-label={t("translation.sourceUpdate.resume")}
              disabled={disabled || running} onClick={() => void source.start(view.id)}>
              {t("translation.sourceUpdate.resume")}
            </button>}
            {canStop && <button type="button" aria-label={t("translation.sourceUpdate.stop")}
              disabled={stopDisabled ?? disabled} onClick={() => void source.cancel(view.id)}>
              {t("translation.sourceUpdate.stop")}
            </button>}
          </div>

          {visiblePreview?.state === "no_changes" && <p role="status">{t("translation.sourceUpdate.noChanges")}</p>}
          {visiblePreview?.state === "refused" && (
            <div role="status" aria-label={t("translation.sourceUpdate.refused")}>
              <p>{visiblePreview?.message}</p>
              <p>{t(`translation.sourceUpdate.reason.${visiblePreview?.reason}`)}</p>
            </div>
          )}
          {visiblePreview?.summary && (
            <dl aria-label={t("translation.sourceUpdate.planSummary")} data-testid="source-plan-summary" className="grid grid-cols-2 gap-1">
              <dt>{t("translation.sourceUpdate.changeCount")}</dt><dd>{visiblePreview?.summary?.change_count}</dd>
              <dt>{t("translation.sourceUpdate.batches")}</dt><dd>{visiblePreview?.summary?.batches.length}</dd>
              <dt>{t("translation.sourceUpdate.essentialInput")}</dt><dd>{visiblePreview?.summary?.essential_input_tokens}</dd>
              <dt>{t("translation.sourceUpdate.perChangeContext")}</dt><dd>{visiblePreview?.summary?.per_change_context_tokens}</dd>
            </dl>
          )}

          {view && (
            <section aria-label={t("translation.sourceUpdate.attempt")} className="flex flex-col gap-2">
              <p role="status">
                <span data-testid="source-update-status">{t(`translation.sourceUpdate.state.${view.status}`)}</span>
                {" · "}
                <span data-testid="source-update-progress">
                  {t("translation.sourceUpdate.progress", { completed: view.completed_batches, total: view.total_batches })}
                </span>
              </p>
              <p data-testid="source-update-attempt">{t("translation.sourceUpdate.attemptNumber", { attempt: view.attempt })}</p>
              {view.knowledge && (
                <dl aria-label={t("translation.sourceUpdate.knowledge.title")} data-testid="source-knowledge-disclosure" className="grid grid-cols-2 gap-1">
                  <dt>{t("translation.sourceUpdate.knowledge.reserve")}</dt><dd>{view.knowledge.allowance_tokens}</dd>
                  <dt>{t("translation.sourceUpdate.knowledge.guidanceEntries")}</dt><dd>{view.knowledge.guidance_entries}</dd>
                  <dt>{t("translation.sourceUpdate.knowledge.activeTerminology")}</dt><dd>{view.knowledge.active_terminology}</dd>
                </dl>
              )}
              <ul aria-label={t("translation.sourceUpdate.batchList")} className="flex flex-wrap gap-2">
                {view.batches.map(batch => (
                  <li key={batch.index} data-testid={`source-batch-${batch.index}`} data-batch-state={batch.state}>
                    {batch.index + 1}: {t(`translation.sourceUpdate.batchState.${batch.state}`)}
                  </li>
                ))}
              </ul>
              {view.unknown_batches.length > 0 && (
                <div role="alert" aria-label={t("translation.sourceUpdate.unknown")} className="flex flex-col gap-2">
                  <p>{t("translation.sourceUpdate.unknownExplanation", { batches: view.unknown_batches.map(index => index + 1).join(", ") })}</p>
                  <button type="button" disabled={disabled} onClick={() => void source.acknowledge(view.id, view.unknown_batches)}>
                    {t("translation.sourceUpdate.acknowledge")}
                  </button>
                </div>
              )}
            </section>
          )}

          {visibleOutcome && (
            <p role="status" data-testid="source-update-outcome">
              {t(`translation.sourceUpdate.state.${visibleOutcome.state}`)}
            </p>
          )}
        </section>
      )}
    </section>
  );
}
