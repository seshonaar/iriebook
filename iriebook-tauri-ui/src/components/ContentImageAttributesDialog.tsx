import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { ContentImageLayoutSettings } from "../bindings";
import { Button } from "./ui/button";
import { Checkbox } from "./ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "./ui/dialog";
import { Input } from "./ui/input";
import { Label } from "./ui/label";

interface ContentImageAttributesDialogProps {
  open: boolean;
  imagePath: string;
  initialSettings: ContentImageLayoutSettings | null;
  busy: boolean;
  error: string | null;
  onCancel: () => void;
  onSubmit: (settings: ContentImageLayoutSettings) => void;
}

export function ContentImageAttributesDialog({
  open,
  imagePath,
  initialSettings,
  busy,
  error,
  onCancel,
  onSubmit,
}: ContentImageAttributesDialogProps) {
  const { t } = useTranslation();
  const [description, setDescription] = useState("");
  const [width, setWidth] = useState("");
  const [height, setHeight] = useState("");
  const [pageBreak, setPageBreak] = useState(false);

  useEffect(() => {
    if (!open) return;
    setDescription(initialSettings?.description ?? "");
    setWidth(initialSettings?.width ?? "");
    setHeight(initialSettings?.height ?? "");
    setPageBreak(initialSettings?.page_break ?? false);
  }, [open, initialSettings]);

  return (
    <Dialog
      open={open}
      onOpenChange={(nextOpen) => {
        if (!nextOpen && !busy) onCancel();
      }}
    >
      <DialogContent
        data-testid="content-image-attributes-dialog"
        data-image={imagePath}
      >
        <form
          className="space-y-4"
          onSubmit={(event) => {
            event.preventDefault();
            if (busy) return;
            onSubmit({ description, width, height, page_break: pageBreak });
          }}
        >
          <DialogHeader>
            <DialogTitle>{t("contentImages.attributesDialog.title")}</DialogTitle>
            <DialogDescription>
              {t("contentImages.attributesDialog.description", { name: imagePath })}
            </DialogDescription>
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
                onCheckedChange={setPageBreak}
              />
              <span>{t("contentImages.attributesDialog.pageBreakLabel")}</span>
            </label>
            <p className="text-xs text-muted-foreground">
              {t("contentImages.attributesDialog.pageBreakHint")}
            </p>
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
