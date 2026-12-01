import { useTranslation } from "react-i18next";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "../ui/dialog";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import { TranslationAppearanceSettings } from "./TranslationAppearanceSettings";
import { TranslationConnectionsSettings } from "./TranslationConnectionsSettings";

export type TranslationSettingsTab = "appearance" | "connections";

/**
 * Machine-local translation settings. The dialog is the canonical home for appearance and
 * connections/role assignment; the workspace header opens it, and tool panels link to it only
 * when a required role is missing.
 */
export function TranslationSettingsDialog({ open, onOpenChange, initialTab = "appearance" }: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  initialTab?: TranslationSettingsTab;
}) {
  const { t } = useTranslation();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[85vh] max-w-3xl overflow-y-auto">
        <DialogHeader>
          <DialogTitle>{t("translation.settings.title")}</DialogTitle>
          <DialogDescription>{t("translation.settings.description")}</DialogDescription>
        </DialogHeader>
        <Tabs defaultValue={initialTab} className="mt-2">
          <TabsList className="w-full justify-start">
            <TabsTrigger value="appearance">{t("translation.settings.tab.appearance")}</TabsTrigger>
            <TabsTrigger value="connections">{t("translation.settings.tab.connections")}</TabsTrigger>
          </TabsList>
          <TabsContent value="appearance" className="mt-4">
            <TranslationAppearanceSettings />
          </TabsContent>
          <TabsContent value="connections" className="mt-4">
            <TranslationConnectionsSettings />
          </TabsContent>
        </Tabs>
      </DialogContent>
    </Dialog>
  );
}
