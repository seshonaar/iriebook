import { useTranslation } from "react-i18next";
import type { MetadataRefreshPreview } from "../../bindings";
import { Button } from "../ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "../ui/dialog";

/** Presentation only: renders the read-only refresh projection and one explicit apply. */
export function MetadataRefreshDialog({ open, preview, onOpenChange, onConfirm }: {
  open: boolean;
  preview: MetadataRefreshPreview | null;
  onOpenChange: (open: boolean) => void;
  onConfirm: () => void;
}) {
  const { t } = useTranslation();
  const fields = preview?.fields ?? [];
  const empty = fields.length === 0;
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent data-testid="metadata-refresh-dialog" className="max-h-[80dvh] overflow-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t("editor.metadataRefresh.title")}</DialogTitle>
          <DialogDescription>
            {t(empty ? "editor.metadataRefresh.unchanged" : "editor.metadataRefresh.description")}
          </DialogDescription>
        </DialogHeader>
        {!empty && (
          <ul className="flex flex-col gap-2" aria-label={t("editor.metadataRefresh.changes")}>
            {fields.map((field, index) => (
              <li key={`${field.label}:${index}`} className="rounded-md border px-3 py-2 text-sm">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-medium">{field.label}</span>
                  <span className="rounded bg-muted px-1.5 py-0.5 text-xs text-muted-foreground">
                    {t(`editor.metadataRefresh.actionKind.${field.action}`)}
                  </span>
                  {field.action === "changed" && (
                    <span className="text-xs text-muted-foreground">
                      {t(field.translation_kept
                        ? "editor.metadataRefresh.kept"
                        : "editor.metadataRefresh.reset")}
                    </span>
                  )}
                </div>
                <dl className="mt-1 grid gap-1 text-xs">
                  {field.old_source !== null && (
                    <div className="grid grid-cols-[5rem_minmax(0,1fr)] gap-1">
                      <dt className="text-muted-foreground">{t("editor.metadataRefresh.old")}</dt>
                      <dd className="whitespace-pre-wrap break-words">{field.old_source}</dd>
                    </div>
                  )}
                  {field.new_source !== null && (
                    <div className="grid grid-cols-[5rem_minmax(0,1fr)] gap-1">
                      <dt className="text-muted-foreground">{t("editor.metadataRefresh.new")}</dt>
                      <dd className="whitespace-pre-wrap break-words">{field.new_source}</dd>
                    </div>
                  )}
                </dl>
              </li>
            ))}
          </ul>
        )}
        <DialogFooter>
          <Button variant="outline" data-testid="metadata-refresh-cancel" onClick={() => onOpenChange(false)}>
            {t("dialogs.confirm.defaultCancel")}
          </Button>
          <Button data-testid="metadata-refresh-confirm" disabled={empty} onClick={onConfirm}>
            {t("editor.metadataRefresh.confirm")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
