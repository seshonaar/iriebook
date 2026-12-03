import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { convertFileSrc } from "@tauri-apps/api/core";
import { commands } from "../bindings";
import { useAppContext } from "../contexts/AppContext";
import { setCoverStatus } from "../contexts/actions";
import { ImagePreviewDialog } from "./ImagePreviewDialog";

interface CoverImageProps {
  coverImagePath: string | null;
  onReplaceCover: () => void;
}

export function CoverImage({
  coverImagePath,
  onReplaceCover,
}: CoverImageProps) {
  const { t } = useTranslation();
  const { state, dispatch } = useAppContext();
  const [isPreviewOpen, setIsPreviewOpen] = useState(false);

  // Get the cover status from context
  const status = coverImagePath ? state.coverStatus[coverImagePath] : undefined;

  // Trigger initial load if not started
  useEffect(() => {
    if (!coverImagePath) return;
    if (status) return; // Already have a status (loading, ready, or error)

    // Start loading
    dispatch(setCoverStatus(coverImagePath, { type: "loading" }));

    commands.loadCoverImage(coverImagePath).then((result) => {
      if (result.status === "ok") {
        dispatch(setCoverStatus(coverImagePath, result.data));
      } else {
        dispatch(setCoverStatus(coverImagePath, { type: "error", message: result.error }));
      }
    });
  }, [coverImagePath, status, dispatch]);

  // Determine loading state
  const isLoading = !status || status.type === "loading" || status.type === "not_started";
  const hasError = status?.type === "error";
  const isReady = status?.type === "ready";
  const dataUrl = isReady ? status.data_url : null;
  const errorMessage = hasError ? status.message : (coverImagePath ? null : t('books.viewer.noCover'));
  const previewSrc = coverImagePath ? convertFileSrc(coverImagePath) : null;

  const handleCoverClick = () => {
    if (!coverImagePath || hasError) {
      onReplaceCover();
      return;
    }

    setIsPreviewOpen(true);
  };

  return (
    <div className="flex flex-col items-center gap-2">
      <div
        className="relative w-[200px] h-[300px] border-2 border-border rounded-lg overflow-hidden cursor-pointer hover:border-primary transition-colors bg-muted"
        onClick={handleCoverClick}
      >
        {isLoading && coverImagePath && (
          <div className="absolute inset-0 flex items-center justify-center bg-muted">
            <div className="text-muted-foreground">{t('common.labels.loading')}</div>
          </div>
        )}
        {(errorMessage || !coverImagePath) && !isLoading && !dataUrl && (
          <div className="absolute inset-0 flex flex-col items-center justify-center bg-muted p-4">
            <div className="text-muted-foreground text-center text-sm">
              {t('books.viewer.noCoverImage')}
            </div>
            <div className="text-xs text-muted-foreground mt-2">
              {t('books.viewer.clickToAdd')}
            </div>
          </div>
        )}
        {dataUrl && (
          <img
            src={dataUrl}
            alt={t('books.viewer.coverAlt')}
            className="w-full h-full object-contain"
          />
        )}
      </div>
      {previewSrc && (
        <ImagePreviewDialog
          open={isPreviewOpen}
          onOpenChange={setIsPreviewOpen}
          src={previewSrc}
          alt={t('books.viewer.coverAlt')}
        />
      )}
    </div>
  );
}
