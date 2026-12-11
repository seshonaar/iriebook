import { useTranslation } from "react-i18next";
import type { PdfProfileDocument } from "../bindings";
import {
  describeMillimetres,
  lengthInMillimetres,
  pageMillimetres,
  render,
  splitLength,
  titlePage,
} from "../pdfProfileForm";

interface PdfProfilePreviewProps {
  document: PdfProfileDocument;
}

/** A quiet paper mock: trim ratio, margins, sample text and title-page lines. */
export function PdfProfilePreview({ document }: PdfProfilePreviewProps) {
  const { t } = useTranslation();
  const page = pageMillimetres(document);
  const settings = render(document);
  const lines = titlePage(document).bottom_lines ?? [];

  const horizontal = (value: string, fallback: number) => {
    const millimetres = lengthInMillimetres(value);
    return millimetres === null
      ? fallback
      : Math.min(45, Math.max(0, (millimetres / page.width) * 100));
  };

  const vertical = (value: string, fallback: number) => {
    const millimetres = lengthInMillimetres(value);
    return millimetres === null
      ? fallback
      : Math.min(45, Math.max(0, (millimetres / page.height) * 100));
  };

  const fontPoints = splitLength(settings.font_size, "pt");
  const fontPx = Math.min(
    14,
    Math.max(5, (Number(fontPoints.amount) || 11) * 1.05)
  );

  return (
    <aside
      className="h-fit space-y-3 rounded-xl border border-border/70 bg-muted/20 p-3 lg:sticky lg:top-0"
      data-testid="pdf-profile-preview"
    >
      <div className="flex items-baseline justify-between gap-2">
        <h3 className="text-sm font-semibold">{t("pdfProfile.editor.preview.title")}</h3>
        <span className="text-[11px] tabular-nums text-muted-foreground">
          {describeMillimetres(page.width)} × {describeMillimetres(page.height)} mm
        </span>
      </div>

      <div className="flex justify-center">
        <div
          className="relative w-full max-w-[240px] overflow-hidden rounded-sm bg-white shadow-md ring-1 ring-black/10"
          style={{ aspectRatio: `${page.width} / ${page.height}` }}
          data-testid="pdf-profile-preview-page"
        >
          <div
            className="absolute inset-0 flex flex-col text-neutral-800"
            style={{
              paddingTop: `${vertical(settings.top_margin, 8)}%`,
              paddingBottom: `${vertical(settings.bottom_margin, 8)}%`,
              paddingLeft: `${horizontal(settings.inner_margin, 12)}%`,
              paddingRight: `${horizontal(settings.outer_margin, 10)}%`,
            }}
          >
            <p
              style={{
                fontFamily: `"${settings.font_family}", serif`,
                fontSize: `${fontPx}px`,
                lineHeight: settings.line_spacing,
                textAlign: settings.justified ? "justify" : "left",
              }}
              className="text-neutral-700"
            >
              {t("pdfProfile.editor.preview.body")}
            </p>
            <div
              className="mt-auto space-y-0.5 text-center"
              data-testid="pdf-profile-preview-title-lines"
            >
              {lines
                .map((line) => line.text.trim())
                .filter(Boolean)
                .map((text, index) => (
                  <p
                    key={`${text}-${index}`}
                    style={{
                      fontFamily: `"${settings.font_family}", serif`,
                      fontSize: `${Math.max(4, fontPx * 0.62)}px`,
                    }}
                    className="leading-tight text-neutral-500"
                  >
                    {text}
                  </p>
                ))}
            </div>
          </div>
        </div>
      </div>

      <p className="text-[11px] leading-snug text-muted-foreground">
        {t("pdfProfile.editor.preview.caption")}
      </p>
    </aside>
  );
}
