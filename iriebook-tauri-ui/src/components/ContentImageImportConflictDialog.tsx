import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type {
  ContentImageImportConflict,
  ContentImageImportDecision,
  ContentImageImportDecisionKind,
} from "../bindings";
import { Button } from "./ui/button";
import { Checkbox } from "./ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "./ui/dialog";

interface ContentImageImportConflictDialogProps {
  conflicts: ContentImageImportConflict[];
  busy: boolean;
  onCancel: () => void;
  onResolve: (decisions: ContentImageImportDecision[]) => void;
}

export function ContentImageImportConflictDialog({
  conflicts,
  busy,
  onCancel,
  onResolve,
}: ContentImageImportConflictDialogProps) {
  const { t } = useTranslation();
  const [index, setIndex] = useState(0);
  const [decisions, setDecisions] = useState<ContentImageImportDecision[]>([]);
  const [applyToAll, setApplyToAll] = useState(false);

  useEffect(() => {
    setIndex(0);
    setDecisions([]);
    setApplyToAll(false);
  }, [conflicts]);

  const open = conflicts.length > 0;
  const conflict = conflicts[index] ?? conflicts[conflicts.length - 1];

  const choose = (decision: ContentImageImportDecisionKind) => {
    if (!conflict || busy) return;
    const remaining = conflicts.slice(index);
    const resolved = applyToAll ? remaining : [conflict];
    const next = [
      ...decisions,
      ...resolved.map((entry) => ({
        source_path: entry.source_path,
        decision,
      })),
    ];
    if (index + resolved.length >= conflicts.length) {
      onResolve(next);
      return;
    }
    setDecisions(next);
    setIndex(index + resolved.length);
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(nextOpen) => {
        if (!nextOpen && !busy) onCancel();
      }}
    >
      <DialogContent
        data-testid="content-image-import-dialog"
        data-conflict={conflict?.relative_path ?? ""}
      >
        <DialogHeader>
          <DialogTitle>{t("contentImages.importConflict.title")}</DialogTitle>
          <DialogDescription data-testid="content-image-import-conflict">
            {t("contentImages.importConflict.description", {
              relativePath: conflict?.relative_path ?? "",
            })}
          </DialogDescription>
        </DialogHeader>
        <div className="space-y-3">
          <p
            className="text-sm text-muted-foreground"
            data-testid="content-image-import-progress"
          >
            {t("contentImages.importConflict.progress", {
              current: index + 1,
              total: conflicts.length,
            })}
          </p>
          <label className="flex items-center gap-2 text-sm">
            <Checkbox
              data-testid="content-image-import-apply-all"
              checked={applyToAll}
              disabled={busy}
              onCheckedChange={setApplyToAll}
            />
            <span>{t("contentImages.importConflict.applyToAll")}</span>
          </label>
        </div>
        <DialogFooter>
          <Button
            type="button"
            variant="outline"
            disabled={busy}
            data-testid="content-image-import-cancel"
            onClick={onCancel}
          >
            {t("contentImages.importConflict.cancel")}
          </Button>
          <Button
            type="button"
            variant="outline"
            disabled={busy}
            data-testid="content-image-import-skip"
            onClick={() => choose("skip")}
          >
            {t("contentImages.importConflict.skip")}
          </Button>
          <Button
            type="button"
            variant="destructive"
            disabled={busy}
            data-testid="content-image-import-overwrite"
            onClick={() => choose("overwrite")}
          >
            {t("contentImages.importConflict.overwrite")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
