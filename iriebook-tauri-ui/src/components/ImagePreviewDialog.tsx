import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type MouseEvent,
} from "react";
import { useTranslation } from "react-i18next";
import { Scan, ZoomIn, ZoomOut } from "lucide-react";
import { Dialog, DialogContent } from "./ui/dialog";

const MIN_ZOOM = 0.1;
const MAX_ZOOM = 4;
const ZOOM_STEP = 1.2;

function clampZoom(value: number): number {
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Number(value.toFixed(3))));
}

interface ImagePreviewDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  src: string;
  alt: string;
}

interface NaturalSize {
  src: string;
  width: number;
  height: number;
}

interface ViewportSize {
  width: number;
  height: number;
}

export function ImagePreviewDialog({
  open,
  onOpenChange,
  src,
  alt,
}: ImagePreviewDialogProps) {
  const { t } = useTranslation();
  const [natural, setNatural] = useState<NaturalSize | null>(null);
  const [viewport, setViewport] = useState<ViewportSize>({ width: 0, height: 0 });
  // `null` means "fit to the viewport"; a number is a deliberate user zoom.
  const [zoom, setZoom] = useState<number | null>(null);
  const [isPanning, setIsPanning] = useState(false);
  const panStart = useRef<{ x: number; y: number; left: number; top: number } | null>(null);
  const scrollerRef = useRef<HTMLDivElement | null>(null);
  const previousSrc = useRef(src);

  // Reset per-image state only when the source really changes. Resetting from
  // a mount/open effect can land after the image's load event and throw away
  // the natural size, which used to leave the cover at full resolution.
  useLayoutEffect(() => {
    if (previousSrc.current === src) return;
    previousSrc.current = src;
    setNatural(null);
    setZoom(null);
  }, [src]);

  useEffect(() => {
    if (open) setZoom(null);
  }, [open]);

  const measured = natural && natural.src === src ? natural : null;

  const measureViewport = useCallback(() => {
    const element = scrollerRef.current;
    if (!element) return;
    const width = element.clientWidth;
    const height = element.clientHeight;
    setViewport((current) =>
      current.width === width && current.height === height ? current : { width, height }
    );
  }, []);

  useLayoutEffect(() => {
    if (!measured) return;
    setZoom(null);
    measureViewport();
  }, [measured, measureViewport]);

  useEffect(() => {
    if (!open) return;
    const element = scrollerRef.current;
    if (!element) return;

    measureViewport();
    const observer =
      typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measureViewport);
    observer?.observe(element);
    window.addEventListener("resize", measureViewport);

    return () => {
      observer?.disconnect();
      window.removeEventListener("resize", measureViewport);
    };
  }, [open, measureViewport]);

  const fitZoom =
    measured && viewport.width > 0 && viewport.height > 0
      ? Math.min(1, viewport.width / measured.width, viewport.height / measured.height)
      : 1;
  const effectiveZoom = zoom ?? fitZoom;

  const canZoomOut = effectiveZoom > MIN_ZOOM + 0.001;
  const canZoomIn = effectiveZoom < MAX_ZOOM - 0.001;

  const zoomBy = useCallback(
    (factor: number) => {
      setZoom((current) => clampZoom((current ?? fitZoom) * factor));
    },
    [fitZoom]
  );

  const handleZoomIn = () => zoomBy(ZOOM_STEP);
  const handleZoomOut = () => zoomBy(1 / ZOOM_STEP);
  const handleResetZoom = () => setZoom(null);

  useEffect(() => {
    if (!open) return;
    const element = scrollerRef.current;
    if (!element) return;

    // React attaches wheel listeners passively, so a synthetic `preventDefault`
    // is ignored. Keep the plain wheel for scrolling and use a native listener
    // for the ctrl/cmd gesture that we need to consume.
    const handleWheel = (event: WheelEvent) => {
      if (!event.ctrlKey && !event.metaKey) return;
      event.preventDefault();
      zoomBy(Math.exp(-event.deltaY * 0.002));
    };

    element.addEventListener("wheel", handleWheel, { passive: false });
    return () => element.removeEventListener("wheel", handleWheel);
  }, [open, zoomBy]);

  const handleMouseDown = (event: MouseEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    const element = scrollerRef.current;
    if (!element) return;
    setIsPanning(true);
    panStart.current = {
      x: event.clientX,
      y: event.clientY,
      left: element.scrollLeft,
      top: element.scrollTop,
    };
  };

  const handleMouseMove = (event: MouseEvent<HTMLDivElement>) => {
    if (!isPanning || !panStart.current || !scrollerRef.current) return;
    const deltaX = event.clientX - panStart.current.x;
    const deltaY = event.clientY - panStart.current.y;
    scrollerRef.current.scrollLeft = panStart.current.left - deltaX;
    scrollerRef.current.scrollTop = panStart.current.top - deltaY;
  };

  const handleMouseUp = () => {
    setIsPanning(false);
    panStart.current = null;
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="h-[96vh] w-[min(95vw,64vh)] max-w-none overflow-hidden p-0"
        closeButtonClassName="z-20 rounded-md border border-border bg-background/95 p-1.5 text-foreground opacity-100 shadow-lg backdrop-blur hover:bg-accent"
      >
        <div
          ref={scrollerRef}
          data-testid="image-preview-viewport"
          className={`absolute inset-0 overflow-auto overscroll-contain ${
            isPanning ? "cursor-grabbing" : "cursor-grab"
          }`}
          onMouseDown={handleMouseDown}
          onMouseMove={handleMouseMove}
          onMouseUp={handleMouseUp}
          onMouseLeave={handleMouseUp}
        >
          <div className="flex h-max min-h-full w-max min-w-full items-center justify-center">
            <img
              src={src}
              alt={alt}
              className="block select-none"
              draggable={false}
              onLoad={(event) => {
                const image = event.currentTarget;
                if (!image.naturalWidth || !image.naturalHeight) return;
                setNatural({
                  src,
                  width: image.naturalWidth,
                  height: image.naturalHeight,
                });
                measureViewport();
              }}
              style={
                measured
                  ? {
                      width: `${measured.width * effectiveZoom}px`,
                      height: `${measured.height * effectiveZoom}px`,
                      maxWidth: "none",
                      maxHeight: "none",
                    }
                  : { maxWidth: "100%", maxHeight: "100%", opacity: 0 }
              }
            />
          </div>
        </div>
        <div
          data-testid="image-preview-controls"
          className="absolute bottom-3 right-3 z-20 flex items-center gap-1 rounded-md border border-border bg-background/95 p-1 text-foreground shadow-lg backdrop-blur"
        >
          <button
            type="button"
            data-testid="image-preview-zoom-out"
            onClick={handleZoomOut}
            disabled={!canZoomOut}
            className="inline-flex h-8 w-8 items-center justify-center rounded-sm opacity-80 transition-opacity hover:bg-accent hover:opacity-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-40"
            aria-label={t("books.viewer.zoomOut")}
            title={t("books.viewer.zoomOut")}
          >
            <ZoomOut className="h-4 w-4" />
          </button>
          <button
            type="button"
            data-testid="image-preview-reset"
            onClick={handleResetZoom}
            className="inline-flex h-8 w-8 items-center justify-center rounded-sm opacity-80 transition-opacity hover:bg-accent hover:opacity-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-40"
            aria-label={t("books.viewer.zoomReset")}
            title={t("books.viewer.zoomReset")}
          >
            <Scan className="h-4 w-4" />
          </button>
          <button
            type="button"
            data-testid="image-preview-zoom-in"
            onClick={handleZoomIn}
            disabled={!canZoomIn}
            className="inline-flex h-8 w-8 items-center justify-center rounded-sm opacity-80 transition-opacity hover:bg-accent hover:opacity-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-40"
            aria-label={t("books.viewer.zoomIn")}
            title={t("books.viewer.zoomIn")}
          >
            <ZoomIn className="h-4 w-4" />
          </button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
