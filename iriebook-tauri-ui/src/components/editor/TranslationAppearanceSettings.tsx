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
import { Switch } from "../ui/switch";

const selectClass = "h-9 rounded-md border border-input bg-background px-2 text-sm text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring";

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
        <select aria-label={t("editor.fontSize")} className={selectClass} value={fontSize}
          onChange={event => setManuscriptFontSize(event.target.value)}>
          {manuscriptFontSizes.map(size => (
            <option key={size} value={size}>{t("editor.fontSizeOption", { size })}</option>
          ))}
        </select>
      </label>

      <label className="flex flex-wrap items-center justify-between gap-3 rounded-lg border p-3">
        <span className="min-w-0">
          <span className="block text-sm font-medium">{t("editor.manuscriptTheme.label")}</span>
          <span className="block text-xs text-muted-foreground">{t("translation.settings.appearance.themeHint")}</span>
        </span>
        <select aria-label={t("editor.manuscriptTheme.label")} className={selectClass} value={theme}
          onChange={event => setManuscriptTheme(event.target.value)}>
          {manuscriptThemes.map(option => (
            <option key={option} value={option}>{t(`editor.manuscriptTheme.${option}`)}</option>
          ))}
        </select>
      </label>
    </section>
  );
}
