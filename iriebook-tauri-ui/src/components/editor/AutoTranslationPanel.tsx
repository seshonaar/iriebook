import { X } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { useTranslationAuto } from "../../hooks/useTranslationAuto";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { Checkbox } from "../ui/checkbox";

/**
 * The book-wide run surface. It renders backend facts and calls one start/stop command;
 * the chapter loop itself lives in Rust.
 */
export function AutoTranslationPanel({
  auto,
  dirty,
  pending,
  busy,
  onClose,
}: {
  auto: ReturnType<typeof useTranslationAuto>;
  dirty: boolean;
  pending: boolean;
  busy: boolean;
  onClose?: () => void;
}) {
  const { t } = useTranslation();
  const preview = auto.preview;
  const progress = auto.progress;
  const outcome = auto.outcome;
  const percent = progress && progress.total_candidates > 0
    ? Math.min(100, Math.round((progress.processed / progress.total_candidates) * 100))
    : 0;

  return (
    <section aria-label={t("translation.auto.title")} data-testid="auto-translation"
      className="rounded-xl border bg-card p-4 shadow-sm">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <h2 className="text-sm font-semibold">{t("translation.auto.title")}</h2>
          <p className="mt-1 max-w-3xl text-xs text-muted-foreground">{t("translation.auto.description")}</p>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {preview && (
            <Badge variant="secondary">
              {t("translation.auto.remaining", { chapters: preview.candidates })}
            </Badge>
          )}
          {onClose && (
            <Button type="button" variant="ghost" size="icon" className="h-8 w-8"
              aria-label={t("translation.auto.close")} title={t("translation.auto.close")} onClick={onClose}>
              <X aria-hidden="true" />
            </Button>
          )}
        </div>
      </div>

      {auto.error && <p role="alert" className="mt-3 rounded-lg border border-destructive/40 bg-destructive/10 px-3 py-2 text-sm text-destructive">{auto.error}</p>}

      {!preview && !auto.running && (
        <div className="mt-3 flex flex-wrap items-center gap-3">
          <p className="text-sm text-muted-foreground">{t("translation.auto.loading")}</p>
          <Button type="button" variant="outline" size="sm" disabled={auto.busy || busy} onClick={() => void auto.reload()}>
            {t("translation.auto.refresh")}
          </Button>
        </div>
      )}

      {preview && !auto.running && (
        <>
          <div className="mt-3 grid grid-cols-2 gap-2 sm:grid-cols-4">
            <Stat label={t("translation.auto.remainingLabel")} value={preview.candidates} />
            <Stat label={t("translation.auto.acceptedLabel")} value={preview.accepted_current} />
            <Stat label={t("translation.auto.protectedLabel")} value={preview.skipped_existing} />
            <Stat label={t("translation.auto.blockedLabel")} value={preview.blocked} />
          </div>

          <p data-testid="auto-translation-warning"
            className="mt-3 rounded-lg border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-xs text-amber-200">
            {t("translation.auto.warning")}
          </p>

          {preview.provider && (
            <p className="mt-2 text-xs text-muted-foreground">
              {t("translation.auto.provider", { provider: preview.provider, model: preview.model })}
            </p>
          )}
          {preview.connection_error && <p role="alert" className="mt-2 text-xs text-destructive">{preview.connection_error}</p>}
          {preview.block_code && (
            <p role="status" className="mt-2 text-xs text-muted-foreground">
              {t(`translation.auto.block.${preview.block_code}`)}
            </p>
          )}
          {pending && <p role="status" className="mt-2 text-xs text-amber-300">{t("translation.auto.pending")}</p>}
          {preview.blocked > 0 && (
            <p className="mt-2 text-xs text-amber-300">
              {t("translation.auto.blockedWarning", { chapters: preview.blocked })}
            </p>
          )}
          {preview.skipped_existing > 0 && (
            <p className="mt-1 text-xs text-muted-foreground">
              {t("translation.auto.protectedWarning", { chapters: preview.skipped_existing })}
            </p>
          )}

          <label className="mt-3 flex items-center gap-2 text-sm">
            <Checkbox checked={auto.includeExisting} disabled={auto.busy || busy}
              onCheckedChange={checked => auto.chooseIncludeExisting(checked)} />
            {t("translation.auto.includeExisting")}
          </label>

          <div className="mt-3 flex flex-wrap items-center gap-2">
            <Button type="button" disabled={!preview.can_start || auto.busy || busy || pending || dirty}
              onClick={() => void auto.start()}>
              {t("translation.auto.start")}
            </Button>
            <Button type="button" variant="outline" disabled={auto.busy || busy} onClick={() => void auto.reload()}>
              {t("translation.auto.refresh")}
            </Button>
            {preview.chapters.length > 0 && (
              <details className="w-full" data-testid="auto-translation-plan">
                <summary className="cursor-pointer text-xs font-medium text-muted-foreground">
                  {t("translation.auto.plan")}
                </summary>
                <ul className="mt-2 max-h-56 overflow-auto rounded-lg border text-xs">
                  {preview.chapters.map(chapter => (
                    <li key={chapter.id} className="flex items-center justify-between gap-3 border-b px-2 py-1.5 last:border-0">
                      <span className="min-w-0 truncate">
                        {chapter.heading ?? t("translation.auto.chapterNumber", { number: chapter.position })}
                      </span>
                      <span className="shrink-0 text-muted-foreground" title={chapter.detail ?? undefined}>
                        {t(`translation.auto.action.${chapter.action}`)}
                      </span>
                    </li>
                  ))}
                </ul>
              </details>
            )}
          </div>
        </>
      )}

      {auto.running && !progress && (
        <div className="mt-3 flex flex-wrap items-center gap-3">
          <p role="status" className="text-sm font-medium">{t("translation.auto.stage.preparing")}</p>
          <Button type="button" variant="outline" onClick={() => void auto.cancel()}>
            {t("translation.auto.stop")}
          </Button>
        </div>
      )}

      {auto.running && progress && (
        <div className="mt-3" data-testid="auto-translation-progress">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p role="status" className="text-sm font-medium">
              {t(`translation.auto.stage.${progress.stage}`)}
            </p>
            <span className="text-xs text-muted-foreground">
              {progress.processed}/{progress.total_candidates}
            </span>
          </div>
          {progress.chapter_index > 0 && (
            <p className="mt-1 text-lg font-semibold">
              {progress.heading ?? t("translation.auto.chapterNumber", { number: progress.chapter_index })}
            </p>
          )}
          {progress.total_batches > 0 && (
            <p className="text-xs text-muted-foreground">
              {t("translation.auto.batch", {
                completed: progress.completed_batches,
                total: progress.total_batches,
              })}
            </p>
          )}
          <div className="mt-2 h-2 overflow-hidden rounded-full bg-muted" role="progressbar"
            aria-valuemin={0} aria-valuemax={progress.total_candidates} aria-valuenow={Math.min(progress.processed, progress.total_candidates)}
            aria-label={t("translation.auto.progress")}>
            <div className="h-full rounded-full bg-primary transition-all" style={{ width: `${percent}%` }} />
          </div>
          <div className="mt-2 flex flex-wrap gap-4 text-xs">
            <span>{t("translation.auto.accepted", { accepted: progress.accepted })}</span>
            <span>{t("translation.auto.skipped", { skipped: progress.skipped })}</span>
            <span className={progress.failed > 0 ? "text-destructive" : undefined}>
              {t("translation.auto.failed", { failed: progress.failed })}
            </span>
          </div>
          <Button type="button" variant="outline" className="mt-3" onClick={() => void auto.cancel()}>
            {t("translation.auto.stop")}
          </Button>
        </div>
      )}

      {!auto.running && outcome && (
        <div className="mt-3" data-testid="auto-translation-outcome">
          <p role="status" className="text-sm">
            {t(`translation.auto.outcome.${outcome.state}`, {
              accepted: outcome.accepted_count,
              applied: outcome.applied_count,
              skipped: outcome.skipped_count,
            })}
          </p>
          {outcome.failed && (
            <p className="mt-1 text-sm text-destructive">
              {outcome.failed.heading ?? outcome.failed.chapter}
              {outcome.failed.message ? `: ${outcome.failed.message}` : ""}
            </p>
          )}
          {outcome.error && !outcome.failed && <p className="mt-1 text-sm text-destructive">{outcome.error}</p>}
          <Button type="button" className="mt-3"
            disabled={!preview?.can_start || auto.busy || busy || pending || dirty}
            onClick={() => void auto.start()}>
            {t("translation.auto.runAgain")}
          </Button>
        </div>
      )}

      {!auto.running && !outcome && progress && progress.state !== "running" && (
        <div className="mt-3">
          <p role="status" className="text-sm text-muted-foreground">
            {t(`translation.auto.lastRun.${progress.state}`, {
              accepted: progress.accepted,
              skipped: progress.skipped,
            })}
          </p>
          {progress.message && (
            <p className={`mt-1 text-sm ${progress.state === "failed" ? "text-destructive" : "text-muted-foreground"}`}>
              {progress.message}
            </p>
          )}
        </div>
      )}
    </section>
  );
}

function Stat({ label, value }: { label: string; value: number }) {
  return (
    <div className="rounded-lg border bg-background/40 px-3 py-2">
      <p className="text-lg font-semibold tabular-nums">{value}</p>
      <p className="text-xs text-muted-foreground">{label}</p>
    </div>
  );
}
