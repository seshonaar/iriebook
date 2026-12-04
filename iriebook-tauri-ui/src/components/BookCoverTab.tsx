import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "./ui/button";
import { CoverPanel } from "./CoverPanel";
import { ExistingCover } from "./ExistingCover";

type CoverSource = "design" | "existing";

interface BookCoverTabProps {
  bookPath: string;
  coverImagePath: string | null;
  onReplaceCover: () => void | Promise<void>;
  onAdopted?: (coverPath: string | null) => void;
}

/**
 * The book's Cover tab. The operator explicitly chooses how the EPUB cover is
 * supplied: compose one from a workspace design, or keep an image they already
 * have through the legacy replace-cover path.
 */
export function BookCoverTab({
  bookPath,
  coverImagePath,
  onReplaceCover,
  onAdopted,
}: BookCoverTabProps) {
  const { t } = useTranslation();
  const [source, setSource] = useState<CoverSource>("design");

  return (
    <div className="space-y-5" data-testid="cover-tab">
      <div
        className="inline-flex rounded-lg border bg-background p-1"
        role="group"
        aria-label={t("cover.source.label")}
      >
        <Button
          type="button"
          size="sm"
          variant={source === "design" ? "default" : "ghost"}
          aria-pressed={source === "design"}
          data-testid="cover-source-design"
          onClick={() => setSource("design")}
        >
          {t("cover.source.design")}
        </Button>
        <Button
          type="button"
          size="sm"
          variant={source === "existing" ? "default" : "ghost"}
          aria-pressed={source === "existing"}
          data-testid="cover-source-existing"
          onClick={() => setSource("existing")}
        >
          {t("cover.source.existing")}
        </Button>
      </div>

      {source === "design" ? (
        <CoverPanel key={bookPath} bookPath={bookPath} onAdopted={onAdopted} />
      ) : (
        <ExistingCover
          coverImagePath={coverImagePath}
          onReplaceCover={onReplaceCover}
        />
      )}
    </div>
  );
}
