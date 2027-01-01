import { useTranslation } from "react-i18next";
import { Copy } from "lucide-react";
import { toast } from "sonner";
import type { GitRebaseConflict } from "../bindings";
import { Button } from "./ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "./ui/dialog";

interface GitRebaseConflictDialogProps {
  conflict: GitRebaseConflict | null;
  onClose: () => void;
}

export function GitRebaseConflictDialog({
  conflict,
  onClose,
}: GitRebaseConflictDialogProps) {
  const { t } = useTranslation();

  const copyInstructions = async () => {
    if (!conflict) return;
    try {
      await navigator.clipboard.writeText(conflict.instructions);
      toast.success(t("git.conflict.copied"));
    } catch (reason) {
      toast.error(t("git.conflict.copyFailed"), {
        description: String(reason),
      });
    }
  };

  return (
    <Dialog
      open={conflict !== null}
      onOpenChange={(nextOpen) => {
        if (!nextOpen) onClose();
      }}
    >
      <DialogContent data-testid="git-conflict-dialog" className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t("git.conflict.title")}</DialogTitle>
          <DialogDescription>{t("git.conflict.description")}</DialogDescription>
        </DialogHeader>
        <div className="relative">
          <pre
            data-testid="git-conflict-instructions"
            aria-label={t("git.conflict.instructionsLabel")}
            className="max-h-72 overflow-auto whitespace-pre-wrap break-words rounded-md border border-border bg-muted p-3 pr-12 font-mono text-xs select-text"
          >
            {conflict?.instructions ?? ""}
          </pre>
          <Button
            type="button"
            variant="outline"
            size="icon"
            className="absolute right-2 top-2 h-8 w-8"
            data-testid="git-conflict-copy"
            aria-label={t("git.conflict.copy")}
            title={t("git.conflict.copy")}
            onClick={() => void copyInstructions()}
          >
            <Copy className="h-4 w-4" />
          </Button>
        </div>
        <DialogFooter>
          <Button
            type="button"
            variant="outline"
            data-testid="git-conflict-close"
            onClick={onClose}
          >
            {t("common.actions.close")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
