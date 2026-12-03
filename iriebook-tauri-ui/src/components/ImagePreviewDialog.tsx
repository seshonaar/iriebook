import { useEffect, useRef, useState, type MouseEvent, type WheelEvent } from "react";
import { useTranslation } from "react-i18next";
import { Scan, ZoomIn, ZoomOut } from "lucide-react";
import { Dialog, DialogContent } from "./ui/dialog";

interface ImagePreviewDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  src: string;
  alt: string;
}

export function ImagePreviewDialog({
  open,
  onOpenChange,
  src,
  alt,
}: ImagePreviewDialogProps) {
  const { t } = useTranslation();
  const [zoom, setZoom] = useState(1);
  const [fitZoom, setFitZoom] = useState(1);
  const [isPanning, setIsPanning] = useState(false);
  const panStart = useRef<{ x: number; y: number; left: number; top: number } | null>(null);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const naturalSize = useRef<{ width: number; height: number } | null>(null);

  const canZoomOut = zoom > 0.5;
  const canZoomIn = zoom < 3;
  const scaledWidth = naturalSize.current ? naturalSize.current.width * zoom : undefined;
  const scaledHeight = naturalSize.current ? naturalSize.current.height * zoom : undefined;

  const computeFitZoom = (naturalWidth: number, naturalHeight: number) => {
    const container = containerRef.current;
    if (!container) return 1;
    const availableWidth = container.clientWidth;
    const availableHeight = container.clientHeight;
    if (!availableWidth || !availableHeight) return 1;
    return Math.min(1, availableWidth / naturalWidth, availableHeight / naturalHeight);
  };

  const handleZoomIn = () => {
    setZoom((current) => Math.min(3, Number((current + 0.2).toFixed(2))));
  };

  const handleZoomOut = () => {
    setZoom((current) => Math.max(0.5, Number((current - 0.2).toFixed(2))));
  };

  const handleResetZoom = () => {
    setZoom(fitZoom);
  };

  const handleWheel = (event: WheelEvent<HTMLDivElement>) => {
    event.preventDefault();
    const delta = event.deltaY > 0 ? -0.1 : 0.1;
    setZoom((current) => {
      const next = current + delta;
      return Math.min(3, Math.max(0.5, Number(next.toFixed(2))));
    });
  };

  const handleMouseDown = (event: MouseEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    if (!containerRef.current) return;
    setIsPanning(true);
    panStart.current = {
      x: event.clientX,
      y: event.clientY,
      left: containerRef.current.scrollLeft,
      top: containerRef.current.scrollTop,
    };
  };

  const handleMouseMove = (event: MouseEvent<HTMLDivElement>) => {
    if (!isPanning || !panStart.current || !containerRef.current) return;
    const deltaX = event.clientX - panStart.current.x;
    const deltaY = event.clientY - panStart.current.y;
    containerRef.current.scrollLeft = panStart.current.left - deltaX;
    containerRef.current.scrollTop = panStart.current.top - deltaY;
  };

  const handleMouseUp = () => {
    setIsPanning(false);
    panStart.current = null;
  };

  useEffect(() => {
    naturalSize.current = null;
    setZoom(1);
  }, [src]);

  useEffect(() => {
    if (!open) return;
    if (naturalSize.current) {
      const nextFitZoom = computeFitZoom(
        naturalSize.current.width,
        naturalSize.current.height
      );
      setFitZoom(nextFitZoom);
      setZoom(nextFitZoom);
    } else {
      setZoom(fitZoom);
    }
    setIsPanning(false);
    panStart.current = null;
  }, [open, fitZoom]);

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="w-[min(95vw,90vh)] max-w-[900px] max-h-[96vh] aspect-[2/3] p-0">
        <div className="absolute bottom-4 right-4 z-10 flex items-center gap-2">
          <button
            type="button"
            onClick={handleZoomOut}
            disabled={!canZoomOut}
            className="h-8 w-8 rounded-sm text-lg leading-none opacity-70 ring-offset-background transition-opacity hover:opacity-100 focus:outline-none focus:ring-2 focus:ring-ring focus:ring-offset-2 disabled:pointer-events-none disabled:opacity-40"
            aria-label={t("books.viewer.zoomOut")}
            title={t("books.viewer.zoomOut")}
          >
            <ZoomOut className="h-4 w-4" />
          </button>
          <button
            type="button"
            onClick={handleResetZoom}
            className="h-8 w-8 rounded-sm text-lg leading-none opacity-70 ring-offset-background transition-opacity hover:opacity-100 focus:outline-none focus:ring-2 focus:ring-ring focus:ring-offset-2 disabled:pointer-events-none disabled:opacity-40"
            aria-label={t("books.viewer.zoomReset")}
            title={t("books.viewer.zoomReset")}
          >
            <Scan className="h-4 w-4" />
          </button>
          <button
            type="button"
            onClick={handleZoomIn}
            disabled={!canZoomIn}
            className="h-8 w-8 rounded-sm text-lg leading-none opacity-70 ring-offset-background transition-opacity hover:opacity-100 focus:outline-none focus:ring-2 focus:ring-ring focus:ring-offset-2 disabled:pointer-events-none disabled:opacity-40"
            aria-label={t("books.viewer.zoomIn")}
            title={t("books.viewer.zoomIn")}
          >
            <ZoomIn className="h-4 w-4" />
          </button>
        </div>
        <div
          ref={containerRef}
          className={`relative h-full w-full overflow-auto ${isPanning ? "cursor-grabbing" : "cursor-grab"}`}
          onWheel={handleWheel}
          onMouseDown={handleMouseDown}
          onMouseMove={handleMouseMove}
          onMouseUp={handleMouseUp}
          onMouseLeave={handleMouseUp}
        >
          <div className="w-fit h-fit">
            <img
              src={src}
              alt={alt}
              className="block select-none max-w-none max-h-none"
              draggable={false}
              onLoad={(event) => {
                const { naturalWidth, naturalHeight } = event.currentTarget;
                if (!naturalWidth || !naturalHeight) return;
                naturalSize.current = { width: naturalWidth, height: naturalHeight };
                const nextFitZoom = computeFitZoom(naturalWidth, naturalHeight);
                setFitZoom(nextFitZoom);
                setZoom(nextFitZoom);
              }}
              style={{
                width: scaledWidth ? `${scaledWidth}px` : undefined,
                height: scaledHeight ? `${scaledHeight}px` : undefined,
                maxWidth: "none",
                maxHeight: "none",
              }}
            />
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
