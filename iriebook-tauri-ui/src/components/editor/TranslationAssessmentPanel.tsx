import { useCallback, useEffect, useImperativeHandle, useState, type Ref } from "react";
import { createPortal } from "react-dom";
import { Check, Eye } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "../ui/button";
import type { EditorWorkspace } from "../../bindings";
import { useTranslationAssessment } from "../../hooks/useTranslationAssessment";
import type { AssessmentFindingView, AssessmentPreviewView } from "../../bindings";
import type { MarkdownLineTarget } from "./markdownNavigation";
import { BatchProgress } from "./BatchProgress";

export interface AssessmentNavigationTarget {
  from: number;
  to: number;
  label: string;
}

export interface TranslationAssessmentActions {
  start: () => void;
}

/**
 * Assessment presentation for one chapter. The report and finding rows come only from the
 * command result; preview tokens are opaque; apply goes back through the shared editor save path.
 */
export function TranslationAssessmentPanel({
  ref,
  bookPath,
  libraryPath,
  chapterId,
  currentText,
  revision,
  disabled,
  onNavigate,
  onNavigateLine,
  onWorkspace,
  onApplied,
  toolbar,
}: {
  ref?: Ref<TranslationAssessmentActions>;
  bookPath: string;
  libraryPath: string;
  chapterId: string;
  currentText: string;
  revision: string;
  disabled: boolean;
  onNavigate: (target: AssessmentNavigationTarget, findingId: string) => void;
  onNavigateLine: (side: "source" | "translation", target: MarkdownLineTarget) => void;
  onWorkspace: (workspace: EditorWorkspace, refused: boolean) => void;
  /** Called after a correction was saved, so the surface can move to the next finding. */
  onApplied?: (findingId: string) => void;
  toolbar?: { actionsHost: HTMLElement; previewHost: HTMLElement; findingId: string };
}) {
  const { t } = useTranslation();
  const assessment = useTranslationAssessment(bookPath, libraryPath, chapterId, currentText, revision, !disabled);
  const view = assessment.view;
  const latest = assessment.operation;
  const alignment = assessment.startResult?.alignment_location;
  const report = view?.report ?? null;
  const running = assessment.running !== null
    || latest?.status === "running"
    || latest?.status === "cancel_requested";
  const [previews, setPreviews] = useState<Record<string, AssessmentPreviewView>>({});
  // A preview describes one exact text. Once the editor buffer changes, the token must not be
  // offered for apply: the user previews again against what they are now looking at.
  useEffect(() => { setPreviews({}); }, [currentText]);
  const start = useCallback(() => {
    if (!disabled && !assessment.busy && !running) void assessment.start();
  }, [assessment.start, assessment.busy, disabled, running]);
  useImperativeHandle(ref, () => ({ start }), [start]);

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
      if (result.state === "applied") onApplied?.(finding.id);
    }
    setPreviews(previous => {
      const next = { ...previous };
      delete next[finding.id];
      return next;
    });
  };

  const applyState = (finding: AssessmentFindingView) => assessment.applyStates[finding.id]
    ?? { state: "idle" as const, message: null };
  const toolbarFinding = view?.chapter === chapterId
    ? report?.findings.find(finding => finding.id === toolbar?.findingId)
    : undefined;
  const correction = (finding: AssessmentFindingView, ribbon?: NonNullable<typeof toolbar>) => {
    const preview = previews[finding.id];
    const state = applyState(finding);
    const canPreview = finding.applicability === "ready";
    const canApply = canPreview && preview?.token && preview.report_operation === report?.operation;
    const actionDisabled = disabled || assessment.busy;
    const applyLabel = t("translation.assessment.apply");
    const applyButton = canApply && (
      <Button type="button" size={ribbon ? "icon" : "sm"} className={ribbon ? "h-7 w-7" : undefined}
        disabled={actionDisabled} aria-label={ribbon ? applyLabel : undefined}
        title={ribbon ? applyLabel : undefined} onClick={() => void applyFinding(finding)}>
        {ribbon ? <Check aria-hidden="true" /> : applyLabel}
      </Button>
    );
    const previewLabel = t("translation.assessment.preview");
    const previewButton = canPreview && (
      <Button type="button" size={ribbon ? "icon" : "sm"} variant="outline"
        className={ribbon ? "h-7 w-7 shrink-0" : undefined}
        aria-label={ribbon ? previewLabel : undefined} title={ribbon ? previewLabel : undefined}
        disabled={actionDisabled} onClick={() => void previewFinding(finding)}>
        {ribbon ? <Eye aria-hidden="true" /> : previewLabel}
      </Button>
    );
    const details = (
      <>
        {canApply && (
          <div data-testid={ribbon ? "toolbar-assessment-preview" : `assessment-preview-${finding.id}`}
            className={ribbon ? "mx-2 mt-2 max-h-[25dvh] overflow-auto break-words rounded border p-2 text-sm" : "rounded border p-2"}>
            <p>{t("translation.assessment.previewTitle")}</p>
            <p>{t("translation.assessment.before")}: {preview.before}</p>
            <p>{t("translation.assessment.target")}: {preview.target}</p>
            <p>{t("translation.assessment.replacement")}: {preview.replacement}</p>
            <p>{t("translation.assessment.after")}: {preview.after}</p>
            {!ribbon && applyButton}
          </div>
        )}
        <p role={ribbon ? "status" : undefined} data-testid={ribbon ? undefined : `assessment-finding-${finding.id}-apply-state`}
          data-apply-state={state.state} className={ribbon ? "px-2 text-sm empty:hidden" : undefined}>
          {state.state === "idle"
            ? ""
            : state.state === "refused" && state.message
              ? state.message
              : t(`translation.assessment.applyState.${state.state}`)}
        </p>
        {ribbon && assessment.error && <p role="alert" className="px-2 text-sm text-destructive">{assessment.error}</p>}
      </>
    );
    return ribbon ? (
      <>
        {createPortal(<>{previewButton}{applyButton}</>, ribbon.actionsHost)}
        {createPortal(details, ribbon.previewHost)}
      </>
    ) : (
      <div className="flex flex-col items-start gap-2">{previewButton}{details}</div>
    );
  };
  const reviewedBatches = report ? report.planned_batches - report.missing_batches.length : 0;

  return (
    <section aria-label={t("translation.assessment.title")} data-testid="assessment-section" className="flex flex-col gap-3">
      {toolbar && toolbarFinding && correction(toolbarFinding, toolbar)}
      <h3>{t("translation.assessment.forChapter")}</h3>
      {assessment.error && <p role="alert" className="text-destructive">{assessment.error}</p>}

      <div className="flex flex-wrap gap-2">
        <Button type="button" disabled={disabled || assessment.busy || running}
           onClick={start}>
          {t("translation.assessment.start")}
        </Button>
        {latest && (latest.status === "running" || latest.status === "cancel_requested" || latest.status === "incomplete" || latest.status === "planned") && (
          <Button type="button" variant="outline" disabled={disabled || latest.status === "cancel_requested"}
            onClick={() => void assessment.cancel(latest)}>
            {t("translation.assessment.stop")}
          </Button>
        )}
      </div>

      {assessment.startResult && assessment.startResult.state !== "planned" && (
        <div role="status" data-testid="assessment-start-result">
          {assessment.startResult.state === "unaligned" ? (
            <>
              <p>{t("translation.assessment.unaligned", {
                source: assessment.startResult.source_passages,
                translation: assessment.startResult.translation_passages,
              })}</p>
              {alignment && (
                <div className="mt-2 space-y-2">
                  <p>{t("translation.assessment.alignmentLocation", {
                    source: alignment.source_line,
                    translation: alignment.translation_line,
                  })}</p>
                  <div className="flex flex-wrap gap-2">
                    <Button type="button" variant="outline" size="sm" disabled={disabled}
                      onClick={() => onNavigateLine("translation", {
                        line: alignment.translation_line,
                        label: t("translation.assessment.goToAlignmentDifference"),
                      })}>
                      {t("translation.assessment.goToAlignmentDifference")}
                    </Button>
                    <Button type="button" variant="ghost" size="sm" disabled={disabled}
                      onClick={() => onNavigateLine("source", {
                        line: alignment.source_line,
                        label: t("translation.assessment.goToAlignmentSource"),
                      })}>
                      {t("translation.assessment.goToAlignmentSource")}
                    </Button>
                  </div>
                </div>
              )}
            </>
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
          <p role="status">
            <span data-testid="assessment-status-state">{t(`translation.assessment.state.${latest.status}`)}</span>
            {" · "}
            <span>{t("translation.assessment.progress", { completed: latest.completed_batches, total: latest.total_batches })}</span>
          </p>
          <BatchProgress label={t("translation.assessment.progressLabel")} completed={latest.completed_batches}
            total={latest.total_batches} running={running} />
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
            <div data-testid="assessment-partial-coverage">
              <p>{t("translation.assessment.reviewedBatches", {
                reviewed: reviewedBatches, total: report.planned_batches,
              })}</p>
              <p>{t("translation.assessment.partialCoverage", {
                batches: report.missing_batches.map(index => index + 1).join(", "),
              })}</p>
              {report.rejected_finding_count > 0 && <p>{t("translation.assessment.rejectedFindings", {
                count: report.rejected_finding_count,
              })}</p>}
              {report.output_limited_batches.length > 0 && (
                <p>{t("translation.assessment.outputLimited", {
                  batches: report.output_limited_batches.map(index => index + 1).join(", "),
                })}</p>
              )}
            </div>
          )}
          {report.stale && (
            <div role="status" data-testid="assessment-outdated" className="rounded border p-2">
              <p>{t("translation.assessment.outdated")}</p>
              <p>{report.changed_facts.map(fact => t(`translation.assessment.changed.${fact}`)).join(", ")}</p>
            </div>
          )}
          {report.findings.length === 0 && <p>{t(report.coverage === "complete"
            ? "translation.assessment.noFindings"
            : "translation.assessment.noVerifiedFindings")}</p>}
          <ul aria-label={t("translation.assessment.findingsList")} className="flex flex-col gap-2">
            {report.findings.map(finding => {
              const state = applyState(finding);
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
                      }, finding.id)}>
                        {t("translation.assessment.navigate")}
                      </button>
                    )}
                  </div>
                  {correction(finding)}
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
