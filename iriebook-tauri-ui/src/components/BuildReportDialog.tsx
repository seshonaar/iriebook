import { useTranslation } from "react-i18next";
import { AlertTriangle, CheckCircle2, XCircle } from "lucide-react";
import type { BuildFindingView, BuildReportView } from "../bindings";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "./ui/dialog";
import { Button } from "./ui/button";

interface BuildReportDialogProps {
  report: BuildReportView | null;
  onClose: () => void;
}

/**
 * Presentation-only build result. The backend owns outcomes, findings and formats; this
 * dialog only renders them with text, icons and colour, never colour alone.
 */
export function BuildReportDialog({ report, onClose }: BuildReportDialogProps) {
  const { t } = useTranslation();

  if (!report) return null;

  const { outcome } = report;
  const status = outcome.status;
  const downloaded = report.source === "google_docs";
  const findings = outcome.status === "blocked" ? outcome.findings : [];
  const failureMessage = outcome.status === "failed" ? outcome.message : "";

  const tone =
    status === "built"
      ? {
          box: "border-emerald-500/40 bg-emerald-500/10 text-emerald-800 dark:text-emerald-200",
          icon: <CheckCircle2 className="h-5 w-5 shrink-0" aria-hidden="true" />,
        }
      : status === "blocked"
        ? {
            box: "border-amber-500/40 bg-amber-500/10 text-amber-900 dark:text-amber-100",
            icon: <AlertTriangle className="h-5 w-5 shrink-0" aria-hidden="true" />,
          }
        : {
            box: "border-destructive/40 bg-destructive/10 text-destructive",
            icon: <XCircle className="h-5 w-5 shrink-0" aria-hidden="true" />,
          };

  const stepLabel =
    status === "built"
      ? t("build.dialog.steps.built")
      : status === "blocked"
        ? t("build.dialog.steps.blocked")
        : t("build.dialog.steps.failed");

  const formatLabels = report.produced.map((format) =>
    t(`build.dialog.formats.${format}`)
  );

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent
        className="max-w-2xl"
        data-testid="build-report-dialog"
        aria-describedby="build-report-description"
      >
        <DialogHeader>
          <DialogTitle data-testid="build-report-title">
            {t(`build.dialog.title.${status}`)}
          </DialogTitle>
          <DialogDescription id="build-report-description">
            {report.book_name} · {t(`build.dialog.source.${report.source}`)}
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-3">
          {downloaded && (
            <div
              className="flex items-center gap-2 rounded-md border border-emerald-500/40 bg-emerald-500/10 px-3 py-2 text-sm text-emerald-800 dark:text-emerald-200"
              data-testid="build-report-downloaded"
            >
              <CheckCircle2 className="h-4 w-4 shrink-0" aria-hidden="true" />
              <span>{t("build.dialog.steps.downloaded")}</span>
            </div>
          )}

          <div
            className={`flex items-start gap-2 rounded-md border px-3 py-2 text-sm ${tone.box}`}
            data-testid="build-report-status"
          >
            {tone.icon}
            <div className="space-y-0.5">
              <p className="font-medium">{stepLabel}</p>
              {status === "built" && (
                <p data-testid="build-report-produced">
                  {formatLabels.length > 0
                    ? `${t("build.dialog.formats.label")}: ${formatLabels.join(", ")}`
                    : t("build.dialog.formats.none")}
                </p>
              )}
              {status === "blocked" && (
                <p>
                  {t("build.dialog.findings.count", {
                    count: findings.length,
                  })}
                </p>
              )}
              {status === "failed" && (
                <p className="break-words" data-testid="build-report-failure">
                  {failureMessage}
                </p>
              )}
            </div>
          </div>

          {status === "blocked" && (
            <>
              <p className="text-sm text-muted-foreground">
                {t("build.dialog.blockedHint")}
              </p>
              <ul className="space-y-2" data-testid="build-report-findings">
                {findings.map((finding, index) => (
                  <FindingRow
                    key={`${finding.line}-${finding.column}-${index}`}
                    finding={finding}
                  />
                ))}
              </ul>
              {downloaded && (
                <p className="text-xs text-muted-foreground">
                  {t("build.dialog.findings.lineHint")}
                </p>
              )}
            </>
          )}

          {status === "failed" && (
            <p className="text-sm text-muted-foreground">
              {t("build.dialog.failedHint")}
            </p>
          )}
        </div>

        <DialogFooter>
          <Button onClick={onClose} data-testid="build-report-close">
            {t("build.dialog.close")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function FindingRow({ finding }: { finding: BuildFindingView }) {
  const { t } = useTranslation();
  const { before, mark, after } = splitExcerpt(finding);

  return (
    <li
      className="rounded-md border border-border bg-card px-3 py-2 text-sm shadow-sm"
      data-testid="build-finding"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="font-medium">
          {t(`build.dialog.findings.${finding.kind}.${finding.role}`)}
        </span>
        <span className="text-xs text-muted-foreground">
          {t("build.dialog.findings.line", { line: finding.line })}
        </span>
      </div>
      <p className="mt-1 break-words font-mono text-xs text-foreground/90">
        {before}
        <mark
          className="rounded bg-destructive/20 px-0.5 font-semibold text-destructive"
          data-testid="build-finding-mark"
        >
          {mark}
        </mark>
        {after}
      </p>
    </li>
  );
}

function splitExcerpt(finding: BuildFindingView) {
  const chars = Array.from(finding.context);
  if (chars.length === 0) {
    return { before: "", mark: finding.mark, after: "" };
  }
  const offset = Math.max(
    0,
    Math.min(chars.length - 1, finding.context_mark_offset)
  );
  return {
    before: chars.slice(0, offset).join(""),
    mark: chars[offset],
    after: chars.slice(offset + 1).join(""),
  };
}
