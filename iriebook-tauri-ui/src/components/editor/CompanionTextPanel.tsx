import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../ui/button";
import type { TFunction } from "i18next";
import type {
  CompanionFailureCodeView,
  CompanionProposalCardView,
  CompanionTargetReadingView,
  CompanionTargetView,
  CompanionTextView,
} from "../../bindings";
import { useCompanionText } from "../../hooks/useCompanionText";

function failureText(t: TFunction, code: CompanionFailureCodeView) {
  return t(`translation.companion.failure.${code}`, {
    defaultValue: t("translation.companion.failure.unknown"),
  });
}

function readingText(t: TFunction, reading: CompanionTargetReadingView): string {
  switch (reading.state.state) {
    case "present":
      return reading.state.text ?? t("translation.companion.targetNotText");
    case "missing_blurb":
      return t("translation.companion.missingBlurb");
    case "unavailable":
      return failureText(t, reading.state.code);
    default:
      return t("translation.companion.targetUnavailable");
  }
}

function targetLabel(t: TFunction, target: CompanionTargetView): string {
  return t(`translation.companion.target.${target}`);
}

function cardState(proposal: CompanionProposalCardView): string {
  if (!proposal.source_identity_matches) return "identity_mismatch";
  if (!proposal.available) return "unavailable";
  if (proposal.applied) return proposal.target_stale ? "applied_edited" : "applied";
  if (proposal.source_stale) return "stale_source";
  if (proposal.target_stale && proposal.target_equals_suggestion) return "recovery";
  if (proposal.target_stale) return "stale_target";
  return "pending";
}

export function CompanionTextPanel({
  bookPath,
  libraryPath,
  active,
  disabled,
}: {
  bookPath: string;
  libraryPath: string;
  active: boolean;
  disabled: boolean;
}) {
  const { t } = useTranslation();
  const companion = useCompanionText(bookPath, libraryPath, active);
  const [overwrite, setOverwrite] = useState<CompanionProposalCardView | null>(null);
  const view = companion.view;
  const ownerReady = view?.owner.state === "ready";
  const translatorReady = view?.translator.state.state === "ready";
  const canGenerate = !!view && ownerReady && translatorReady && !disabled && !companion.busy;
  const visible = (view?.proposals ?? []).filter(proposal => !companion.dismissed.has(proposal.key));

  useEffect(() => {
    setOverwrite(null);
  }, [view?.revision]);

  const applyNormal = (proposal: CompanionProposalCardView) => {
    void companion.apply({
      proposal_id: proposal.id,
      intent: "normal",
      confirmed_target: null,
    });
  };

  const recover = (proposal: CompanionProposalCardView) => {
    void companion.apply({
      proposal_id: proposal.id,
      intent: "recover_lost_append",
      confirmed_target: null,
    });
  };

  const confirmOverwrite = () => {
    if (!overwrite?.current_target) return;
    void companion.apply({
      proposal_id: overwrite.id,
      intent: "overwrite_target",
      confirmed_target: overwrite.current_target,
    });
    setOverwrite(null);
  };

  const currentText = (target: CompanionTargetView): string => {
    if (!view) return "";
    return readingText(t, target === "title" ? view.title : view.blurb);
  };

  return (
    <section aria-label={t("translation.companion.title")} data-testid="companion-panel" className="flex flex-col gap-3 rounded border p-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3>{t("translation.companion.title")}</h3>
          <p>{t("translation.companion.description")}</p>
        </div>
        <button type="button" disabled={disabled || companion.busy} onClick={() => void companion.load()}>
          {t("translation.companion.refresh")}
        </button>
      </div>

      {companion.error && <p role="alert" className="text-destructive">{companion.error}</p>}
      {companion.failure && (
        <p role="alert" data-testid="companion-failure">
          {failureText(t, companion.failure.code)}
          {companion.failure.target && ` — ${targetLabel(t, companion.failure.target)}`}
        </p>
      )}
      {companion.busy && <p role="status">{t("translation.companion.busy")}</p>}

      {!view && !companion.busy && <p>{t("translation.companion.loading")}</p>}

      {view && (
        <>
          {view.owner.state === "unavailable" && (
            <p role="status" data-testid="companion-owner-unavailable">
              {failureText(t, view.owner.code)}
            </p>
          )}

          <p>{t("translation.companion.translator.label")}: {translatorText(t, view)}</p>

          <div className="grid gap-3 md:grid-cols-2">
            <CompanionReading label={t("translation.companion.currentTitle")} testId="companion-current-title" target="title" view={view} text={currentText("title")} />
            <CompanionReading label={t("translation.companion.currentBlurb")} testId="companion-current-blurb" target="blurb" view={view} text={currentText("blurb")} />
          </div>

          <div className="flex flex-wrap gap-2">
             <Button type="button" data-testid="companion-generate-title" disabled={!canGenerate || !targetReadable(view.title)}
              onClick={() => void companion.generate("title")}>
              {t("translation.companion.suggestTitle")}
             </Button>
             <Button type="button" data-testid="companion-generate-blurb" disabled={!canGenerate || !targetReadable(view.blurb)}
              onClick={() => void companion.generate("blurb")}>
              {t("translation.companion.suggestBlurb")}
             </Button>
          </div>

          {view.store_issue && (
            <p role="status" data-testid="companion-store-issue">{failureText(t, view.store_issue)}</p>
          )}

          <section aria-label={t("translation.companion.suggestions")} className="flex flex-col gap-2">
            <h4>{t("translation.companion.suggestions")}</h4>
            {visible.length === 0 && <p>{t("translation.companion.noSuggestions")}</p>}
            {visible.map(proposal => (
              <article key={proposal.key} data-testid={`companion-proposal-${proposal.id}`}
                data-target={proposal.target} data-state={cardState(proposal)}
                className="flex flex-col gap-2 rounded border p-2">
                <div className="flex flex-wrap items-center gap-2">
                  <strong>{targetLabel(t, proposal.target)}</strong>
                  <span>{t("translation.companion.provenance", { provider: proposal.provider, model: proposal.model })}</span>
                  {proposal.applied && <span data-testid="companion-applied">{t("translation.companion.applied")}</span>}
                  {!proposal.source_identity_matches && <span>{t("translation.companion.sourceIdentityMismatch")}</span>}
                  {proposal.available && proposal.source_stale && <span>{t("translation.companion.staleSource")}</span>}
                  {proposal.available && proposal.target_stale && !proposal.applied && <span>{t("translation.companion.staleTarget")}</span>}
                </div>
                <pre className="whitespace-pre-wrap">{proposal.proposed_text}</pre>

                {proposal.applied && proposal.target_stale && <p>{t("translation.companion.appliedEdited")}</p>}
                {proposal.applied && !proposal.target_stale && <p>{t("translation.companion.appliedNoReapply")}</p>}

                <div className="flex flex-wrap gap-2">
                  {proposal.available && !proposal.applied && !proposal.source_stale && !proposal.target_stale && proposal.target_is_utf8 && (
                     <Button type="button" disabled={disabled || companion.busy}
                       data-testid={`companion-apply-${proposal.id}`} onClick={() => applyNormal(proposal)}>
                       {t("translation.companion.apply")}
                     </Button>
                  )}
                  {proposal.available && !proposal.applied && !proposal.source_stale && proposal.target_stale && proposal.target_equals_suggestion && (
                     <Button type="button" disabled={disabled || companion.busy}
                       data-testid={`companion-recover-${proposal.id}`} onClick={() => recover(proposal)}>
                       {t("translation.companion.recover")}
                     </Button>
                  )}
                  {proposal.available && !proposal.applied && !proposal.source_stale && proposal.target_stale && !proposal.target_equals_suggestion && proposal.target_is_utf8 && proposal.current_target && (
                    <button type="button" disabled={disabled || companion.busy}
                      data-testid={`companion-overwrite-${proposal.id}`} onClick={() => setOverwrite(proposal)}>
                      {t("translation.companion.replace")}
                    </button>
                  )}
                  {proposal.available && !proposal.target_is_utf8 && <p>{t("translation.companion.targetNotText")}</p>}
                  {!proposal.source_identity_matches && <p>{t("translation.companion.newProposalForSource")}</p>}
                  {proposal.available && proposal.source_stale && <p>{t("translation.companion.newProposalForSource")}</p>}
                  <button type="button" disabled={disabled || companion.busy}
                    data-testid={`companion-dismiss-${proposal.id}`} onClick={() => void companion.dismiss(proposal)}>
                    {t("translation.companion.dismiss")}
                  </button>
                </div>

                {overwrite?.key === proposal.key && (
                  <div role="dialog" aria-label={t("translation.companion.overwriteTitle")} data-testid="companion-overwrite-dialog" className="rounded border p-2">
                    <p>{t("translation.companion.overwriteExplanation")}</p>
                    <p>{t("translation.companion.overwriteCurrent")}</p>
                    <pre className="whitespace-pre-wrap">{currentText(proposal.target)}</pre>
                    <p>{t("translation.companion.overwriteSuggestion")}</p>
                    <pre className="whitespace-pre-wrap">{proposal.proposed_text}</pre>
                    <div className="flex gap-2">
                       <Button type="button" variant="destructive" disabled={disabled || companion.busy} onClick={confirmOverwrite}>
                         {t("translation.companion.confirmReplace")}
                       </Button>
                      <button type="button" disabled={companion.busy} onClick={() => setOverwrite(null)}>
                        {t("translation.companion.cancel")}
                      </button>
                    </div>
                  </div>
                )}
              </article>
            ))}
          </section>
          <p>{t("translation.companion.dismissNote")}</p>
        </>
      )}
    </section>
  );
}

function translatorText(t: TFunction, view: CompanionTextView): string {
  switch (view.translator.state.state) {
    case "ready":
      return t("translation.companion.translator.ready", {
        name: view.translator.state.name,
        model: view.translator.state.model,
      });
    case "missing":
      return t("translation.companion.translator.missing");
    case "unavailable":
      return t("translation.companion.translator.unavailable");
    default:
      return t("translation.companion.translator.unavailable");
  }
}

function targetReadable(reading: CompanionTargetReadingView): boolean {
  return reading.state.state === "present" || reading.state.state === "missing_blurb";
}

function CompanionReading({
  label,
  testId,
  target,
  view,
  text,
}: {
  label: string;
  testId: string;
  target: CompanionTargetView;
  view: CompanionTextView;
  text: string;
}) {
  const { t } = useTranslation();
  const reading = target === "title" ? view.title : view.blurb;
  return (
    <div data-testid={testId} data-target={target} data-state={reading.state.state}>
      <strong>{label}</strong>
      <pre className="whitespace-pre-wrap">{text}</pre>
      {reading.state.state === "unavailable" && reading.state.code === "metadata_title_missing" && (
        <p>{t("translation.companion.addTitleFirst")}</p>
      )}
      {reading.state.state === "missing_blurb" && <p>{t("translation.companion.firstBlurb")}</p>}
    </div>
  );
}
