import { useTranslation } from "react-i18next";
import { commands } from "../bindings";
import { useAppContext } from "../contexts/AppContext";
import { setPublicationOptions } from "../contexts/actions";
import { Label } from "./ui/label";
import { Switch } from "./ui/switch";
import { PdfProfileSelector } from "./PdfProfileSelector";

/**
 * The publication preferences shared by the whole library: which ebook formats
 * every run produces, whether the cover is embedded, and the one PDF page
 * profile. Presentation only; persistence goes through the backend commands.
 */
export function PublicationSettings() {
  const { t } = useTranslation();
  const { state, dispatch } = useAppContext();
  const options = state.publicationOptions;
  const disabled = state.isProcessing;

  const update = (next: Partial<typeof options>) => {
    const merged = { ...options, ...next };
    // AZW3 is produced from EPUB, so enabling it keeps EPUB in the run.
    if (merged.azw3) {
      merged.epub = true;
    }
    dispatch(setPublicationOptions(merged));
    commands.setPublicationOptions(merged).catch((error) => {
      console.error("Failed to sync publication options to backend:", error);
    });
  };

  return (
    <section
      aria-label={t("processing.settings.title")}
      className="flex flex-col gap-3"
      data-testid="publication-settings"
    >
      <p className="text-sm text-muted-foreground">
        {t("processing.settings.description")}
      </p>

      <div className="rounded-lg border p-3">
        <p className="text-sm font-medium">{t("processing.settings.format.title")}</p>
        <p className="text-xs text-muted-foreground">
          {t("processing.settings.format.description")}
        </p>
        <div className="mt-3 flex flex-wrap gap-3" data-testid="publication-settings-formats">
          <div className="flex h-9 min-w-max items-center gap-3 rounded-md border border-input bg-background px-4 shadow-sm">
            <Switch
              id="publish-epub"
              checked={options.epub}
              onCheckedChange={(checked) => update({ epub: checked })}
              disabled={disabled || options.azw3}
            />
            <Label htmlFor="publish-epub" className="cursor-pointer whitespace-nowrap">
              EPUB
            </Label>
          </div>

          <div className="flex h-9 min-w-max items-center gap-3 rounded-md border border-input bg-background px-4 shadow-sm">
            <Switch
              id="publish-pdf"
              checked={options.pdf}
              onCheckedChange={(checked) => update({ pdf: checked })}
              disabled={disabled}
            />
            <Label htmlFor="publish-pdf" className="cursor-pointer whitespace-nowrap">
              PDF
            </Label>
          </div>

          <div className="flex h-9 min-w-max items-center gap-3 rounded-md border border-input bg-background px-4 shadow-sm">
            <Switch
              id="publish-azw3"
              checked={options.azw3}
              onCheckedChange={(checked) => update({ azw3: checked })}
              disabled={disabled}
            />
            <Label htmlFor="publish-azw3" className="cursor-pointer whitespace-nowrap">
              AZW3
            </Label>
          </div>
        </div>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border p-3">
        <div className="min-w-0">
          <Label htmlFor="embed-cover" className="text-sm font-medium">
            {t("processing.panel.options.embedCover")}
          </Label>
          <p className="text-xs text-muted-foreground">
            {t("processing.settings.embedCover.description")}
          </p>
        </div>
        <Switch
          id="embed-cover"
          checked={options.embed_cover}
          onCheckedChange={(checked) => update({ embed_cover: checked })}
          disabled={disabled}
        />
      </div>

      <div
        className="flex flex-wrap items-center justify-between gap-3 rounded-lg border p-3"
        data-testid="publication-settings-pdf-profile"
      >
        <div className="min-w-0">
          <p className="text-sm font-medium">{t("pdfProfile.selector.label")}</p>
          <p className="text-xs text-muted-foreground">
            {t("processing.settings.pdfProfile.description")}
          </p>
        </div>
        <PdfProfileSelector />
      </div>
    </section>
  );
}
