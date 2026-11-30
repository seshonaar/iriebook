import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import type {
  PublicationAttemptView,
  PublicationContextView,
  PublicationFailureView,
  PublicationRunView,
  ReadinessFactView,
  ReadinessUnavailableReasonView,
  SeriesDisclosureView,
} from "../../bindings";
import { usePublication } from "../../hooks/usePublication";

function failureText(t: TFunction, failure: PublicationFailureView | null): string {
  if (!failure) return "";
  const code = failure.code.code;
  const base = t(`translation.publication.failure.${code}`, {
    defaultValue: t("translation.publication.failure.unknown"),
  });
  return failure.message ? `${base} (${failure.message})` : base;
}

function readinessFactText(t: TFunction, fact: ReadinessFactView): string {
  return t(`translation.publication.fact.${fact}`);
}

function limitationText(t: TFunction): string {
  return t("translation.publication.limitation.readiness_excludes_markdown_structure");
}

function reasonText(t: TFunction, reason: ReadinessUnavailableReasonView): string {
  switch (reason.reason) {
    case "context_mismatch":
      return t("translation.publication.reason.context_mismatch");
    case "missing_manuscript":
      return t("translation.publication.reason.missing_manuscript", {
        manuscript: reason.manuscript,
      });
    case "missing_chapter_snapshot":
      return t("translation.publication.reason.missing_chapter_snapshot", {
        chapter: reason.chapter,
        snapshot: reason.snapshot,
      });
    case "missing_coverage":
      return t("translation.publication.reason.missing_coverage", {
        chapter: reason.chapter,
      });
    case "extra_coverage":
      return t("translation.publication.reason.extra_coverage", {
        chapter: reason.chapter,
      });
    case "duplicate_coverage":
      return t("translation.publication.reason.duplicate_coverage", {
        chapter: reason.chapter,
      });
    case "missing_snapshot":
      return t("translation.publication.reason.missing_snapshot", {
        snapshot: reason.snapshot,
      });
    case "evidence":
      return t("translation.publication.reason.evidence", { message: reason.message });
    default:
      return t("translation.publication.reason.unknown");
  }
}

function attemptStateText(t: TFunction, attempt: PublicationAttemptView): string {
  if (attempt.state.state === "failed") {
    return t(`translation.publication.attempt.state.failed.${attempt.state.reason}`);
  }
  return t(`translation.publication.attempt.state.${attempt.state.state}`);
}

function confirmationStatusText(t: TFunction, attempt: PublicationAttemptView): string {
  const status = attempt.confirmation_status;
  if (status.status === "stale") {
    return t("translation.publication.confirmation.stale", {
      confirmed: status.confirmed,
      current: status.current,
    });
  }
  if (status.status === "wrong_attempt") {
    return t("translation.publication.confirmation.wrong_attempt", {
      confirmed: status.confirmed,
      attempt: status.attempt,
    });
  }
  return t(`translation.publication.confirmation.${status.status}`);
}

function requestedFormats(
  t: TFunction,
  context: PublicationContextView | null | undefined,
): string {
  if (!context || context.state !== "ready") return "";
  const formats = [
    context.options.epub && "EPUB",
    context.options.pdf && "PDF",
    context.options.azw3 && "AZW3",
  ].filter(Boolean);
  return formats.length > 0
    ? formats.join(" · ")
    : t("translation.publication.noFormatsSelected");
}

function seriesText(t: TFunction, series: SeriesDisclosureView): string[] {
  const lines = [t(`translation.publication.series.status.${series.status.status}`, {
    language:
      series.status.status === "missing_equivalent" ? series.status.target_language : undefined,
  })];
  if (series.selected.length > 0) {
    lines.push(
      t("translation.publication.series.selected", {
        count: series.selected.length,
      }),
    );
  }
  for (const fact of series.facts) {
    if (fact.fact === "unregistered_candidates_skipped") {
      lines.push(
        t("translation.publication.series.unregisteredSkipped", { count: fact.count }),
      );
    }
  }
  if (series.issues.length > 0) {
    lines.push(
      t("translation.publication.series.issues", { count: series.issues.length }),
    );
  }
  return lines;
}

function runText(t: TFunction, run: PublicationRunView, preview: boolean): string[] {
  const lines: string[] = [];
  lines.push(
    preview
      ? t("translation.publication.run.preview")
      : run.terminal
        ? t("translation.publication.run.succeeded")
        : t("translation.publication.run.failed"),
  );
  if (run.complete && !run.terminal) {
    lines.push(t("translation.publication.run.notSettled"));
  }
  if (run.failure) {
    lines.push(t(`translation.publication.run.failure.${run.failure}`));
  }
  if (run.validation_error) {
    lines.push(
      t("translation.publication.run.structuralFailure", {
        error: run.validation_error,
        limitation: limitationText(t),
      }),
    );
  }
  if (run.missing.length > 0) {
    lines.push(
      t("translation.publication.run.missing", { formats: run.missing.join(", ") }),
    );
  }
  if (run.unexpected.length > 0) {
    lines.push(
      t("translation.publication.run.unexpected", {
        formats: run.unexpected.join(", "),
      }),
    );
  }
  if (run.series) lines.push(...seriesText(t, run.series));
  return lines;
}

export function PublicationPanel({
  bookPath,
  libraryPath,
  active,
  disabled,
  dirty,
  revision,
}: {
  bookPath: string;
  libraryPath: string;
  active: boolean;
  disabled: boolean;
  dirty: boolean;
  revision: string;
}) {
  const { t } = useTranslation();
  const publication = usePublication(bookPath, libraryPath, active, revision);
  const [unavailableDialog, setUnavailableDialog] = useState(false);
  const view = publication.view;
  const busy = publication.busy;
  const commandLocked = disabled || busy;
  const newWorkLocked = commandLocked || dirty;
  const context = view?.context;
  const readiness = view?.readiness;
  const ready = readiness?.state === "ready" ? readiness : null;
  const activeAttempt = view?.active_attempt ?? null;
  const prepared = publication.prepared;
  const failure = publication.failure;

  useEffect(() => {
    if (
      failure?.code.code === "readiness_unavailable_acknowledgement_required"
    ) {
      setUnavailableDialog(true);
    }
  }, [failure]);

  const contextUnavailable = context?.state === "unavailable";
  const noFormats =
    context?.state === "ready" &&
    !context.options.epub &&
    !context.options.pdf &&
    !context.options.azw3;
  const publishedCount = ready?.published_chapter_count ?? 0;
  const emptyWording =
    ready?.empty_publication_content === true
      ? publishedCount === 0
        ? t("translation.publication.empty.nothingPublished")
        : t("translation.publication.empty.manuscriptEmpty")
      : null;
  const unknownCoverage =
    ready?.facts.includes("unknown_source_coverage") ||
    ready?.chapters.some(chapter => chapter.source_status === "unknown");
  const attemptRunning = activeAttempt?.state.state === "running";
  const storeUnavailable = view?.attempt_store_issue !== null && view?.attempt_store_issue !== undefined;
  const activeRefusal =
    activeAttempt !== null &&
    activeAttempt.state.state !== "succeeded" &&
    activeAttempt.state.state !== "abandoned";

  const publish = () => {
    void publication.start({
      fingerprint: null,
      acknowledge_readiness_unavailable: false,
    });
  };

  const acknowledgeUnavailable = () => {
    setUnavailableDialog(false);
    void publication.start({
      fingerprint: null,
      acknowledge_readiness_unavailable: true,
    });
  };

  const confirmPrepared = () => {
    if (!prepared) return;
    void publication.confirm({
      fingerprint: prepared.readiness_fingerprint,
      acknowledge_readiness_unavailable: prepared.readiness_unavailable !== null,
    });
  };

  const cancelPrepared = () => {
    if (prepared) {
      void publication.abandon(prepared.id);
    } else {
      publication.clearFailure();
    }
    setUnavailableDialog(false);
  };

  const preview = () => {
    void publication.previewRun();
  };

  return (
    <section
      aria-label={t("translation.publication.title")}
      data-testid="publication-panel"
      className="flex flex-col gap-3 rounded border p-3"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3>{t("translation.publication.title")}</h3>
          <p>{t("translation.publication.description")}</p>
        </div>
        <button type="button" disabled={commandLocked} onClick={() => void publication.load()}>
          {t("translation.publication.refresh")}
        </button>
      </div>

      {publication.error && <p role="alert" className="text-destructive">{publication.error}</p>}
      {failure && (
        <p role="alert" data-testid="publication-failure">
          {failureText(t, failure)}
        </p>
      )}
      {view?.attempt_store_issue && (
        <p role="status" data-testid="publication-store-issue">
          {failureText(t, view.attempt_store_issue)}
        </p>
      )}
      {busy && <p role="status">{t("translation.publication.busy")}</p>}
      {dirty && (
        <p role="status" data-testid="publication-dirty">
          {t("translation.publication.dirty")}
        </p>
      )}

      {!view && !busy && <p>{t("translation.publication.loading")}</p>}

      {context && context.state === "unavailable" && (
        <section data-testid="publication-context-unavailable">
          <h4>{t("translation.publication.contextUnavailable.title")}</h4>
          <p>{failureText(t, { code: context.code, message: context.message })}</p>
        </section>
      )}

      {context && context.state === "ready" && (
        <>
          <p data-testid="publication-context">
            {context.title} · {context.language.language} ·{" "}
            {t(`translation.publication.language.support.${context.language.support}`)} ·{" "}
            {t(`translation.publication.language.selection.${context.language.selection}`)}
          </p>
          <p data-testid="publication-requested">
            {t("translation.publication.requestedFormats")}: {requestedFormats(t, context)}
          </p>
          {context.language.mismatch && (
            <p data-testid="publication-language-mismatch">
              {t("translation.publication.language.mismatch", {
                edition: context.language.mismatch.edition_target,
                metadata: context.language.mismatch.metadata_language,
              })}
            </p>
          )}
          {context.language.invalid_metadata_language && (
            <p data-testid="publication-language-invalid">
              {t("translation.publication.language.invalid", {
                language: context.language.invalid_metadata_language,
              })}
            </p>
          )}
        </>
      )}

      {readiness?.state === "unavailable" && (
        <section data-testid="publication-readiness-unavailable">
          <h4>{t("translation.publication.readinessUnavailable.title")}</h4>
          <p>{reasonText(t, readiness.reason)}</p>
          <p>{t("translation.publication.readinessUnavailable.explanation")}</p>
        </section>
      )}

      {ready && (
        <section data-testid="publication-readiness-ready" className="flex flex-col gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <strong>{t("translation.publication.readiness")}</strong>
            <span data-testid="publication-fingerprint" className="font-mono text-xs">
              {ready.fingerprint}
            </span>
            {ready.confirmation_required && (
              <span data-testid="publication-confirmation-required">
                {t("translation.publication.confirmation.required")}
              </span>
            )}
          </div>
          {emptyWording && <p data-testid="publication-empty">{emptyWording}</p>}
          {unknownCoverage && (
            <p data-testid="publication-unknown-coverage">
              {t("translation.publication.unknownCoverage")}
            </p>
          )}
          <ul data-testid="publication-facts">
            {ready.facts.map(fact => (
              <li key={fact}>{readinessFactText(t, fact)}</li>
            ))}
          </ul>
          {ready.chapters.length > 0 && (
            <ul data-testid="publication-chapters">
              {ready.chapters.map(chapter => (
                <li key={chapter.chapter}>
                  <code>{chapter.chapter}</code>:{" "}
                  {chapter.published
                    ? t("translation.publication.chapter.published")
                    : t("translation.publication.chapter.excluded")}
                  {chapter.acceptance &&
                    ` · ${t(`translation.publication.chapter.acceptance.${chapter.acceptance}`)}`}
                  {chapter.source_status &&
                    ` · ${t(`translation.publication.chapter.coverage.${chapter.source_status}`)}`}
                  {chapter.facts.length > 0 &&
                    ` · ${chapter.facts.map(fact => readinessFactText(t, fact)).join(", ")}`}
                </li>
              ))}
            </ul>
          )}
          {ready.assessment && (
            <p data-testid="publication-assessment">
              {t("translation.publication.assessment", {
                verdict: ready.assessment.verdict ?? t("translation.publication.assessmentNone"),
                stale: ready.assessment.stale
                  ? t("translation.publication.assessmentStale")
                  : "",
              })}
            </p>
          )}
          <p data-testid="publication-limitations">
            {ready.limitations.includes("readiness_excludes_markdown_structure")
              ? limitationText(t)
              : t("translation.publication.limitation.unknown")}
          </p>
        </section>
      )}

      {activeAttempt && (
        <section data-testid="publication-active-attempt" className="flex flex-col gap-2 rounded border p-2">
          <h4>{t("translation.publication.attempt.title")}</h4>
          <p data-testid="publication-attempt-id">
            {t("translation.publication.attempt.id", { id: activeAttempt.id })}
          </p>
          <p>{attemptStateText(t, activeAttempt)}</p>
          <p>{confirmationStatusText(t, activeAttempt)}</p>
          {activeAttempt.readiness_unavailable && (
            <p>{reasonText(t, activeAttempt.readiness_unavailable)}</p>
          )}
          {!prepared &&
            activeAttempt.state.state !== "succeeded" &&
            activeAttempt.state.state !== "abandoned" && (
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  disabled={commandLocked}
                  data-testid="publication-resume"
                  onClick={() => void publication.resume(activeAttempt.id)}
                >
                  {t("translation.publication.attempt.resume")}
                </button>
                <button
                  type="button"
                  disabled={commandLocked}
                  data-testid="publication-abandon"
                  onClick={() => void publication.abandon(activeAttempt.id)}
                >
                  {t("translation.publication.attempt.abandon")}
                </button>
              </div>
            )}
        </section>
      )}

      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          disabled={
            newWorkLocked ||
            !context ||
            noFormats ||
            contextUnavailable ||
            storeUnavailable ||
            prepared !== null ||
            activeRefusal
          }
          data-testid="publication-publish"
          onClick={publish}
        >
          {t("translation.publication.publish")}
        </button>
        <button
          type="button"
          disabled={
            newWorkLocked || !context || noFormats || contextUnavailable || attemptRunning
          }
          data-testid="publication-preview"
          onClick={preview}
        >
          {t("translation.publication.preview")}
        </button>
      </div>

      {prepared && (
        <div
          role="dialog"
          aria-label={t("translation.publication.confirm.title")}
          data-testid="publication-confirm-dialog"
          className="flex flex-col gap-2 rounded border p-2"
        >
          <h4>{t("translation.publication.confirm.title")}</h4>
          <p>{t("translation.publication.confirm.explanation")}</p>
          <p data-testid="publication-confirm-id">
            {t("translation.publication.attempt.id", { id: prepared.id })}
          </p>
          <p data-testid="publication-confirm-fingerprint" className="font-mono text-xs">
            {prepared.readiness_fingerprint}
          </p>
          <p>{t("translation.publication.requestedFormats")}: {requestedFormats(t, context)}</p>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              disabled={newWorkLocked}
              data-testid="publication-confirm"
              onClick={confirmPrepared}
            >
              {t("translation.publication.confirm.publish")}
            </button>
            <button
              type="button"
              disabled={commandLocked}
              data-testid="publication-cancel"
              onClick={cancelPrepared}
            >
              {t("translation.publication.cancel")}
            </button>
          </div>
        </div>
      )}

      {unavailableDialog && !prepared && (
        <div
          role="dialog"
          aria-label={t("translation.publication.unavailable.title")}
          data-testid="publication-unavailable-dialog"
          className="flex flex-col gap-2 rounded border p-2"
        >
          <h4>{t("translation.publication.unavailable.title")}</h4>
          <p>{t("translation.publication.unavailable.explanation")}</p>
          {readiness?.state === "unavailable" && <p>{reasonText(t, readiness.reason)}</p>}
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              disabled={newWorkLocked}
              data-testid="publication-acknowledge-unavailable"
              onClick={acknowledgeUnavailable}
            >
              {t("translation.publication.unavailable.acknowledge")}
            </button>
            <button
              type="button"
              disabled={commandLocked}
              data-testid="publication-cancel-unavailable"
              onClick={cancelPrepared}
            >
              {t("translation.publication.cancel")}
            </button>
          </div>
        </div>
      )}

      {publication.run && (
        <section data-testid="publication-run" className="flex flex-col gap-1 rounded border p-2">
          {runText(t, publication.run, false).map(line => <p key={line}>{line}</p>)}
          {publication.run.attempt_id && !publication.run.complete && (
            <button
              type="button"
              disabled={commandLocked}
              data-testid="publication-retry"
              onClick={() => void publication.resume(publication.run!.attempt_id!)}
            >
              {t("translation.publication.retry")}
            </button>
          )}
          <Artifacts t={t} run={publication.run} />
        </section>
      )}

      {publication.preview?.run && (
        <section data-testid="publication-preview-run" className="flex flex-col gap-1 rounded border p-2">
          {runText(t, publication.preview.run, true).map(line => <p key={line}>{line}</p>)}
          <Artifacts t={t} run={publication.preview.run} />
        </section>
      )}
      {publication.preview?.failure && (
        <p role="alert">{failureText(t, publication.preview.failure)}</p>
      )}
    </section>
  );
}

function Artifacts({ t, run }: { t: TFunction; run: PublicationRunView }) {
  const outputs = [
    ["markdown", run.outputs.markdown],
    ["summary", run.outputs.summary],
    ["epub", run.outputs.epub],
    ["pdf", run.outputs.pdf],
    ["azw3", run.outputs.azw3],
  ].filter((entry): entry is [string, string] => Boolean(entry[1]));
  if (outputs.length === 0) return null;
  return (
    <ul data-testid="publication-outputs">
      {outputs.map(([kind, path]) => (
        <li key={kind}>
          {t(`translation.publication.output.${kind}`)}: <code>{path}</code>
        </li>
      ))}
    </ul>
  );
}
