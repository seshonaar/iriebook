import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import { Switch } from "../components/ui/switch";
import {
  clearCatPosition,
  setCatEnabled,
  useCatEnabled,
  useCatPosition,
} from "./catPreferences";

/** Companion settings for Ducesa, shown in the app Settings dialog. */
export function CatSettingsSection() {
  const { t } = useTranslation();
  const enabled = useCatEnabled();
  const position = useCatPosition();

  return (
    <section
      aria-label={t("cat.settings.title")}
      className="flex flex-col gap-3"
      data-testid="ducesa-settings"
    >
      <p className="text-sm text-muted-foreground">{t("cat.settings.description")}</p>

      <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border p-3">
        <div className="min-w-0">
          <p className="text-sm font-medium">{t("cat.settings.show")}</p>
          <p className="text-xs text-muted-foreground">{t("cat.settings.showHint")}</p>
        </div>
        <Switch
          role="switch"
          aria-label={t("cat.settings.show")}
          checked={enabled}
          onCheckedChange={setCatEnabled}
        />
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border p-3">
        <div className="min-w-0">
          <p className="text-sm font-medium">{t("cat.settings.position.title")}</p>
          <p className="text-xs text-muted-foreground">
            {position
              ? t("cat.settings.position.hintChosen")
              : t("cat.settings.position.hint")}
          </p>
        </div>
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={!position}
          onClick={clearCatPosition}
        >
          {t("cat.settings.position.reset")}
        </Button>
      </div>
    </section>
  );
}
