import { useTranslation } from "react-i18next";
import {
  manuscriptFontSizes,
  manuscriptThemes,
  setManuscriptFontSize,
  setManuscriptTheme,
  setScrollSync,
  useManuscriptFontSize,
  useManuscriptTheme,
  useScrollSync,
} from "./manuscriptPreferences";
import { Select } from "../ui/select";
import { Switch } from "../ui/switch";

/** Machine-local reading preferences shared by every mounted edition editor. */
export function TranslationAppearanceSettings() {
  const { t } = useTranslation();
  const scrollSync = useScrollSync();
  const fontSize = useManuscriptFontSize();
  const theme = useManuscriptTheme();
  return (
    <section aria-label={t("translation.settings.appearance.title")} className="flex flex-col gap-3">
      <p className="text-sm text-muted-foreground">{t("translation.settings.appearance.description")}</p>

      <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border p-3">
        <div className="min-w-0">
          <p className="text-sm font-medium">{t("editor.syncScroll")}</p>
          <p className="text-xs text-muted-foreground">{t("translation.settings.appearance.syncScrollHint")}</p>
        </div>
        <Switch role="switch" aria-label={t("editor.syncScroll")} checked={scrollSync}
          onCheckedChange={checked => setScrollSync(checked)} />
      </div>

      <label className="flex flex-wrap items-center justify-between gap-3 rounded-lg border p-3">
        <span className="min-w-0">
          <span className="block text-sm font-medium">{t("editor.fontSize")}</span>
          <span className="block text-xs text-muted-foreground">{t("translation.settings.appearance.fontSizeHint")}</span>
        </span>
        <Select
          aria-label={t("editor.fontSize")}
          className="w-auto"
          value={String(fontSize)}
          options={manuscriptFontSizes.map(size => ({
            value: String(size),
            label: t("editor.fontSizeOption", { size }),
          }))}
          onChange={size => setManuscriptFontSize(Number(size))}
        />
      </label>

      <label className="flex flex-wrap items-center justify-between gap-3 rounded-lg border p-3">
        <span className="min-w-0">
          <span className="block text-sm font-medium">{t("editor.manuscriptTheme.label")}</span>
          <span className="block text-xs text-muted-foreground">{t("translation.settings.appearance.themeHint")}</span>
        </span>
        <Select
          aria-label={t("editor.manuscriptTheme.label")}
          className="w-auto"
          value={theme}
          options={manuscriptThemes.map(option => ({
            value: option,
            label: t(`editor.manuscriptTheme.${option}`),
          }))}
          onChange={option => setManuscriptTheme(option)}
        />
      </label>
    </section>
  );
}
