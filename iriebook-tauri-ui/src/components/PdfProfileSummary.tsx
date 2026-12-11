import { useTranslation } from "react-i18next";
import { FileJson, Settings2, SlidersHorizontal } from "lucide-react";
import type { PdfProfileState } from "../bindings";
import { Button } from "./ui/button";

interface PdfProfileSummaryProps {
  profile: PdfProfileState | null;
  onEdit: () => void;
  disabled?: boolean;
}

/**
 * The calm face of the per-book profile: what is inherited, and one way in.
 * Editing lives in `PdfProfileEditorDialog`.
 */
export function PdfProfileSummary({ profile, onEdit, disabled }: PdfProfileSummaryProps) {
  const { t } = useTranslation();

  return (
    <div
      className="rounded-xl border border-border/70 bg-card/40 p-4 shadow-sm sm:p-5"
      data-testid="pdf-profile-summary"
    >
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="flex min-w-0 gap-3">
          <span className="mt-0.5 flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground">
            <FileJson className="h-5 w-5" />
          </span>
          <div className="min-w-0 space-y-1">
            <p className="text-sm font-semibold">
              {profile?.active_label ?? "—"}
              {profile && (
                <span className="ml-2 font-normal tabular-nums text-muted-foreground">
                  {profile.width} × {profile.height}
                </span>
              )}
            </p>
            <p className="text-xs text-muted-foreground">
              {t("pdfProfile.book.globalProfile")}
            </p>
            <p className="flex flex-wrap items-center gap-x-3 gap-y-1 pt-1 text-xs text-muted-foreground">
              <span className="inline-flex items-center gap-1">
                <SlidersHorizontal className="h-3 w-3" />
                {t("pdfProfile.summary.canChange")}
              </span>
            </p>
          </div>
        </div>

        <Button
          type="button"
          onClick={onEdit}
          disabled={disabled || !profile}
          data-testid="pdf-profile-edit-open"
        >
          <Settings2 className="mr-2 h-4 w-4" />
          {t("pdfProfile.summary.edit")}
        </Button>
      </div>
    </div>
  );
}
