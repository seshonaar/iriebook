import { useTranslation } from "react-i18next";
import { Frame } from "lucide-react";
import type { PdfProfileDocument } from "../bindings";
import { render, withRender } from "../pdfProfileForm";
import { PdfLengthInput } from "./PdfLengthInput";
import { PdfProfileSection } from "./PdfProfileSection";

interface PdfProfileMarginsSectionProps {
  document: PdfProfileDocument;
  onChange: (document: PdfProfileDocument) => void;
}

export function PdfProfileMarginsSection({
  document,
  onChange,
}: PdfProfileMarginsSectionProps) {
  const { t } = useTranslation();
  const renderSettings = render(document);

  const margin = (field: "inner_margin" | "outer_margin" | "top_margin" | "bottom_margin") =>
    (value: string) => onChange(withRender(document, { [field]: value }));

  return (
    <PdfProfileSection
      icon={Frame}
      title={t("pdfProfile.editor.margins.title")}
      description={t("pdfProfile.editor.margins.description")}
      testId="pdf-profile-margins-section"
    >
      <div className="grid gap-4 sm:grid-cols-2">
        <PdfLengthInput
          label={t("pdfProfile.editor.margins.inner")}
          value={renderSettings.inner_margin}
          onChange={margin("inner_margin")}
          defaultUnit="cm"
          testId="pdf-profile-inner-margin"
        />
        <PdfLengthInput
          label={t("pdfProfile.editor.margins.outer")}
          value={renderSettings.outer_margin}
          onChange={margin("outer_margin")}
          defaultUnit="cm"
          testId="pdf-profile-outer-margin"
        />
        <PdfLengthInput
          label={t("pdfProfile.editor.margins.top")}
          value={renderSettings.top_margin}
          onChange={margin("top_margin")}
          defaultUnit="cm"
          testId="pdf-profile-top-margin"
        />
        <PdfLengthInput
          label={t("pdfProfile.editor.margins.bottom")}
          value={renderSettings.bottom_margin}
          onChange={margin("bottom_margin")}
          defaultUnit="cm"
          testId="pdf-profile-bottom-margin"
        />
      </div>
    </PdfProfileSection>
  );
}
