import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../ui/button";
import type { EditorWorkspace, SourceUpdateChangeView } from "../../bindings";
import { useTranslationSourceUpdate } from "../../hooks/useTranslationSourceUpdate";

export interface SourceUpdateNavigationTarget {
  from: number;
  to: number;
  label: string;
}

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
  onNavigate,
}: {
  bookPath: string;
  libraryPath: string;
  workspace: EditorWorkspace;
  active: boolean;
  disabled: boolean;
  stopDisabled?: boolean;
  onWorkspace: (workspace: EditorWorkspace) => void;
  onNavigate: (target: SourceUpdateNavigationTarget, chapterId: string) => void;
}) {
  const { t } = useTranslation();
  const source = useTranslationSourceUpdate(bookPath, active, workspace.revision);
  const [selected, setSelected] = useState<string | null>(null);
  const [activeChange, setActiveChange] = useState<string | null>(null);
  const [rationale, setRationale] = useState("");
  const [applyState, setApplyState] = useState<string | null>(null);
  // A dismissed edit is a local review decision, not a coverage resolution. It is
  // deliberately not persisted: the source change stays unresolved and visible.
  const [dismissed, setDismissed] = useState<string[]>([]);
  const coverage = source.coverage;
  const affected = coverage?.chapters.find(chapter => chapter.affected);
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
  const canResume = view?.can_resume ?? false;
  const canStop = view?.can_stop ?? false;
  const publicationDisabled = disabled || workspace.dirty || workspace.review !== null;
  const selectedHeading = (chapterId: string) => {
    const chapter = workspace.chapters.find(item => item.id === chapterId);
    return chapter?.heading ?? t("editor.kind.chapter");
  };

  useEffect(() => {
    if (!coverage || selected) return;
    const first = coverage.chapters.find(chapter => chapter.affected);
    if (first) setSelected(first.chapter);
  }, [coverage, selected]);

  useEffect(() => {
    if (!active || !selectedChapter) return;
    setActiveChange(null);
    setRationale("");
    setApplyState(null);
    setDismissed([]);
    void source.loadProposal(selectedChapter);
  }, [active, selectedChapter, workspace.revision, source.loadProposal, source.proposalRevision]);

  useEffect(() => {
    if (!source.proposal || source.proposal.chapter !== selectedChapter) return;
    if (activeChange && source.proposal.changes.some(change => change.id === activeChange)) return;
    setActiveChange(source.proposal.changes[0]?.id ?? null);
  }, [activeChange, selectedChapter, source.proposal]);

  const proposal = source.proposal?.chapter === selectedChapter ? source.proposal : null;
  const activeProposalChange = proposal?.changes.find(change => change.id === activeChange) ?? proposal?.changes[0] ?? null;
  const activeIndex = activeProposalChange && proposal ? proposal.changes.findIndex(change => change.id === activeProposalChange.id) : -1;
  const activeDismissed = activeProposalChange ? dismissed.includes(activeProposalChange.id) : false;
  const selectChange = (change: SourceUpdateChangeView | undefined) => {
    if (!change) return;
    setActiveChange(change.id);
    setApplyState(null);
  };
  const showChange = () => {
    const change = activeProposalChange;
    if (selectedChapter && change?.edit?.navigation_start != null && change.edit.navigation_end != null) {
      onNavigate({
        from: change.edit.navigation_start,
        to: change.edit.navigation_end,
        label: t("translation.sourceUpdate.proposal.navigateLabel", {
          kind: t(`translation.sourceUpdate.change.${change.kind}`),
        }),
      }, selectedChapter);
    }
  };

  const retire = async (chapter: string, retired: boolean) => {
    const next = await source.retire({
      edition_id: workspace.edition_id,
      expected_revision: workspace.revision,
      chapter,
      retired,
    });
    if (next) onWorkspace(next);
  };

  const applySelectedEdit = async () => {
    if (!proposal || !activeProposalChange?.edit) return;
    const result = await source.applyEdit(workspace, proposal.operation, activeProposalChange.edit.id);
    if (!result) return;
    setApplyState(result.state);
    if (result.workspace) onWorkspace(result.workspace);
  };

  const resolveSelected = async (kind: "manual" | "no_change_needed") => {
    if (!proposal || !activeProposalChange || !rationale.trim()) return;
    const next = await source.resolveManually({
      edition_id: workspace.edition_id,
      expected_revision: workspace.revision,
      chapter: proposal.chapter,
      change: activeProposalChange.id,
      kind,
      rationale,
    });
    if (next) {
      setRationale("");
      onWorkspace(next);
    }
  };

  const advanceCoverage = async () => {
    if (!proposal) return;
    const next = await source.advance({
      edition_id: workspace.edition_id,
      expected_revision: workspace.revision,
      chapter: proposal.chapter,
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
            const canRetire = chapter.can_retire;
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
                {chapter.affected && (
                   <Button type="button" className="ml-2" disabled={disabled}
                    aria-label={t("translation.sourceUpdate.planFor", { heading })}
                    onClick={() => { setSelected(chapter.chapter); void source.plan(chapter.chapter, libraryPath); }}>
                    {t("translation.sourceUpdate.plan")}
                   </Button>
                )}
                {canRetire && (
                   <Button type="button" variant="destructive" className="ml-2" disabled={publicationDisabled}
                     data-testid={`source-retire-${chapter.chapter}`}
                    aria-label={t("translation.sourceUpdate.retireFor", { heading })}
                    onClick={() => void retire(chapter.chapter, true)}>
                    {t("translation.sourceUpdate.retire")}
                   </Button>
                )}
                {chapter.can_restore && (
                   <Button type="button" className="ml-2" disabled={publicationDisabled}
                     data-testid={`source-restore-${chapter.chapter}`}
                    aria-label={t("translation.sourceUpdate.restoreFor", { heading })}
                    onClick={() => void retire(chapter.chapter, false)}>
                    {t("translation.sourceUpdate.restore")}
                   </Button>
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

          {proposal && (
            <section aria-label={t("translation.sourceUpdate.proposal.title")} data-testid="source-proposal"
              className="flex flex-col gap-2 rounded border p-2">
              <h5>{t("translation.sourceUpdate.proposal.title")}</h5>
              <p>{proposal.provider} · {proposal.model} · {proposal.created_at}</p>
              <p data-testid="proposal-counts">
                {t("translation.sourceUpdate.proposal.counts", {
                  resolved: proposal.resolved_count,
                  unresolved: proposal.unresolved_count,
                  stale: proposal.stale_resolution_count,
                })}
              </p>
              <div className="flex flex-wrap gap-2">
                <button type="button" disabled={disabled || activeIndex <= 0}
                   onClick={() => selectChange(proposal.changes[activeIndex - 1])}>
                  {t("translation.sourceUpdate.proposal.previous")}
                </button>
                <span data-testid="proposal-position">
                  {t("translation.sourceUpdate.proposal.position", {
                    current: activeIndex + 1,
                    total: proposal.changes.length,
                  })}
                </span>
                <button type="button"
                  disabled={disabled || activeIndex < 0 || activeIndex >= proposal.changes.length - 1}
                   onClick={() => selectChange(proposal.changes[activeIndex + 1])}>
                  {t("translation.sourceUpdate.proposal.next")}
                </button>
                <button type="button" disabled={disabled
                  || activeProposalChange?.edit?.navigation_start == null
                  || activeProposalChange.edit.navigation_end == null}
                   onClick={showChange}>
                  {t("translation.sourceUpdate.proposal.show")}
                </button>
              </div>
              <ul aria-label={t("translation.sourceUpdate.proposal.changes")} className="flex flex-col gap-1">
                {proposal.changes.map(change => (
                  <li key={change.id} data-testid={`proposal-change-${change.id}`}
                    data-action={change.edit?.action ?? "none"} data-target-state={change.edit?.target_state ?? "none"}
                    data-resolved={change.resolution !== null}>
                    <button type="button" aria-current={change.id === activeProposalChange?.id ? "true" : undefined}
                       onClick={() => selectChange(change)}>
                      {change.position + 1}. {t(`translation.sourceUpdate.change.${change.kind}`)}
                      {change.edit && ` · ${t(`translation.sourceUpdate.action.${change.edit.action}`)}`}
                      {change.edit && ` · ${t(`translation.sourceUpdate.targetState.${change.edit.target_state}`)}`}
                      {change.resolution && ` · ${t(`translation.sourceUpdate.resolution.${change.resolution}`)}`}
                    </button>
                  </li>
                ))}
              </ul>
              {activeProposalChange && (
                <div data-testid="proposal-change-detail" className="flex flex-col gap-2">
                  <dl className="grid grid-cols-1 gap-1">
                    <dt>{t("translation.sourceUpdate.proposal.sourceBefore")}</dt>
                    <dd><pre className="whitespace-pre-wrap">{activeProposalChange.old_text}</pre></dd>
                    <dt>{t("translation.sourceUpdate.proposal.sourceAfter")}</dt>
                    <dd><pre className="whitespace-pre-wrap">{activeProposalChange.new_text}</pre></dd>
                    {activeProposalChange.edit && <>
                      <dt>{t("translation.sourceUpdate.proposal.action")}</dt>
                      <dd>{t(`translation.sourceUpdate.action.${activeProposalChange.edit.action}`)}</dd>
                      <dt>{t("translation.sourceUpdate.proposal.target")}</dt>
                      <dd><code>{activeProposalChange.edit.target}</code></dd>
                      <dt>{t("translation.sourceUpdate.proposal.replacement")}</dt>
                      <dd>{activeProposalChange.edit.replacement ?? t("translation.sourceUpdate.proposal.noReplacement")}</dd>
                      <dt>{t("translation.sourceUpdate.proposal.rationale")}</dt>
                      <dd>{activeProposalChange.edit.rationale ?? t("translation.sourceUpdate.proposal.noRationale")}</dd>
                      <dt>{t("translation.sourceUpdate.proposal.targetStateTitle")}</dt>
                      <dd>{t(`translation.sourceUpdate.targetState.${activeProposalChange.edit.target_state}`)}</dd>
                    </>}
                  </dl>
                  {activeProposalChange.edit && activeProposalChange.edit.target_state !== "ready" && (
                    <p role="status" data-testid="proposal-target-problem">
                      {t(`translation.sourceUpdate.targetState.${activeProposalChange.edit.target_state}`)}
                    </p>
                  )}
                  {activeProposalChange.edit
                    && activeProposalChange.edit.target_state === "ready"
                    && activeProposalChange.resolution === null
                    && !activeDismissed && (
                     <Button type="button" disabled={publicationDisabled || source.busy} data-testid="proposal-apply"
                      onClick={() => void applySelectedEdit()}>
                      {t("translation.sourceUpdate.proposal.apply")}
                     </Button>
                  )}
                  {activeDismissed && (
                    <p role="status" data-testid="proposal-dismissed">
                      {t("translation.sourceUpdate.proposal.dismissed")}
                    </p>
                  )}
                  {applyState && (
                    <p role="status" data-testid="proposal-apply-state">
                      {t(`translation.sourceUpdate.applyState.${applyState}`)}
                    </p>
                  )}
                  {activeProposalChange.resolution && (
                    <p role="status">
                      {t("translation.sourceUpdate.proposal.resolution", {
                        resolution: t(`translation.sourceUpdate.resolution.${activeProposalChange.resolution}`),
                      })}
                      {!activeProposalChange.resolution_current && ` · ${t("translation.sourceUpdate.proposal.staleResolution")}`}
                    </p>
                  )}
                  <label className="flex flex-col gap-1">
                    {t("translation.sourceUpdate.proposal.manualRationale")}
                    <textarea value={rationale} disabled={disabled} rows={2}
                      onChange={event => setRationale(event.target.value)} />
                  </label>
                  <div className="flex flex-wrap gap-2">
                    <button type="button" disabled={disabled || activeDismissed} data-testid="proposal-reject"
                      onClick={() => {
                        if (!activeProposalChange) return;
                        setDismissed(previous => [...previous, activeProposalChange.id]);
                        setApplyState(null);
                      }}>
                      {t("translation.sourceUpdate.proposal.reject")}
                    </button>
                     <Button type="button" disabled={publicationDisabled || !rationale.trim()} data-testid="proposal-no-change"
                      onClick={() => void resolveSelected("no_change_needed")}>
                      {t("translation.sourceUpdate.proposal.noChange")}
                     </Button>
                     <Button type="button" disabled={publicationDisabled || !rationale.trim()} data-testid="proposal-manual"
                      onClick={() => void resolveSelected("manual")}>
                      {t("translation.sourceUpdate.proposal.manual")}
                     </Button>
                  </div>
                </div>
              )}
              {proposal.can_advance && (
                 <Button type="button" disabled={publicationDisabled || source.busy} data-testid="proposal-advance"
                  onClick={() => void advanceCoverage()}>
                  {t("translation.sourceUpdate.proposal.advance")}
                 </Button>
              )}
            </section>
          )}

          <div className="flex flex-wrap gap-2">
             {selectedCoverage.affected && <Button type="button" aria-label={t("translation.sourceUpdate.plan")}
              disabled={disabled || source.busy}
              onClick={() => void source.plan(selectedChapter, libraryPath)}>
              {t("translation.sourceUpdate.plan")}
             </Button>}
             <Button type="button" aria-label={t("translation.sourceUpdate.start")}
              disabled={disabled || running || !visiblePreview?.operation}
              onClick={() => visiblePreview?.operation && void source.start(visiblePreview.operation.id)}>
              {t("translation.sourceUpdate.start")}
             </Button>
             {canResume && view && <Button type="button" aria-label={t("translation.sourceUpdate.resume")}
              disabled={disabled || running} onClick={() => void source.start(view.id)}>
              {t("translation.sourceUpdate.resume")}
             </Button>}
             {canStop && view && <Button type="button" variant="outline" aria-label={t("translation.sourceUpdate.stop")}
              disabled={stopDisabled ?? disabled} onClick={() => void source.cancel(view.id)}>
              {t("translation.sourceUpdate.stop")}
             </Button>}
          </div>

          {visiblePreview?.state === "no_changes" && <p role="status">{t("translation.sourceUpdate.noChanges")}</p>}
          {visiblePreview?.state === "refused" && (
            <div role="status" aria-label={t("translation.sourceUpdate.refused")}>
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
            <div role="status" data-testid="source-update-outcome">
              <p>{t(`translation.sourceUpdate.state.${visibleOutcome.state}`)}</p>
              {visibleOutcome.reason && <p>{t(`translation.sourceUpdate.reason.${visibleOutcome.reason}`)}</p>}
            </div>
          )}
        </section>
      )}
    </section>
  );
}
