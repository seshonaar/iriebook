import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "./ui/button";
import { CoverImage } from "./CoverImage";

interface ExistingCoverProps {
  coverImagePath: string | null;
  onReplaceCover: () => void | Promise<void>;
}

/**
 * The legacy cover path: the operator already has a finished front image and
 * only needs to replace the book's cover.jpg. Design and print-wrap tooling
 * stays under the Design here path.
 */
export function ExistingCover({
  coverImagePath,
  onReplaceCover,
}: ExistingCoverProps) {
  const { t } = useTranslation();
  const [replacing, setReplacing] = useState(false);

  const replace = async () => {
    if (replacing) return;
    setReplacing(true);
    try {
      await onReplaceCover();
    } finally {
      setReplacing(false);
    }
  };

  return (
    <section className="space-y-4" data-testid="cover-existing">
      <div className="space-y-1">
        <h3 className="text-sm font-semibold">{t("cover.existing.title")}</h3>
        <p className="max-w-2xl text-sm text-muted-foreground">
          {t("cover.existing.hint")}
        </p>
      </div>

      <div className="flex flex-wrap items-start gap-4">
        <CoverImage
          coverImagePath={coverImagePath}
          onReplaceCover={() => void replace()}
        />
        <div className="space-y-2">
          <Button
            type="button"
            variant="outline"
            size="sm"
            data-testid="cover-change-image"
            disabled={replacing}
            onClick={() => void replace()}
          >
            {replacing
              ? t("cover.existing.replacing")
              : t("cover.existing.change")}
          </Button>
          <p className="max-w-sm text-xs text-muted-foreground">
            {coverImagePath
              ? t("cover.existing.selected")
              : t("cover.existing.none")}
          </p>
        </div>
      </div>
    </section>
  );
}
