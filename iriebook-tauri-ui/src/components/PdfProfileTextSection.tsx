import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Type } from "lucide-react";
import type { PdfProfileDocument } from "../bindings";
import {
  FONT_CHOICES,
  MAX_LINE_SPACING,
  MIN_LINE_SPACING,
  render,
  withPage,
  withRender,
} from "../pdfProfileForm";
import { PdfLengthInput } from "./PdfLengthInput";
import { PdfProfileSection } from "./PdfProfileSection";
import { Input } from "./ui/input";
import { Label } from "./ui/label";
import { Select } from "./ui/select";
import { Switch } from "./ui/switch";

const CUSTOM_FONT = "__custom";

interface PdfProfileTextSectionProps {
  document: PdfProfileDocument;
  onChange: (document: PdfProfileDocument) => void;
}

export function PdfProfileTextSection({ document, onChange }: PdfProfileTextSectionProps) {
  const { t } = useTranslation();
  const renderSettings = render(document);
  const fontId = useId();
  const spacingId = useId();
  const [customFont, setCustomFont] = useState(
    () => !FONT_CHOICES.includes(renderSettings.font_family)
  );

  useEffect(() => {
    if (FONT_CHOICES.includes(renderSettings.font_family)) {
      setCustomFont(false);
    }
  }, [renderSettings.font_family]);

  const fontValue = customFont ? CUSTOM_FONT : renderSettings.font_family;

  return (
    <PdfProfileSection
      icon={Type}
      title={t("pdfProfile.editor.page.title")}
      description={t("pdfProfile.editor.page.description")}
      testId="pdf-profile-page-section"
    >
      <div className="grid gap-4 sm:grid-cols-2">
        <PdfLengthInput
          label={t("pdfProfile.editor.page.width")}
          value={document.page.width}
          onChange={(width) => onChange(withPage(document, { width }))}
          defaultUnit="mm"
          testId="pdf-profile-page-width"
        />
        <PdfLengthInput
          label={t("pdfProfile.editor.page.height")}
          value={document.page.height}
          onChange={(height) => onChange(withPage(document, { height }))}
          defaultUnit="mm"
          testId="pdf-profile-page-height"
        />

        <div className="space-y-1.5">
          <Label htmlFor={fontId}>{t("pdfProfile.editor.page.fontFamily")}</Label>
          <Select
            id={fontId}
            data-testid="pdf-profile-font-family"
            value={fontValue}
            onChange={(event) => {
              const value = event.target.value;
              if (value === CUSTOM_FONT) {
                setCustomFont(true);
                return;
              }
              setCustomFont(false);
              onChange(withRender(document, { font_family: value }));
            }}
          >
            {FONT_CHOICES.map((font) => (
              <option key={font} value={font}>
                {font}
              </option>
            ))}
            <option value={CUSTOM_FONT}>{t("pdfProfile.editor.page.fontFamilyCustom")}</option>
          </Select>
          {customFont && (
            <Input
              aria-label={t("pdfProfile.editor.page.customFont")}
              value={renderSettings.font_family}
              onChange={(event) =>
                onChange(withRender(document, { font_family: event.target.value }))
              }
              placeholder="EB Garamond"
            />
          )}
        </div>

        <PdfLengthInput
          label={t("pdfProfile.editor.page.fontSize")}
          value={renderSettings.font_size}
          onChange={(font_size) => onChange(withRender(document, { font_size }))}
          defaultUnit="pt"
          testId="pdf-profile-font-size"
        />

        <div className="space-y-1.5 sm:col-span-2">
          <div className="flex items-center justify-between gap-2">
            <Label htmlFor={spacingId}>{t("pdfProfile.editor.page.lineSpacing")}</Label>
            <span className="text-xs tabular-nums text-muted-foreground">
              {renderSettings.line_spacing.toFixed(2)}×
            </span>
          </div>
          <div className="flex items-center gap-3">
            <input
              id={spacingId}
              type="range"
              min={MIN_LINE_SPACING}
              max={MAX_LINE_SPACING}
              step={0.05}
              value={renderSettings.line_spacing}
              onChange={(event) =>
                onChange(
                  withRender(document, { line_spacing: Number(event.target.value) })
                )
              }
              className="h-1.5 w-full cursor-pointer accent-primary"
              data-testid="pdf-profile-line-spacing"
            />
            <Input
              type="number"
              min={MIN_LINE_SPACING}
              max={MAX_LINE_SPACING}
              step={0.05}
              value={renderSettings.line_spacing}
              aria-label={t("pdfProfile.editor.page.lineSpacing")}
              onChange={(event) =>
                onChange(
                  withRender(document, { line_spacing: Number(event.target.value) })
                )
              }
              className="w-24"
            />
          </div>
        </div>

        <label className="flex items-start justify-between gap-3 rounded-lg border border-border/60 p-3 sm:col-span-2">
          <span className="space-y-0.5">
            <span className="block text-sm font-medium">
              {t("pdfProfile.editor.page.justified")}
            </span>
            <span className="block text-xs text-muted-foreground">
              {t("pdfProfile.editor.page.justifiedHint")}
            </span>
          </span>
          <Switch
            checked={renderSettings.justified}
            onCheckedChange={(justified) =>
              onChange(withRender(document, { justified }))
            }
            aria-label={t("pdfProfile.editor.page.justified")}
            data-testid="pdf-profile-justified"
          />
        </label>
      </div>
    </PdfProfileSection>
  );
}
