import { useCallback, useEffect, useImperativeHandle, useRef, useState, type Ref } from "react";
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
  onUndo,
  onNextFinding,
  onBubbleShown,
  dismissed,
  onDismiss,
  onRestoreDismissed,
  toolbar,
  previewHost,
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
  /** Called after a correction was saved, with the applied replacement's range in the new text. */
  onApplied?: (findingId: string, target: AssessmentNavigationTarget | null) => void;
  /** Undo the last applied correction through the editor's own history. */
  onUndo?: () => void;
  /** Move to the next finding only when the reviewer asks for it. */
  onNextFinding?: () => void;
  /** The correction bubble changed size or appeared; keep the selected text in view. */
  onBubbleShown?: () => void;
  /** Findings the reviewer skipped. Their rows stay hidden and are not reviewed again. */
  dismissed: ReadonlySet<string>;
  /** Skip a finding without applying its suggestion. */
  onDismiss: (findingId: string) => void;
  /** Bring skipped findings back into the review queue. */
  onRestoreDismissed: () => void;
  toolbar?: { previewHost: HTMLElement; findingId: string };
  /** Mount point for the applied-confirmation card while the correction bubble is closed. */
  previewHost?: HTMLElement;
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
  const [applied, setApplied] = useState<{ findingId: string; textAfter: string } | null>(null);
  // A preview describes one exact text. Once the editor buffer changes, the token must not be
  // offered for apply: the user previews again against what they are now looking at.
  useEffect(() => {
    setPreviews({});
    inFlight.current = null;
  }, [currentText]);
  useEffect(() => {
    setApplied(previous => previous && previous.textAfter !== currentText ? null : previous);
  }, [currentText]);
  useEffect(() => {
    setApplied(null);
  }, [chapterId]);
  useEffect(() => {
    if (!toolbar?.findingId) return;
    setApplied(previous => previous && previous.findingId !== toolbar.findingId ? null : previous);
  }, [toolbar?.findingId]);
  const start = useCallback(() => {
    if (!disabled && !assessment.busy && !running) void assessment.start();
  }, [assessment.start, assessment.busy, disabled, running]);
  useImperativeHandle(ref, () => ({ start }), [start]);

  const textRef = useRef(currentText);
  textRef.current = currentText;
  const previewFinding = async (finding: AssessmentFindingView) => {
    const text = currentText;
    const preview = await assessment.preview(finding.id, report?.operation ?? "");
    // A response for an older buffer must not repopulate a preview the editor already discarded.
    if (preview && textRef.current === text) setPreviews(previous => ({ ...previous, [finding.id]: preview }));
  };

  const applyFinding = async (finding: AssessmentFindingView) => {
    const preview = previews[finding.id];
    if (!preview?.token) return;
    const result = await assessment.apply(finding.id, preview.token, revision);
    if (result?.workspace) {
      const saved = result.workspace.chapters.find(chapter => chapter.id === chapterId);
      onWorkspace(result.workspace, result.state === "refused");
      if (saved) void assessment.reload(saved.text);
      if (result.state === "applied") {
        const start = preview.navigation_start;
        const replacement = preview.replacement;
        const target = saved && start !== null && replacement !== null
          && saved.text.slice(start, start + replacement.length) === replacement
          ? { from: start, to: start + replacement.length, label: finding.target ?? finding.id }
          : null;
        if (saved) setApplied({ findingId: finding.id, textAfter: saved.text });
        onApplied?.(finding.id, target);
      }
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
    ? report?.findings.find(finding => finding.id === toolbar?.findingId && !dismissed.has(finding.id))
    : undefined;
  const inFlight = useRef<string | null>(null);
  // Selecting a finding is the request for its correction: the bubble opens immediately and the
  // opaque apply token arrives on its own. There is no separate preview step in the ribbon.
  useEffect(() => {
    if (!toolbarFinding || toolbarFinding.applicability !== "ready") return;
    if (previews[toolbarFinding.id] || inFlight.current === toolbarFinding.id) return;
    inFlight.current = toolbarFinding.id;
    void previewFinding(toolbarFinding).finally(() => {
      if (inFlight.current === toolbarFinding.id) inFlight.current = null;
    });
  }, [toolbarFinding, previews]);

  // Lay out the bubble first, then keep the selected text in view: the bubble adds height above
  // the editor, which would otherwise push the highlighted line out of the viewport.
  const bubbleToken = toolbar ? previews[toolbar.findingId]?.token : undefined;
  useEffect(() => {
    if (toolbar) onBubbleShown?.();
  }, [toolbar?.findingId, bubbleToken, onBubbleShown]);

  const applyStateLine = (finding: AssessmentFindingView, inBubble: boolean) => {
    const state = applyState(finding);
    if (state.state === "idle") {
      // The list keeps a stable row target even before an attempt; the bubble stays compact.
      return inBubble ? null : (
        <p data-testid={`assessment-finding-${finding.id}-apply-state`} data-apply-state="idle" className="text-sm" />
      );
    }
    return (
      <p role="status" data-testid={inBubble ? "correction-apply-state" : `assessment-finding-${finding.id}-apply-state`}
        data-apply-state={state.state} className="text-sm">
        {state.state === "refused" && state.message
          ? state.message
          : t(`translation.assessment.applyState.${state.state}`)}
      </p>
    );
  };

  const correctionBubble = toolbar && toolbarFinding && createPortal(
    <div data-testid="correction-bubble"
      className="mx-2 mt-2 max-h-[30dvh] overflow-auto rounded-lg border border-border bg-background p-3 text-base leading-relaxed text-foreground shadow-sm">
      <p className="font-medium">{t("editor.overlay.whyFlagged")}</p>
      <p>{toolbarFinding.rationale}</p>
      {toolbarFinding.suggestion && (
        <p className="mt-1"><span className="font-medium">{t("translation.assessment.suggestion")}: </span>{toolbarFinding.suggestion}</p>
      )}
      <div className="mt-2 flex flex-wrap items-center gap-2">
        <Button type="button" size="sm" className="text-sm"
          disabled={disabled || assessment.busy || toolbarFinding.applicability !== "ready"
            || !previews[toolbarFinding.id]?.token}
          onClick={() => void applyFinding(toolbarFinding)}>
          {t("translation.assessment.apply")}
        </Button>
        <Button type="button" size="sm" variant="ghost" className="text-sm" disabled={disabled}
          aria-label={t("translation.assessment.dismissFinding", {
            target: toolbarFinding.target ?? toolbarFinding.id,
          })}
          onClick={() => onDismiss(toolbarFinding.id)}>
          {t("translation.assessment.dismiss")}
        </Button>
        {toolbarFinding.applicability === "ready" && !previews[toolbarFinding.id]?.token && (
          <span role="status" className="text-sm text-muted-foreground">{t("translation.assessment.preparing")}</span>
        )}
        {toolbarFinding.applicability !== "ready" && (
          <span className="text-sm text-muted-foreground">
            {t(`translation.assessment.unavailable.${toolbarFinding.applicability}`)}
          </span>
        )}
        {applyStateLine(toolbarFinding, true)}
        {assessment.error && <p role="alert" className="text-sm text-destructive">{assessment.error}</p>}
      </div>
    </div>, toolbar.previewHost);

  const correction = (finding: AssessmentFindingView) => {
    const preview = previews[finding.id];
    const canPreview = finding.applicability === "ready";
    const canApply = canPreview && preview?.token && preview.report_operation === report?.operation;
    const actionDisabled = disabled || assessment.busy;
    return (
      <div className="flex flex-col items-start gap-2">
        <div className="flex flex-wrap items-center gap-2">
          {canPreview && (
            <Button type="button" size="sm" variant="outline" disabled={actionDisabled}
              onClick={() => void previewFinding(finding)}>
              {t("translation.assessment.preview")}
            </Button>
          )}
          <Button type="button" size="sm" variant="ghost" disabled={disabled}
            aria-label={t("translation.assessment.dismissFinding", {
              target: finding.target ?? finding.id,
            })}
            onClick={() => onDismiss(finding.id)}>
            {t("translation.assessment.dismiss")}
          </Button>
        </div>
        {canApply && (
          <div data-testid={`assessment-preview-${finding.id}`} className="rounded border p-2">
            <p>{t("translation.assessment.previewTitle")}</p>
            <p>{t("translation.assessment.before")}: {preview.before}</p>
            <p>{t("translation.assessment.target")}: {preview.target}</p>
            <p>{t("translation.assessment.replacement")}: {preview.replacement}</p>
            <p>{t("translation.assessment.after")}: {preview.after}</p>
            <Button type="button" size="sm" disabled={actionDisabled}
              onClick={() => void applyFinding(finding)}>
              {t("translation.assessment.apply")}
            </Button>
          </div>
        )}
        {applyStateLine(finding, false)}
      </div>
    );
  };
  const reviewedBatches = report ? report.planned_batches - report.missing_batches.length : 0;
  const visibleFindings = report?.findings.filter(finding => !dismissed.has(finding.id)) ?? [];
  const dismissedHere = report ? report.findings.length - visibleFindings.length : 0;
  const appliedCard = applied && previewHost && !toolbarFinding && createPortal(
    <div data-testid="correction-applied-card"
      className="mx-2 mt-2 rounded-lg border border-border bg-background p-3 text-base leading-relaxed text-foreground shadow-sm">
      <p role="status" data-testid="correction-applied-state" data-apply-state="applied" className="font-medium">
        {t("translation.assessment.applyState.applied")}
      </p>
      <div className="mt-2 flex flex-wrap items-center gap-2">
        <Button type="button" size="sm" variant="outline" className="text-sm" disabled={disabled}
          onClick={() => { setApplied(null); onUndo?.(); }}>
          {t("translation.assessment.undoCorrection")}
        </Button>
        {onNextFinding && visibleFindings.some(finding => finding.id !== applied.findingId) && (
          <Button type="button" size="sm" className="text-sm" disabled={disabled}
            onClick={() => { setApplied(null); onNextFinding(); }}>
            {t("translation.assessment.nextFinding")}
          </Button>
        )}
      </div>
    </div>, previewHost);

  return (
    <section aria-label={t("translation.assessment.title")} data-testid="assessment-section" className="flex flex-col gap-3">
      {correctionBubble}
      {appliedCard}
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
            <span>{t("translation.assessment.findings", { count: visibleFindings.length })}</span>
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
          {dismissedHere > 0 && (
            <p data-testid="assessment-dismissed" className="text-sm text-muted-foreground">
              {t("translation.assessment.dismissed", { count: dismissedHere })}{" "}
              <Button type="button" variant="link" size="sm" className="h-auto p-0"
                onClick={onRestoreDismissed}>
                {t("translation.assessment.restoreDismissed")}
              </Button>
            </p>
          )}
          <ul aria-label={t("translation.assessment.findingsList")} className="flex flex-col gap-2">
            {visibleFindings.map(finding => {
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
