import { useTranslation } from "react-i18next";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "./ui/dialog";
import { PublicationSettings } from "./PublicationSettings";

/**
 * The main tab's publication settings. The workspace header opens it from the
 * gear beside Generate ebook; the panel holds the library-wide formats, cover
 * embedding and PDF profile.
 */
export function PublicationSettingsDialog({
  open,
  onOpenChange,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const { t } = useTranslation();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[85vh] max-w-xl overflow-y-auto">
        <DialogHeader>
          <DialogTitle>{t("processing.settings.title")}</DialogTitle>
          <DialogDescription>
            {t("processing.settings.description")}
          </DialogDescription>
        </DialogHeader>
        <div className="mt-2">
          <PublicationSettings />
        </div>
      </DialogContent>
    </Dialog>
  );
}
