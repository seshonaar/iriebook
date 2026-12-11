import { useTranslation } from "react-i18next";
import { ArrowDown, ArrowUp, Heading1, Plus, Trash2 } from "lucide-react";
import type { PdfProfileDocument, PdfProfileTitlePageLine } from "../bindings";
import { titlePage, withTitleLines } from "../pdfProfileForm";
import { PdfProfileSection } from "./PdfProfileSection";
import { Button } from "./ui/button";
import { Input } from "./ui/input";

interface PdfProfileTitlePageSectionProps {
  document: PdfProfileDocument;
  onChange: (document: PdfProfileDocument) => void;
}

export function PdfProfileTitlePageSection({
  document,
  onChange,
}: PdfProfileTitlePageSectionProps) {
  const { t } = useTranslation();
  const lines = titlePage(document).bottom_lines ?? [];

  const replace = (next: PdfProfileTitlePageLine[]) =>
    onChange(withTitleLines(document, next));

  const move = (index: number, direction: -1 | 1) => {
    const target = index + direction;
    if (target < 0 || target >= lines.length) {
      return;
    }
    const next = [...lines];
    [next[index], next[target]] = [next[target], next[index]];
    replace(next);
  };

  return (
    <PdfProfileSection
      icon={Heading1}
      title={t("pdfProfile.editor.titlePage.title")}
      description={t("pdfProfile.editor.titlePage.description")}
      testId="pdf-profile-title-page-section"
    >
      <div className="space-y-2">
        {lines.length === 0 && (
          <p className="rounded-lg border border-dashed border-border/70 p-3 text-xs text-muted-foreground">
            {t("pdfProfile.editor.titlePage.empty")}
          </p>
        )}

        {lines.map((line, index) => (
          <div key={index} className="flex items-center gap-2">
            <span className="w-5 shrink-0 text-center text-xs tabular-nums text-muted-foreground">
              {index + 1}
            </span>
            <Input
              value={line.text}
              aria-label={`${t("pdfProfile.editor.titlePage.line")} ${index + 1}`}
              placeholder={t("pdfProfile.editor.titlePage.placeholder")}
              onChange={(event) => {
                const next = [...lines];
                next[index] = { ...line, text: event.target.value };
                replace(next);
              }}
              data-testid={`pdf-profile-title-line-${index}`}
            />
            <Button
              type="button"
              variant="ghost"
              size="icon"
              aria-label={`${t("pdfProfile.editor.titlePage.moveUp")} ${index + 1}`}
              title={t("pdfProfile.editor.titlePage.moveUp")}
              disabled={index === 0}
              onClick={() => move(index, -1)}
            >
              <ArrowUp className="h-4 w-4" />
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="icon"
              aria-label={`${t("pdfProfile.editor.titlePage.moveDown")} ${index + 1}`}
              title={t("pdfProfile.editor.titlePage.moveDown")}
              disabled={index === lines.length - 1}
              onClick={() => move(index, 1)}
            >
              <ArrowDown className="h-4 w-4" />
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="icon"
              aria-label={`${t("pdfProfile.editor.titlePage.remove")} ${index + 1}`}
              title={t("pdfProfile.editor.titlePage.remove")}
              onClick={() => replace(lines.filter((_, position) => position !== index))}
            >
              <Trash2 className="h-4 w-4" />
            </Button>
          </div>
        ))}

        <Button
          type="button"
          variant="outline"
          size="sm"
          onClick={() => replace([...lines, { text: "" }])}
          data-testid="pdf-profile-title-line-add"
        >
          <Plus className="mr-1.5 h-4 w-4" />
          {t("pdfProfile.editor.titlePage.add")}
        </Button>
      </div>
    </PdfProfileSection>
  );
}
