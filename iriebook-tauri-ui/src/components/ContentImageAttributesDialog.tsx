import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type {
  ContentImageAnchor,
  ContentImageChapterOption,
  ContentImageLayoutSettings,
  ContentImagePageContainer,
  ContentImagePageFill,
  ContentImagePlacement,
} from "../bindings";
import { Button } from "./ui/button";
import { Checkbox } from "./ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "./ui/dialog";
import { Input } from "./ui/input";
import { Label } from "./ui/label";

const ANCHOR_OPTIONS: Array<{ value: ContentImageAnchor; labelKey: string }> = [
  { value: "top-left", labelKey: "contentImages.attributesDialog.anchorOptions.topLeft" },
  { value: "top-center", labelKey: "contentImages.attributesDialog.anchorOptions.topCenter" },
  { value: "top-right", labelKey: "contentImages.attributesDialog.anchorOptions.topRight" },
  { value: "middle-left", labelKey: "contentImages.attributesDialog.anchorOptions.middleLeft" },
  { value: "center", labelKey: "contentImages.attributesDialog.anchorOptions.center" },
  { value: "middle-right", labelKey: "contentImages.attributesDialog.anchorOptions.middleRight" },
  { value: "bottom-left", labelKey: "contentImages.attributesDialog.anchorOptions.bottomLeft" },
  { value: "bottom-center", labelKey: "contentImages.attributesDialog.anchorOptions.bottomCenter" },
  { value: "bottom-right", labelKey: "contentImages.attributesDialog.anchorOptions.bottomRight" },
];

type PlacementKind = "none" | "after-dedication" | "before-chapter";

interface ContentImageAttributesDialogProps {
  open: boolean;
  imagePath: string;
  initialSettings: ContentImageLayoutSettings | null;
  chapters: ContentImageChapterOption[];
  hasDedication: boolean;
  busy: boolean;
  error: string | null;
  onCancel: () => void;
  onSubmit: (settings: ContentImageLayoutSettings) => void;
}

export function ContentImageAttributesDialog({
  open,
  imagePath,
  initialSettings,
  chapters,
  hasDedication,
  busy,
  error,
  onCancel,
  onSubmit,
}: ContentImageAttributesDialogProps) {
  const { t } = useTranslation();
  const [description, setDescription] = useState("");
  const [width, setWidth] = useState("");
  const [height, setHeight] = useState("");
  const [anchor, setAnchor] = useState<ContentImageAnchor>("center");
  const [pageBreak, setPageBreak] = useState(false);
  const [pageContainer, setPageContainer] =
    useState<ContentImagePageContainer>("full-page");
  const [pageFill, setPageFill] = useState<ContentImagePageFill>("crop");
  const [placementKind, setPlacementKind] = useState<PlacementKind>("none");
  const [placementChapterOrdinal, setPlacementChapterOrdinal] = useState<number | null>(null);

  useEffect(() => {
    if (!open) return;
    const placement = initialSettings?.placement ?? null;
    setDescription(initialSettings?.description ?? "");
    setWidth(initialSettings?.width ?? "");
    setHeight(initialSettings?.height ?? "");
    setAnchor(initialSettings?.anchor ?? "center");
    setPageBreak(initialSettings?.page_break ?? false);
    setPageContainer(initialSettings?.page_container ?? "full-page");
    setPageFill(initialSettings?.page_fill ?? "crop");
    setPlacementKind(placement?.slot ?? "none");
    setPlacementChapterOrdinal(
      placement?.slot === "before-chapter"
        ? placement.chapter
        : (chapters[0]?.ordinal ?? null)
    );
  }, [open, initialSettings, chapters]);

  const missingStoredChapter =
    placementKind === "before-chapter" &&
    initialSettings?.placement?.slot === "before-chapter" &&
    placementChapterOrdinal === initialSettings.placement.chapter &&
    !chapters.some((chapter) => chapter.ordinal === placementChapterOrdinal)
      ? initialSettings.placement
      : null;

  return (
    <Dialog
      open={open}
      onOpenChange={(nextOpen) => {
        if (!nextOpen && !busy) onCancel();
      }}
    >
      <DialogContent
        className="max-h-[85vh] overflow-y-auto"
        data-testid="content-image-attributes-dialog"
        data-image={imagePath}
      >
        <form
          className="space-y-4"
          onSubmit={(event) => {
            event.preventDefault();
            if (busy) return;
            let placement: ContentImagePlacement | null = null;
            if (placementKind === "after-dedication") {
              placement = { slot: "after-dedication" };
            } else if (placementKind === "before-chapter") {
              const selected = chapters.find(
                (chapter) => chapter.ordinal === placementChapterOrdinal
              );
              if (selected) {
                placement = {
                  slot: "before-chapter",
                  chapter: selected.ordinal,
                  title: selected.title,
                };
              } else if (
                initialSettings?.placement?.slot === "before-chapter" &&
                placementChapterOrdinal === initialSettings.placement.chapter
              ) {
                placement = initialSettings.placement;
              }
            }
            const fullPage = pageBreak && pageContainer === "full-page";
            const printable = pageBreak && pageContainer === "printable-area";
            onSubmit({
              description,
              width,
              height,
              anchor: printable ? anchor : "center",
              page_break: pageBreak,
              page_container: printable ? "printable-area" : "full-page",
              page_fill: fullPage ? pageFill : null,
              placement,
            });
          }}
        >
          <DialogHeader>
            <DialogTitle>{t("contentImages.attributesDialog.title")}</DialogTitle>
          </DialogHeader>
          <div className="space-y-3">
            {error && (
              <p
                className="rounded border border-destructive/40 bg-destructive/10 p-2 text-sm text-destructive"
                data-testid="content-image-attributes-error"
                role="alert"
              >
                {error}
              </p>
            )}
            <div className="space-y-2">
              <Label htmlFor="content-image-attributes-description">
                {t("contentImages.attributesDialog.descriptionLabel")}
              </Label>
              <Input
                id="content-image-attributes-description"
                data-testid="content-image-attributes-description"
                autoFocus
                placeholder={t("contentImages.attributesDialog.descriptionPlaceholder")}
                value={description}
                disabled={busy}
                onChange={(event) => setDescription(event.target.value)}
              />
            </div>
            <div className="grid gap-3 sm:grid-cols-2">
              <div className="space-y-2">
                <Label htmlFor="content-image-attributes-width">
                  {t("contentImages.attributesDialog.widthLabel")}
                </Label>
                <Input
                  id="content-image-attributes-width"
                  data-testid="content-image-attributes-width"
                  placeholder={t("contentImages.attributesDialog.widthPlaceholder")}
                  value={width}
                  disabled={busy}
                  onChange={(event) => setWidth(event.target.value)}
                />
              </div>
              <div className="space-y-2">
                <Label htmlFor="content-image-attributes-height">
                  {t("contentImages.attributesDialog.heightLabel")}
                </Label>
                <Input
                  id="content-image-attributes-height"
                  data-testid="content-image-attributes-height"
                  placeholder={t("contentImages.attributesDialog.heightPlaceholder")}
                  value={height}
                  disabled={busy}
                  onChange={(event) => setHeight(event.target.value)}
                />
              </div>
            </div>
            <p className="text-xs text-muted-foreground">
              {t("contentImages.attributesDialog.dimensionHint")}
            </p>
            <label
              className="flex items-center gap-2 text-sm"
              htmlFor="content-image-attributes-page-break"
            >
              <Checkbox
                id="content-image-attributes-page-break"
                data-testid="content-image-attributes-page-break"
                checked={pageBreak}
                disabled={busy}
                onCheckedChange={(checked) => {
                  setPageBreak(checked);
                  if (!checked) {
                    setAnchor("center");
                    setPageContainer("full-page");
                    setPageFill("crop");
                    setPlacementKind("none");
                  }
                }}
              />
              <span>{t("contentImages.attributesDialog.pageBreakLabel")}</span>
            </label>
            <p className="text-xs text-muted-foreground">
              {t("contentImages.attributesDialog.pageBreakHint")}
            </p>
            {pageBreak && (
              <>
                <fieldset className="space-y-2" disabled={busy}>
                  <legend className="text-sm font-medium">
                    {t("contentImages.attributesDialog.pageContainerLabel")}
                  </legend>
                  <select
                    aria-label={t("contentImages.attributesDialog.pageContainerLabel")}
                    className="h-9 w-full rounded-md border border-input bg-background px-2 text-sm text-foreground"
                    data-testid="content-image-page-container"
                    value={pageContainer}
                    disabled={busy}
                    onChange={(event) => {
                      const next = event.target.value as ContentImagePageContainer;
                      setPageContainer(next);
                      if (next === "full-page") {
                        setAnchor("center");
                        setPageFill("crop");
                      }
                    }}
                  >
                    <option value="printable-area">
                      {t("contentImages.attributesDialog.pageContainerPrintable")}
                    </option>
                    <option value="full-page">
                      {t("contentImages.attributesDialog.pageContainerFull")}
                    </option>
                  </select>
                  <p className="text-xs text-muted-foreground">
                    {t("contentImages.attributesDialog.pageContainerHint")}
                  </p>
                </fieldset>
                {pageContainer === "full-page" ? (
                  <fieldset className="space-y-2" disabled={busy}>
                    <legend className="text-sm font-medium">
                      {t("contentImages.attributesDialog.pageFillLabel")}
                    </legend>
                    <select
                      aria-label={t("contentImages.attributesDialog.pageFillLabel")}
                      className="h-9 w-full rounded-md border border-input bg-background px-2 text-sm text-foreground"
                      data-testid="content-image-page-fill"
                      value={pageFill}
                      disabled={busy}
                      onChange={(event) =>
                        setPageFill(event.target.value as ContentImagePageFill)
                      }
                    >
                      <option value="crop">
                        {t("contentImages.attributesDialog.pageFillCrop")}
                      </option>
                      <option value="fit">
                        {t("contentImages.attributesDialog.pageFillFit")}
                      </option>
                    </select>
                    <p className="text-xs text-muted-foreground">
                      {t("contentImages.attributesDialog.fullPageHint")}
                    </p>
                  </fieldset>
                ) : (
                  <fieldset className="space-y-2" disabled={busy}>
                    <legend className="text-sm font-medium">
                      {t("contentImages.attributesDialog.anchorLabel")}
                    </legend>
                    <div className="grid grid-cols-3 gap-1.5">
                      {ANCHOR_OPTIONS.map((option) => (
                        <label
                          key={option.value}
                          className="flex cursor-pointer items-center gap-1.5 rounded border px-2 py-1 text-xs hover:bg-accent"
                        >
                          <input
                            type="radio"
                            name="content-image-anchor"
                            value={option.value}
                            checked={anchor === option.value}
                            disabled={busy}
                            data-testid={`content-image-anchor-${option.value}`}
                            onChange={() => setAnchor(option.value)}
                          />
                          <span>{t(option.labelKey)}</span>
                        </label>
                      ))}
                    </div>
                    <p className="text-xs text-muted-foreground">
                      {t("contentImages.attributesDialog.anchorHint")}
                    </p>
                  </fieldset>
                )}
                <fieldset className="space-y-2" disabled={busy}>
                  <legend className="text-sm font-medium">
                    {t("contentImages.attributesDialog.placementLabel")}
                  </legend>
                  <select
                    aria-label={t("contentImages.attributesDialog.placementLabel")}
                    className="h-9 w-full rounded-md border border-input bg-background px-2 text-sm text-foreground"
                    data-testid="content-image-placement"
                    value={placementKind}
                    disabled={busy}
                    onChange={(event) => {
                      const next = event.target.value as PlacementKind;
                      setPlacementKind(next);
                      if (
                        next === "before-chapter" &&
                        (placementChapterOrdinal === null ||
                          !chapters.some(
                            (chapter) => chapter.ordinal === placementChapterOrdinal
                          ))
                      ) {
                        setPlacementChapterOrdinal(chapters[0]?.ordinal ?? null);
                      }
                    }}
                  >
                    <option value="none">
                      {t("contentImages.attributesDialog.placementNone")}
                    </option>
                    <option value="after-dedication" disabled={!hasDedication}>
                      {t("contentImages.attributesDialog.placementAfterDedication")}
                    </option>
                    <option value="before-chapter" disabled={chapters.length === 0}>
                      {t("contentImages.attributesDialog.placementBeforeChapter")}
                    </option>
                  </select>
                  {placementKind === "before-chapter" && (
                    <select
                      aria-label={t("contentImages.attributesDialog.placementChapterLabel")}
                      className="h-9 w-full rounded-md border border-input bg-background px-2 text-sm text-foreground"
                      data-testid="content-image-placement-chapter"
                      value={placementChapterOrdinal ?? ""}
                      disabled={busy || chapters.length === 0}
                      onChange={(event) =>
                        setPlacementChapterOrdinal(Number(event.target.value))
                      }
                    >
                      {missingStoredChapter && (
                        <option value={missingStoredChapter.chapter}>
                          {t("contentImages.attributesDialog.placementChapterUnavailable", {
                            position: missingStoredChapter.chapter,
                            title: missingStoredChapter.title,
                          })}
                        </option>
                      )}
                      {chapters.map((chapter) => (
                        <option key={chapter.ordinal} value={chapter.ordinal}>
                          {`${chapter.ordinal}. ${chapter.title}`}
                        </option>
                      ))}
                    </select>
                  )}
                  <p className="text-xs text-muted-foreground">
                    {t("contentImages.attributesDialog.placementHint")}
                  </p>
                  {placementKind !== "none" && (
                    <p
                      className="rounded border bg-muted/40 p-2 text-xs"
                      data-testid="content-image-placement-auto-note"
                    >
                      {t("contentImages.autoPlacedNote")}
                    </p>
                  )}
                </fieldset>
              </>
            )}
          </div>
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              disabled={busy}
              data-testid="content-image-attributes-cancel"
              onClick={onCancel}
            >
              {t("contentImages.attributesDialog.cancel")}
            </Button>
            <Button
              type="submit"
              disabled={busy}
              data-testid="content-image-attributes-save"
            >
              {t("contentImages.attributesDialog.save")}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
