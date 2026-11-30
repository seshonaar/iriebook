import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../ui/button";
import type { KnowledgeChangeView, KnowledgeDecisionInput } from "../../bindings";
import { useKnowledgeRevision } from "../../hooks/useKnowledgeRevision";

/** Presentation only: the durable proposal, decisions and approval live in shared Rust. */
export function TranslationKnowledgeRevision({
  bookPath,
  libraryPath,
  chapter,
  acceptance,
  active,
  onChanged,
}: {
  bookPath: string;
  libraryPath: string;
  chapter: string;
  acceptance: string | null;
  active: boolean;
  onChanged?: () => void;
}) {
  const { t } = useTranslation();
  const revision = useKnowledgeRevision(bookPath, libraryPath, chapter, active, onChanged);
  const record = revision.view.latest;
  const operation = record
    ? revision.view.operations.find(candidate => candidate.id === record.operation) ?? null
    : revision.view.operations[0] ?? null;
  const [decisions, setDecisions] = useState<Record<string, boolean>>({});

  useEffect(() => {
    setDecisions(Object.fromEntries((record?.decisions ?? []).map(decision => [decision.change, decision.accepted])));
  }, [record?.revision]);

  const running = operation !== null && ["planned", "running", "cancel_requested"].includes(operation.status);
  const allDecided = record?.changes.every(change => decisions[change.id] !== undefined) ?? false;
  const decided = useMemo<KnowledgeDecisionInput[]>(
    () => (record?.changes ?? []).flatMap(change =>
      decisions[change.id] === undefined ? [] : [{ change: change.id, accepted: decisions[change.id] }]),
    [decisions, record?.changes],
  );

  return (
    <section aria-label={t("knowledge.revision.title")} data-testid="knowledge-revision" className="flex flex-col gap-3 rounded border p-3">
      <div>
        <h4>{t("knowledge.revision.title")}</h4>
        <p>{t("knowledge.revision.explanation")}</p>
      </div>
      {revision.error && <p role="alert" className="text-destructive">{revision.error}</p>}
      {!acceptance && <p data-testid="knowledge-revision-no-acceptance">{t("knowledge.revision.noAcceptance")}</p>}
      {acceptance && (
        <p data-testid="knowledge-revision-before" data-available={revision.view.before_available}>
          {revision.view.before_available
            ? t("knowledge.revision.beforeAvailable")
            : t("knowledge.revision.beforeMissing")}
        </p>
      )}
      <div className="flex flex-wrap gap-2">
        <Button type="button" disabled={!acceptance || revision.busy || running}
          onClick={() => acceptance && void revision.start(acceptance)}>
          {operation?.status === "incomplete" ? t("knowledge.revision.resume") : t("knowledge.revision.start")}
        </Button>
        {operation && ["planned", "running", "cancel_requested"].includes(operation.status) && (
          <button type="button" disabled={revision.busy || operation.status === "cancel_requested"}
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
        <p data-testid="knowledge-revision-operation" data-status={operation.status}>
          {t("knowledge.revision.operation", {
            status: t(`knowledge.revision.operationStatus.${operation.status}`),
            completed: operation.completed_batches,
            total: operation.total_batches,
          })}
        </p>
      )}
      {record && (
        <div data-testid="knowledge-revision-record" data-status={record.status}>
          <p>{t("knowledge.revision.status", { status: t(`knowledge.revision.recordStatus.${record.status}`) })}</p>
          <p>{t("knowledge.revision.baseline", { revision: record.baseline_knowledge_revision ?? t("knowledge.entries.none") })}</p>
          {record.changes.length === 0 && <p data-testid="knowledge-revision-empty">{t("knowledge.revision.empty")}</p>}
          <ul className="flex flex-col gap-2">
            {record.changes.map(change => (
              <KnowledgeChangeRow key={change.id} change={change}
                decision={decisions[change.id]}
                busy={revision.busy}
                decide={accepted => setDecisions(previous => ({ ...previous, [change.id]: accepted }))} />
            ))}
          </ul>
          {record.status !== "applied" && record.status !== "no_change" && (
            <div className="mt-2 flex flex-wrap gap-2">
              <Button type="button" data-testid="knowledge-revision-approve"
                disabled={revision.busy || !allDecided}
                onClick={() => operation && void revision.apply(operation.id, decided)}>
                {t("knowledge.revision.approve")}
              </Button>
              {revision.approval?.state === "needs_reconciliation" && (
                <Button type="button" disabled={revision.busy}
                  onClick={() => operation && void revision.reconcile(operation.id)}>
                  {t("knowledge.revision.reconcile")}
                </Button>
              )}
            </div>
          )}
          {!allDecided && record.changes.length > 0 && <p>{t("knowledge.revision.needsDecisions")}</p>}
          {revision.approval && (
            <div role="status" data-testid="knowledge-revision-approval" data-state={revision.approval.state}>
              <p>{t(`knowledge.revision.approvalState.${revision.approval.state}`, {
                changed: revision.approval.changed.join(", "),
                target: revision.approval.conflict_target ?? "",
              })}</p>
              {revision.approval.knowledge_revision && (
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
  decide,
}: {
  change: KnowledgeChangeView;
  decision: boolean | undefined;
  busy: boolean;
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
          onClick={() => decide(true)}>{t("knowledge.revision.accept")}</button>
        <button type="button" disabled={busy} aria-pressed={decision === false}
          onClick={() => decide(false)}>{t("knowledge.revision.reject")}</button>
        {decision !== undefined && (
          <span>{t(decision ? "knowledge.revision.decisionAccepted" : "knowledge.revision.decisionRejected")}</span>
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
