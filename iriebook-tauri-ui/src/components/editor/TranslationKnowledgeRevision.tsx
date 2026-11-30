import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../ui/button";
import type { KnowledgeChangeView, KnowledgeDecisionInput } from "../../bindings";
import {
  isKnowledgeRevisionFinished, isKnowledgeRevisionRunning, knowledgeReviewForAcceptance, type useKnowledgeRevision,
} from "../../hooks/useKnowledgeRevision";

/** Presentation only: the durable proposal, decisions and approval live in shared Rust. */
export function TranslationKnowledgeRevision({
  revision,
  chapter,
  acceptance,
  guided = false,
  disabled = false,
}: {
  revision: ReturnType<typeof useKnowledgeRevision>;
  chapter: string;
  acceptance: string | null;
  guided?: boolean;
  disabled?: boolean;
}) {
  const { t } = useTranslation();
  const review = knowledgeReviewForAcceptance(revision.view, chapter, acceptance);
  const currentView = revision.view.chapter === chapter ? revision.view : null;
  const record = guided ? review.record : currentView?.latest ?? null;
  const operation = guided ? review.operation : currentView?.operations.find(candidate =>
    !record || candidate.id === record.operation) ?? null;
  const complete = isKnowledgeRevisionFinished(record);
  const title = t(guided ? "editor.workflow.knowledgeSuggestions" : "knowledge.revision.title");
  const [decisions, setDecisions] = useState<Record<string, boolean>>({});

  useEffect(() => {
    setDecisions(Object.fromEntries((record?.decisions ?? []).map(decision => [decision.change, decision.accepted])));
  }, [record?.revision]);

  const running = isKnowledgeRevisionRunning(operation?.status);
  const controlsDisabled = disabled || revision.busy;
  const applying = record?.status === "applying";
  const canApply = guided ? (record?.can_review && record.changes.length > 0) || applying : !complete;
  const needsReconciliation = revision.approval?.state === "needs_reconciliation";
  const allDecided = record?.changes.every(change => decisions[change.id] !== undefined) ?? false;
  const decided = useMemo<KnowledgeDecisionInput[]>(
    () => (record?.changes ?? []).flatMap(change =>
      decisions[change.id] === undefined ? [] : [{ change: change.id, accepted: decisions[change.id] }]),
    [decisions, record?.changes],
  );

  return (
    <section aria-label={title} data-testid="knowledge-revision" className="flex flex-col gap-3 rounded border p-3">
      <div>
        <h4>{title}</h4>
        <p>{t(guided ? "editor.workflow.knowledgeExplanation" : "knowledge.revision.explanation")}</p>
      </div>
      {revision.error && <p role="alert" className="text-destructive">{revision.error}</p>}
      {!acceptance && <p data-testid="knowledge-revision-no-acceptance">{t("knowledge.revision.noAcceptance")}</p>}
      {acceptance && (
        <p data-testid="knowledge-revision-before" data-available={currentView?.before_available ?? false}>
          {currentView?.before_available
            ? t("knowledge.revision.beforeAvailable")
            : t("knowledge.revision.beforeMissing")}
        </p>
      )}
      <div className="flex flex-wrap gap-2">
        {!guided && <Button type="button" disabled={!acceptance || controlsDisabled || running}
          onClick={() => acceptance && void revision.start(acceptance)}>
          {operation?.status === "incomplete" ? t("knowledge.revision.resume") : t("knowledge.revision.start")}
        </Button>}
        {operation && running && (
          <button type="button" disabled={controlsDisabled || operation.status === "cancel_requested"}
            onClick={() => void revision.cancel(operation)}>
            {t("knowledge.revision.cancel")}
          </button>
        )}
      </div>
      {revision.startView && revision.startView.state !== "planned" && (
        <div role="status" data-testid="knowledge-revision-start-result">
          <p>{t(`knowledge.revision.startState.${revision.startView.state}`, { reason: revision.startView.reason ?? "" })}</p>
          {revision.startView.message && <p>{revision.startView.message}</p>}
        </div>
      )}
      {operation && (
        <p role={running ? "status" : undefined} data-testid="knowledge-revision-operation" data-status={operation.status}>
          {t("knowledge.revision.operation", {
            status: t(`knowledge.revision.operationStatus.${operation.status}`),
            completed: operation.completed_batches,
            total: operation.total_batches,
          })}
        </p>
      )}
      {record && (
        <div data-testid="knowledge-revision-record" data-status={record.status}>
          {!guided && <p>{t("knowledge.revision.status", { status: t(`knowledge.revision.recordStatus.${record.status}`) })}</p>}
          {!guided && <p>{t("knowledge.revision.baseline", { revision: record.baseline_knowledge_revision ?? t("knowledge.entries.none") })}</p>}
          {record.changes.length === 0 && (!guided || record.can_review || complete) && <p data-testid="knowledge-revision-empty">
            {t(guided ? "editor.workflow.noKnowledge" : "knowledge.revision.empty")}
          </p>}
          <ul className="flex flex-col gap-2">
            {record.changes.map(change => (
              <KnowledgeChangeRow key={change.id} change={change}
                decision={decisions[change.id]}
                busy={controlsDisabled || (guided && !record.can_review)}
                guided={guided}
                decide={accepted => setDecisions(previous => ({ ...previous, [change.id]: accepted }))} />
            ))}
          </ul>
          {(canApply || needsReconciliation) && (
            <div className="mt-2 flex flex-wrap gap-2">
              {canApply && <Button type="button" data-testid="knowledge-revision-approve"
                disabled={controlsDisabled || (!applying && !allDecided)}
                onClick={() => operation && void revision.apply(operation.id, decided)}>
                {t(guided
                  ? (applying ? "editor.workflow.finishKnowledge" : "editor.workflow.saveKnowledge")
                  : "knowledge.revision.approve")}
              </Button>}
              {needsReconciliation && (
                <Button type="button" disabled={controlsDisabled}
                  onClick={() => operation && void revision.reconcile(operation.id)}>
                  {t("knowledge.revision.reconcile")}
                </Button>
              )}
            </div>
          )}
          {!allDecided && record.changes.length > 0 && <p>{t(guided ? "editor.workflow.chooseKnowledge" : "knowledge.revision.needsDecisions")}</p>}
          {revision.approval && (
            <div role="status" data-testid="knowledge-revision-approval" data-state={revision.approval.state}>
              <p>{t(`knowledge.revision.approvalState.${revision.approval.state}`, {
                changed: revision.approval.changed.join(", "),
                target: revision.approval.conflict_target ?? "",
              })}</p>
              {!guided && revision.approval.knowledge_revision && (
                <p>{t("knowledge.revision.appliedRevision", { revision: revision.approval.knowledge_revision })}</p>
              )}
            </div>
          )}
        </div>
      )}
    </section>
  );
}

function KnowledgeChangeRow({
  change,
  decision,
  busy,
  guided,
  decide,
}: {
  change: KnowledgeChangeView;
  decision: boolean | undefined;
  busy: boolean;
  guided: boolean;
  decide: (accepted: boolean) => void;
}) {
  const { t } = useTranslation();
  return (
    <li data-testid={`knowledge-change-${change.id}`} data-action={change.action}
      className="flex flex-col gap-2 rounded border p-2">
      <div className="flex flex-wrap items-center gap-2">
        <strong>{t(`knowledge.revision.action.${change.action}`)}</strong>
        {change.category && <span>{t(`knowledge.category.${change.category}`)}</span>}
        <button type="button" disabled={busy} aria-pressed={decision === true}
          onClick={() => decide(true)}>{t(guided ? "editor.workflow.keepKnowledge" : "knowledge.revision.accept")}</button>
        <button type="button" disabled={busy} aria-pressed={decision === false}
          onClick={() => decide(false)}>{t(guided ? "editor.workflow.dismissKnowledge" : "knowledge.revision.reject")}</button>
        {decision !== undefined && (
          <span>{t(guided
            ? (decision ? "editor.workflow.knowledgeKept" : "editor.workflow.knowledgeDismissed")
            : (decision ? "knowledge.revision.decisionAccepted" : "knowledge.revision.decisionRejected"))}</span>
        )}
      </div>
      {change.text && <p className="whitespace-pre-wrap">{change.text}</p>}
      {change.source_term !== null && (
        <p>{t("knowledge.entries.terminology", { source: change.source_term, preferred: change.preferred ?? "" })}</p>
      )}
      <p><span>{t("knowledge.entries.rationale")}: </span>{change.rationale}</p>
      {change.targets.length > 0 && (
        <div>
          <span>{t("knowledge.revision.targets")}: </span>
          <ul>
            {change.targets.map(target => (
              <li key={target.id} data-testid={`knowledge-change-target-${target.id}`}>
                {t(`knowledge.category.${target.category}`)}: {target.text ?? `${target.source_term} → ${target.preferred}`}
              </li>
            ))}
          </ul>
        </div>
      )}
    </li>
  );
}
