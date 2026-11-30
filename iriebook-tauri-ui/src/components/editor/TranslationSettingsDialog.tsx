import { useTranslation } from "react-i18next";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "../ui/dialog";
import { TranslationConnectionsSettings } from "./TranslationConnectionsSettings";

/**
 * Machine-local translation settings. The dialog is the canonical home for connections and
 * role assignment; the workspace header opens it, and tool panels link to it only when a
 * required role is missing.
 */
export function TranslationSettingsDialog({ open, onOpenChange }: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const { t } = useTranslation();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[85vh] max-w-3xl overflow-y-auto">
        <DialogHeader>
          <DialogTitle>{t("translation.settings.title")}</DialogTitle>
          <DialogDescription>{t("translation.connections.machineLocal")}</DialogDescription>
        </DialogHeader>
        <TranslationConnectionsSettings />
      </DialogContent>
    </Dialog>
  );
}
