import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { EditorWorkspace } from "../../bindings";
import { useTranslationAssessment } from "../../hooks/useTranslationAssessment";
import type { AssessmentFindingView, AssessmentPreviewView } from "../../bindings";

export interface AssessmentNavigationTarget {
  from: number;
  to: number;
  label: string;
}

/**
 * Assessment presentation for one chapter. The report and finding rows come only from the
 * command result; preview tokens are opaque; apply goes back through the shared editor save path.
 */
export function TranslationAssessmentPanel({
  bookPath,
  libraryPath,
  chapterId,
  currentText,
  revision,
  disabled,
  onNavigate,
  onWorkspace,
}: {
  bookPath: string;
  libraryPath: string;
  chapterId: string;
  currentText: string;
  revision: string;
  disabled: boolean;
  onNavigate: (target: AssessmentNavigationTarget) => void;
  onWorkspace: (workspace: EditorWorkspace, refused: boolean) => void;
}) {
  const { t } = useTranslation();
  const assessment = useTranslationAssessment(bookPath, libraryPath, chapterId, currentText, revision, !disabled);
  const view = assessment.view;
  const latest = view?.operations[0] ?? null;
  const report = view?.report ?? null;
  const running = assessment.running !== null
    || latest?.status === "running"
    || latest?.status === "cancel_requested";
  const [previews, setPreviews] = useState<Record<string, AssessmentPreviewView>>({});

  const previewFinding = async (finding: AssessmentFindingView) => {
    const preview = await assessment.preview(finding.id, report?.operation ?? "");
    if (preview) setPreviews(previous => ({ ...previous, [finding.id]: preview }));
  };

  const applyFinding = async (finding: AssessmentFindingView) => {
    const preview = previews[finding.id];
    if (!preview?.token) return;
    const result = await assessment.apply(finding.id, preview.token, revision);
    if (result?.workspace) {
      const saved = result.workspace.chapters.find(chapter => chapter.id === chapterId);
      onWorkspace(result.workspace, result.state === "refused");
      if (saved) void assessment.reload(saved.text);
    }
    setPreviews(previous => {
      const next = { ...previous };
      delete next[finding.id];
      return next;
    });
  };

  const applyState = (finding: AssessmentFindingView) => assessment.applyStates[finding.id]
    ?? { state: "idle" as const, message: null };

  return (
    <section aria-label={t("translation.assessment.title")} data-testid="assessment-section" className="flex flex-col gap-3">
      <h3>{t("translation.assessment.forChapter")}</h3>
      {assessment.error && <p role="alert" className="text-destructive">{assessment.error}</p>}

      <div className="flex flex-wrap gap-2">
        <button type="button" disabled={disabled || assessment.busy || running}
          onClick={() => void assessment.start()}>
          {t("translation.assessment.start")}
        </button>
        {latest && (latest.status === "running" || latest.status === "cancel_requested" || latest.status === "incomplete" || latest.status === "planned") && (
          <button type="button" disabled={disabled || latest.status === "cancel_requested"}
            onClick={() => void assessment.cancel(latest)}>
            {t("translation.assessment.stop")}
          </button>
        )}
      </div>

      {assessment.startResult && assessment.startResult.state !== "planned" && (
        <div role="status" data-testid="assessment-start-result">
          {assessment.startResult.state === "unaligned" ? (
            <p>{t("translation.assessment.unaligned", {
              source: assessment.startResult.source_passages,
              translation: assessment.startResult.translation_passages,
            })}</p>
          ) : (
            <>
              <p>{assessment.startResult.message}</p>
              {assessment.startResult.reason && (
                <p>{t(`translation.assessment.reason.${assessment.startResult.reason}`)}</p>
              )}
            </>
          )}
        </div>
      )}

      {latest && (
        <section aria-label={t("translation.assessment.status")} data-testid="assessment-status" className="flex flex-col gap-1">
          <p>
            <span data-testid="assessment-status-state">{t(`translation.assessment.state.${latest.status}`)}</span>
            {" · "}
            <span>{t("translation.assessment.progress", { completed: latest.completed_batches, total: latest.total_batches })}</span>
          </p>
          {latest.unknown_batches.length > 0 && (
            <div role="alert" className="flex flex-col gap-2">
              <p>{t("translation.assessment.unknown", { batches: latest.unknown_batches.map(index => index + 1).join(", ") })}</p>
              <button type="button" disabled={disabled}
                onClick={() => void assessment.acknowledge(latest, latest.unknown_batches)}>
                {t("translation.assessment.acknowledge")}
              </button>
            </div>
          )}
        </section>
      )}

      {view?.uninterpretable && (
        <p role="alert" data-testid="assessment-uninterpretable">
          {t(`translation.assessment.uninterpretable.${view.uninterpretable}`)}
        </p>
      )}

      {report && (
        <section aria-label={t("translation.assessment.report")} data-testid="assessment-report"
            data-report-operation={report.operation} className="flex flex-col gap-2">
          <div role="status" className="flex flex-wrap gap-3">
            <span>{t("translation.assessment.coverage")}: {t(`translation.assessment.coverageState.${report.coverage}`)}</span>
            {report.verdict && <span data-testid="assessment-verdict">{t(`translation.assessment.verdict.${report.verdict}`)}</span>}
            <span>{t("translation.assessment.findings", { count: report.findings.length })}</span>
          </div>
          {report.coverage === "partial" && (
            <p data-testid="assessment-partial-coverage">
              {t("translation.assessment.partialCoverage", {
                batches: report.missing_batches.map(index => index + 1).join(", "),
              })}
            </p>
          )}
          {report.stale && (
            <div role="status" data-testid="assessment-outdated" className="rounded border p-2">
              <p>{t("translation.assessment.outdated")}</p>
              <p>{report.changed_facts.map(fact => t(`translation.assessment.changed.${fact}`)).join(", ")}</p>
            </div>
          )}
          {report.findings.length === 0 && <p>{t("translation.assessment.noFindings")}</p>}
          <ul aria-label={t("translation.assessment.findingsList")} className="flex flex-col gap-2">
            {report.findings.map(finding => {
              const state = applyState(finding);
              const preview = previews[finding.id];
              const navigable = finding.applicability === "ready" || finding.applicability === "no-suggestion";
              return (
                <li key={finding.id} data-testid={`assessment-finding-${finding.id}`}
                  data-applicability={finding.applicability} data-apply-state={state.state}>
                  <div className="flex flex-wrap items-baseline gap-2">
                    <strong>{t(`translation.assessment.category.${finding.category}`)}</strong>
                    <span>{t(`translation.assessment.severity.${finding.severity}`)}</span>
                    <span data-testid={`assessment-finding-${finding.id}-anchor`}
                      data-snapshot-id={finding.snapshot_id}
                      data-target={finding.target ?? undefined}
                      data-range-start={finding.range_start ?? undefined}
                      data-range-end={finding.range_end ?? undefined}
                      data-context-matches={finding.context_matches === null ? undefined : String(finding.context_matches)}>
                      {finding.target}
                    </span>
                  </div>
                  <p>{finding.rationale}</p>
                  {finding.suggestion && <p>{t("translation.assessment.suggestion")}: {finding.suggestion}</p>}
                  <div className="flex flex-wrap gap-2">
                    {navigable && finding.navigation_start !== null && finding.navigation_end !== null && (
                      <button type="button" onClick={() => onNavigate({
                        from: finding.navigation_start!,
                        to: finding.navigation_end!,
                        label: finding.target ?? "",
                      })}>
                        {t("translation.assessment.navigate")}
                      </button>
                    )}
                    {finding.applicability === "ready" && (
                      <button type="button" disabled={disabled || assessment.busy}
                        onClick={() => void previewFinding(finding)}>
                        {t("translation.assessment.preview")}
                      </button>
                    )}
                  </div>
                  {preview && preview.token && (
                    <div data-testid={`assessment-preview-${finding.id}`} className="rounded border p-2">
                      <p>{t("translation.assessment.previewTitle")}</p>
                      <p>{t("translation.assessment.before")}: {preview.before}</p>
                      <p>{t("translation.assessment.target")}: {preview.target}</p>
                      <p>{t("translation.assessment.replacement")}: {preview.replacement}</p>
                      <p>{t("translation.assessment.after")}: {preview.after}</p>
                      <button type="button" disabled={disabled || assessment.busy}
                        onClick={() => void applyFinding(finding)}>
                        {t("translation.assessment.apply")}
                      </button>
                    </div>
                  )}
                  <p data-testid={`assessment-finding-${finding.id}-apply-state`} data-apply-state={state.state}>
                    {state.state === "idle"
                      ? ""
                      : state.state === "refused" && state.message
                        ? state.message
                        : t(`translation.assessment.applyState.${state.state}`)}
                  </p>
                </li>
              );
            })}
          </ul>
        </section>
      )}

      {!report && !view?.uninterpretable && (
        <p data-testid="assessment-empty">{t("translation.assessment.noReport")}</p>
      )}
    </section>
  );
}
