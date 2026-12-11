import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChevronDown, Wrench } from "lucide-react";
import type { PdfProfileDocument } from "../bindings";
import { ENGINE_CHOICES, render, withRender } from "../pdfProfileForm";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { Label } from "./ui/label";
import { Select } from "./ui/select";
import { Switch } from "./ui/switch";

const CUSTOM_ENGINE = "__custom";

interface PdfProfileAdvancedSectionProps {
  document: PdfProfileDocument;
  onChange: (document: PdfProfileDocument) => void;
}

export function PdfProfileAdvancedSection({
  document,
  onChange,
}: PdfProfileAdvancedSectionProps) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [customEngine, setCustomEngine] = useState(
    () => !ENGINE_CHOICES.includes(render(document).pdf_engine)
  );
  const panelId = useId();
  const settings = render(document);

  useEffect(() => {
    if (ENGINE_CHOICES.includes(settings.pdf_engine)) {
      setCustomEngine(false);
    }
  }, [settings.pdf_engine]);

  return (
    <section
      className="rounded-xl border border-border/70 bg-card/40 p-4 shadow-sm"
      data-testid="pdf-profile-advanced-section"
    >
      <Button
        type="button"
        variant="ghost"
        className="h-auto w-full justify-start gap-3 p-0 hover:bg-transparent"
        aria-expanded={open}
        aria-controls={panelId}
        onClick={() => setOpen((value) => !value)}
        data-testid="pdf-profile-advanced-toggle"
      >
        <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground">
          <Wrench className="h-4 w-4" />
        </span>
        <span className="flex-1 space-y-0.5 text-left">
          <span className="block text-sm font-semibold">
            {t("pdfProfile.editor.advanced.title")}
          </span>
          <span className="block text-xs font-normal text-muted-foreground">
            {t("pdfProfile.editor.advanced.description")}
          </span>
        </span>
        <ChevronDown
          className={`h-4 w-4 text-muted-foreground transition-transform ${open ? "rotate-180" : ""}`}
        />
      </Button>

      {open && (
        <div id={panelId} className="mt-4 space-y-4 border-t border-border/60 pt-4">
          <label className="flex items-start justify-between gap-3 rounded-lg border border-border/60 p-3">
            <span className="space-y-0.5">
              <span className="block text-sm font-medium">
                {t("pdfProfile.editor.advanced.enabled")}
              </span>
              <span className="block text-xs text-muted-foreground">
                {t("pdfProfile.editor.advanced.enabledHint")}
              </span>
            </span>
            <Switch
              checked={settings.enabled}
              onCheckedChange={(enabled) => onChange(withRender(document, { enabled }))}
              aria-label={t("pdfProfile.editor.advanced.enabled")}
              data-testid="pdf-profile-enabled"
            />
          </label>

          <div className="space-y-1.5">
            <Label htmlFor="pdf-profile-engine">
              {t("pdfProfile.editor.advanced.engine")}
            </Label>
            <Select
              id="pdf-profile-engine"
              value={customEngine ? CUSTOM_ENGINE : settings.pdf_engine}
              onChange={(event) => {
                const value = event.target.value;
                if (value === CUSTOM_ENGINE) {
                  setCustomEngine(true);
                  return;
                }
                setCustomEngine(false);
                onChange(withRender(document, { pdf_engine: value }));
              }}
              data-testid="pdf-profile-engine"
            >
              {ENGINE_CHOICES.map((engine) => (
                <option key={engine} value={engine}>
                  {engine}
                </option>
              ))}
              <option value={CUSTOM_ENGINE}>
                {t("pdfProfile.editor.advanced.engineCustom")}
              </option>
            </Select>
            {customEngine && (
              <Input
                aria-label={t("pdfProfile.editor.advanced.engineCustom")}
                value={settings.pdf_engine}
                onChange={(event) =>
                  onChange(withRender(document, { pdf_engine: event.target.value }))
                }
              />
            )}
          </div>

          <div className="space-y-2">
            <Label>{t("pdfProfile.editor.advanced.identifier")}</Label>
            <div className="grid gap-2 sm:grid-cols-2">
              <Button
                type="button"
                variant={document.identifier_display === "simple" ? "secondary" : "outline"}
                aria-pressed={document.identifier_display === "simple"}
                onClick={() =>
                  onChange({ ...document, identifier_display: "simple" })
                }
              >
                {t("pdfProfile.editor.advanced.identifierSimple")}
              </Button>
              <Button
                type="button"
                variant={
                  document.identifier_display === "biblioteca_nationala_romaniei"
                    ? "secondary"
                    : "outline"
                }
                aria-pressed={document.identifier_display === "biblioteca_nationala_romaniei"}
                onClick={() =>
                  onChange({
                    ...document,
                    identifier_display: "biblioteca_nationala_romaniei",
                  })
                }
              >
                {t("pdfProfile.editor.advanced.identifierBibliographic")}
              </Button>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
