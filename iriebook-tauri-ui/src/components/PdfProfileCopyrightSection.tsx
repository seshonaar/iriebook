import { useTranslation } from "react-i18next";
import { BadgeCheck, Landmark } from "lucide-react";
import type { CopyrightRenderingConfig, PdfProfileDocument } from "../bindings";
import { copyright, withCopyright } from "../pdfProfileForm";
import { PdfProfileSection } from "./PdfProfileSection";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { Label } from "./ui/label";

interface PdfProfileCopyrightSectionProps {
  document: PdfProfileDocument;
  onChange: (document: PdfProfileDocument) => void;
  bookAuthor?: string;
  bookTitle?: string;
}

export function PdfProfileCopyrightSection({
  document,
  onChange,
  bookAuthor,
  bookTitle,
}: PdfProfileCopyrightSectionProps) {
  const { t } = useTranslation();
  const current = copyright(document);
  const isBibliographic = current.type === "biblioteca_nationala_romaniei";

  const switchTo = (next: CopyrightRenderingConfig) => onChange(withCopyright(document, next));

  const field = (
    key: "author_heading" | "title" | "title_suffix" | "isbn" | "catalog_number"
  ) => (value: string) => {
    if (!isBibliographic) {
      return;
    }
    switchTo({ ...current, [key]: value });
  };

  return (
    <PdfProfileSection
      icon={isBibliographic ? Landmark : BadgeCheck}
      title={t("pdfProfile.editor.copyright.title")}
      description={t("pdfProfile.editor.copyright.description")}
      testId="pdf-profile-copyright-section"
    >
      <div className="space-y-4">
        <div className="grid gap-2 sm:grid-cols-2">
          <Button
            type="button"
            variant={isBibliographic ? "outline" : "secondary"}
            className="h-auto flex-col items-start gap-1 p-3 text-left"
            aria-pressed={!isBibliographic}
            onClick={() => switchTo({ type: "standard" })}
            data-testid="pdf-profile-copyright-standard"
          >
            <span className="text-sm font-medium">
              {t("pdfProfile.editor.copyright.standard")}
            </span>
            <span className="text-xs font-normal text-muted-foreground">
              {t("pdfProfile.editor.copyright.standardHint")}
            </span>
          </Button>
          <Button
            type="button"
            variant={isBibliographic ? "secondary" : "outline"}
            className="h-auto flex-col items-start gap-1 p-3 text-left"
            aria-pressed={isBibliographic}
            onClick={() =>
              switchTo(
                isBibliographic
                  ? current
                  : {
                      type: "biblioteca_nationala_romaniei",
                      author_heading: bookAuthor?.toUpperCase() ?? "",
                      title: bookTitle ?? "",
                      title_suffix: "",
                      isbn: "",
                      catalog_number: "",
                    }
              )
            }
            data-testid="pdf-profile-copyright-bibliographic"
          >
            <span className="text-sm font-medium">
              {t("pdfProfile.editor.copyright.bibliographic")}
            </span>
            <span className="text-xs font-normal text-muted-foreground">
              {t("pdfProfile.editor.copyright.bibliographicHint")}
            </span>
          </Button>
        </div>

        {isBibliographic && (
          <div className="grid gap-4 sm:grid-cols-2">
            <div className="space-y-1.5">
              <Label htmlFor="pdf-profile-author-heading">
                {t("pdfProfile.editor.copyright.authorHeading")}
              </Label>
              <Input
                id="pdf-profile-author-heading"
                value={current.author_heading}
                onChange={(event) => field("author_heading")(event.target.value)}
                placeholder="Doe, Jane"
              />
              <p className="text-xs text-muted-foreground">
                {t("pdfProfile.editor.copyright.authorHeadingHint")}
              </p>
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="pdf-profile-record-title">
                {t("pdfProfile.editor.copyright.recordTitle")}
              </Label>
              <Input
                id="pdf-profile-record-title"
                value={current.title}
                onChange={(event) => field("title")(event.target.value)}
              />
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="pdf-profile-title-suffix">
                {t("pdfProfile.editor.copyright.suffix")}
              </Label>
              <Input
                id="pdf-profile-title-suffix"
                value={current.title_suffix}
                onChange={(event) => field("title_suffix")(event.target.value)}
                placeholder=" / Jane Doe"
              />
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="pdf-profile-isbn">
                {t("pdfProfile.editor.copyright.isbn")}
              </Label>
              <Input
                id="pdf-profile-isbn"
                value={current.isbn}
                onChange={(event) => field("isbn")(event.target.value)}
                placeholder="978-0-00-000000-2"
              />
              <p className="text-xs text-muted-foreground">
                {t("pdfProfile.editor.copyright.isbnHint")}
              </p>
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="pdf-profile-catalog">
                {t("pdfProfile.editor.copyright.catalog")}
              </Label>
              <Input
                id="pdf-profile-catalog"
                value={current.catalog_number}
                onChange={(event) => field("catalog_number")(event.target.value)}
                placeholder="821.0"
              />
            </div>
          </div>
        )}
      </div>
    </PdfProfileSection>
  );
}
