import type { PdfProfileDocument } from "../bindings";
import { PdfProfileAdvancedSection } from "./PdfProfileAdvancedSection";
import { PdfProfileCopyrightSection } from "./PdfProfileCopyrightSection";
import { PdfProfileMarginsSection } from "./PdfProfileMarginsSection";
import { PdfProfilePreview } from "./PdfProfilePreview";
import { PdfProfileTextSection } from "./PdfProfileTextSection";
import { PdfProfileTitlePageSection } from "./PdfProfileTitlePageSection";

interface PdfProfileEditorProps {
  document: PdfProfileDocument;
  onChange: (document: PdfProfileDocument) => void;
  bookAuthor?: string;
  bookTitle?: string;
}

/** The friendly form: concerns as cards on the left, paper preview on the right. */
export function PdfProfileEditor({
  document,
  onChange,
  bookAuthor,
  bookTitle,
}: PdfProfileEditorProps) {
  return (
    <div
      className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_17rem]"
      data-testid="pdf-profile-editor"
    >
      <div className="space-y-4">
        <PdfProfileTextSection document={document} onChange={onChange} />
        <PdfProfileMarginsSection document={document} onChange={onChange} />
        <PdfProfileTitlePageSection document={document} onChange={onChange} />
        <PdfProfileCopyrightSection
          document={document}
          onChange={onChange}
          bookAuthor={bookAuthor}
          bookTitle={bookTitle}
        />
        <PdfProfileAdvancedSection document={document} onChange={onChange} />
      </div>
      <PdfProfilePreview document={document} />
    </div>
  );
}
