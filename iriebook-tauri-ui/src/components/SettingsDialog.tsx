import { useTranslation } from "react-i18next";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "./ui/dialog";
import { CatSettingsSection } from "../cat/CatSettingsSection";

/** Global application settings dialog (currently home to Ducesa's companion settings). */
export function SettingsDialog({
  open,
  onOpenChange,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const { t } = useTranslation();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[85vh] max-w-2xl overflow-y-auto" data-testid="settings-dialog">
        <DialogHeader>
          <DialogTitle>{t("common.settings.title")}</DialogTitle>
          <DialogDescription>{t("common.settings.description")}</DialogDescription>
        </DialogHeader>
        <div className="mt-2">
          <h3 className="mb-2 text-sm font-semibold">{t("cat.settings.title")}</h3>
          <CatSettingsSection />
        </div>
      </DialogContent>
    </Dialog>
  );
}
