import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { convertFileSrc } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { commands, type CoverArtworkFileView, type CoverArtworkSlot, type CoverDesignRow, type CoverPanelFailure, type CoverPanelState, type CoverSetupView, type PdfPageProfile, type PdfPageProfileInfo } from "../bindings";
import { Button } from "./ui/button";
import { ImagePreviewDialog } from "./ImagePreviewDialog";

interface CoverPanelProps {
  bookPath: string;
  onAdopted?: (coverPath: string | null) => void;
}

interface CoverFormState {
  binding: string;
  printer: string;
  interiorPaper: string;
  coverStock: string;
  coverFinish: string;
  bleed: string;
  foldSafety: string;
  minSpineLettering: string;
  spineMode: string;
  spineWidth: string;
  thicknessPerPage: string;
  leafCaliper: string;
  allowance: string;
  pageCount: string;
}

const emptyForm: CoverFormState = {
  binding: "perfect_bound",
  printer: "",
  interiorPaper: "",
  coverStock: "",
  coverFinish: "",
  bleed: "",
  foldSafety: "0",
  minSpineLettering: "0",
  spineMode: "given",
  spineWidth: "",
  thicknessPerPage: "",
  leafCaliper: "",
  allowance: "",
  pageCount: "",
};

function formFromSetup(setup: CoverSetupView | null): CoverFormState {
  if (!setup) return emptyForm;
  return {
    binding: setup.binding,
    printer: setup.printer,
    interiorPaper: setup.interior_paper,
    coverStock: setup.cover_stock,
    coverFinish: setup.cover_finish,
    bleed: String(setup.bleed_mm),
    foldSafety: String(setup.fold_safety_mm),
    minSpineLettering: String(setup.minimum_spine_lettering_mm),
    spineMode: setup.spine_mode,
    spineWidth: setup.spine_width_mm?.toString() ?? "",
    thicknessPerPage: setup.thickness_per_page_mm?.toString() ?? "",
    leafCaliper: setup.leaf_caliper_mm?.toString() ?? "",
    allowance: setup.allowance_mm?.toString() ?? "",
    pageCount: setup.page_count?.toString() ?? "",
  };
}

function fileSize(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${bytes} B`;
}

interface ArtworkRowProps {
  slot: CoverArtworkSlot;
  file: CoverArtworkFileView | null;
  busy: string | null;
  onChoose: () => void;
  onClear: () => void;
}

function ArtworkRow({ slot, file, busy, onChoose, onClear }: ArtworkRowProps) {
  const { t } = useTranslation();
  const title = t(slot === "front" ? "cover.artwork.front" : "cover.artwork.wrap");
  const hint = t(
    slot === "front" ? "cover.artwork.frontHint" : "cover.artwork.wrapHint"
  );
  return (
    <div
      className="flex items-center gap-3"
      data-testid={`cover-artwork-${slot}`}
      data-state={file ? "present" : "absent"}
    >
      {file ? (
        <img
          src={convertFileSrc(file.path)}
          alt={title}
          className="h-20 w-14 rounded border object-cover"
          data-testid={`cover-artwork-image-${slot}`}
        />
      ) : (
        <div className="flex h-20 w-14 items-center justify-center rounded border border-dashed px-1 text-center text-[10px] text-muted-foreground">
          {t("cover.artwork.none")}
        </div>
      )}
      <div className="min-w-0 flex-1 space-y-1">
        <p className="text-sm font-medium">{title}</p>
        {file ? (
          <p
            className="truncate text-xs text-muted-foreground"
            data-testid={`cover-artwork-facts-${slot}`}
          >
            {file.file_name}
            {file.width_px > 0
              ? ` · ${file.width_px} × ${file.height_px}`
              : ` · ${t("cover.artwork.unreadable")}`}
            {` · ${fileSize(file.byte_size)}`}
          </p>
        ) : (
          <p className="text-xs text-muted-foreground">{hint}</p>
        )}
        {file?.fallback && (
          <p
            className="text-xs text-amber-600"
            data-testid={`cover-artwork-fallback-${slot}`}
          >
            {t("cover.artwork.fallback")}
          </p>
        )}
      </div>
      <div className="flex gap-2">
        <Button
          type="button"
          variant="outline"
          size="sm"
          data-testid={`cover-artwork-choose-${slot}`}
          disabled={busy !== null}
          onClick={onChoose}
        >
          {file ? t("cover.artwork.replace") : t("cover.artwork.choose")}
        </Button>
        {file && !file.fallback && (
          <Button
            type="button"
            variant="outline"
            size="sm"
            data-testid={`cover-artwork-remove-${slot}`}
            disabled={busy !== null}
            onClick={onClear}
          >
            {t("cover.artwork.remove")}
          </Button>
        )}
      </div>
    </div>
  );
}

export function CoverPanel({ bookPath, onAdopted }: CoverPanelProps) {
  const { t } = useTranslation();
  const [panel, setPanel] = useState<CoverPanelState | null>(null);
  const [form, setForm] = useState<CoverFormState>(emptyForm);
  const [setupDirty, setSetupDirty] = useState(false);
  const [profile, setProfile] = useState<PdfPageProfile | null>(null);
  const [profiles, setProfiles] = useState<PdfPageProfileInfo[]>([]);
  const [adoption, setAdoption] = useState<"preview" | "adopted">("preview");
  const [preview, setPreview] = useState<{
    path: string;
    revision: string;
    contentSha256: string;
  } | null>(null);
  const [previewOpen, setPreviewOpen] = useState(false);
  const [wrapPreview, setWrapPreview] = useState<{ path: string; revision: string } | null>(
    null
  );
  const [error, setError] = useState<CoverPanelFailure | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [designs, setDesigns] = useState<CoverDesignRow[]>([]);

  const applyPanel = useCallback((state: CoverPanelState) => {
    setPanel(state);
    setForm(formFromSetup(state.setup));
    setSetupDirty(false);
  }, []);

  const fail = useCallback((failure: CoverPanelFailure) => {
    setError(failure);
  }, []);

  const load = useCallback(async () => {
    setBusy("load");
    const result = await commands.coverPanelState(bookPath, profile);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error);
      return;
    }
    applyPanel(result.data);
  }, [applyPanel, bookPath, fail, profile]);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    void commands.coverDesignsState().then((result) => {
      if (result.status === "ok") setDesigns(result.data.designs);
    });
  }, []);

  useEffect(() => {
    void commands.getPdfPageProfiles().then((result) => {
      if (result.status === "ok") setProfiles(result.data);
      else fail({ code: "resource_failure", message: result.error });
    });
  }, [fail]);

  const update = (field: keyof CoverFormState, value: string) => {
    setForm((previous) => ({ ...previous, [field]: value }));
    setSetupDirty(true);
    setWrapPreview(null);
  };

  const associateDesign = async (name: string) => {
    if (!name) return;
    setError(null);
    setBusy("associate");
    const result = await commands.coverAssociateDesign(bookPath, name);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error);
      return;
    }
    applyPanel(result.data);
    setPreview(null);
    setWrapPreview(null);
    setAdoption("preview");
    toast.success(t("cover.toasts.designAssociated"));
  };

  const openDesign = async (name: string) => {
    setError(null);
    const resolved = await commands.coverDesignPath(name);
    if (resolved.status === "error") {
      fail(resolved.error);
      return;
    }
    const opened = await commands.openFile(resolved.data);
    if (opened.status === "error") {
      fail({ code: "resource_failure", message: opened.error });
    }
  };

  const chooseArtwork = async (slot: CoverArtworkSlot) => {
    const selected = await commands.selectFile(
      t(slot === "front" ? "cover.artwork.chooseFrontTitle" : "cover.artwork.chooseWrapTitle"),
      [["Images", ["jpg", "jpeg", "png", "webp"]]]
    );
    if (selected.status === "error") {
      fail({ code: "resource_failure", message: selected.error });
      return;
    }
    if (!selected.data) return;
    setError(null);
    setBusy(`artwork-${slot}`);
    const result = await commands.coverSetArtwork(bookPath, slot, selected.data);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error);
      return;
    }
    applyPanel(result.data);
    setPreview(null);
    setWrapPreview(null);
    setAdoption("preview");
    toast.success(t(slot === "front" ? "cover.artwork.frontSet" : "cover.artwork.wrapSet"));
  };

  const clearArtwork = async (slot: CoverArtworkSlot) => {
    const question = t(
      slot === "front" ? "cover.artwork.removeFrontConfirm" : "cover.artwork.removeWrapConfirm"
    );
    if (!window.confirm(question)) return;
    setError(null);
    setBusy(`artwork-${slot}`);
    const result = await commands.coverClearArtwork(bookPath, slot);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error);
      return;
    }
    applyPanel(result.data);
    setPreview(null);
    setWrapPreview(null);
    setAdoption("preview");
    toast.success(t("cover.artwork.removed"));
  };

  const saveSetup = async () => {
    setError(null);
    setBusy("save");
    const result = await commands.coverSaveSetup(bookPath, {
      binding: form.binding,
      printer: form.printer,
      interior_paper: form.interiorPaper,
      cover_stock: form.coverStock,
      cover_finish: form.coverFinish,
      trim_width_mm: "",
      trim_height_mm: "",
      bleed_mm: form.bleed,
      fold_safety_mm: form.foldSafety,
      minimum_spine_lettering_mm: form.minSpineLettering,
      spine_mode: form.spineMode,
      spine_width_mm: form.spineWidth,
      thickness_per_page_mm: form.thicknessPerPage,
      leaf_caliper_mm: form.leafCaliper,
      allowance_mm: form.allowance,
      page_count: form.pageCount.trim() === "" ? null : form.pageCount.trim(),
    }, profile);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error);
      return;
    }
    applyPanel(result.data);
    toast.success(t("cover.toasts.setupSaved"));
  };

  const previewFront = async () => {
    setError(null);
    setBusy("preview");
    const result = await commands.coverPreviewFront(bookPath);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error);
      return;
    }
    setPreview({
      path: result.data.path,
      revision: result.data.revision,
      contentSha256: result.data.content_sha256,
    });
    setAdoption("preview");
  };

  const adoptFront = async () => {
    if (!preview) {
      fail({ code: "render_failed", message: t("cover.errors.previewFirst") });
      return;
    }
    setError(null);
    setBusy("adopt");
    const result = await commands.coverAdoptFront(bookPath, preview.contentSha256);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error);
      return;
    }
    applyPanel(result.data);
    setAdoption("adopted");
    onAdopted?.(result.data.effective_cover_path);
    toast.success(t("cover.toasts.adopted"));
  };

  const previewWrap = async () => {
    const pageCount = pageCountValue();
    setError(null);
    setBusy("preview-wrap");
    const result = await commands.coverPreviewWrap(bookPath, pageCount, profile);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error);
      return;
    }
    setWrapPreview({ path: result.data.path, revision: result.data.revision });
  };

  const exportWrap = async () => {
    const pageCount = pageCountValue();
    setError(null);
    setBusy("export");
    const result = await commands.coverExportWrap(bookPath, pageCount, profile);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error);
      return;
    }
    applyPanel(result.data);
    toast.success(t("cover.toasts.exported"));
  };

  // The workflow rejects zero or malformed counts; the panel only normalizes
  // the typed field into the command's integer transport shape.
  const pageCountValue = (): number => Number.parseInt(form.pageCount, 10) || 0;

  if (!panel && error) {
    return (
      <div className="space-y-3" data-testid="cover-panel">
        <div
          className="rounded border border-destructive/40 bg-destructive/10 p-3 text-sm text-destructive"
          data-testid="cover-error"
          data-error-code={error.code}
          role="alert"
        >
          {error.message}
        </div>
        <Button
          type="button"
          variant="outline"
          size="sm"
          data-testid="cover-retry"
          onClick={() => {
            setError(null);
            void load();
          }}
        >
          {t("cover.retry")}
        </Button>
      </div>
    );
  }

  const previewSrc = preview
    ? `${convertFileSrc(preview.path)}?v=${preview.revision}`
    : null;
  const lastExport = panel?.last_export ?? null;

  return (
    <div className="space-y-5" data-testid="cover-panel">
      <div className="space-y-2">
        <div className="flex flex-wrap items-end gap-2">
          <label className="space-y-1 text-sm">
            <span>{t("cover.design.label")}</span>
            <select
              className="w-full min-w-56 rounded-md border bg-background px-2 py-1"
              data-testid="cover-design-select"
              value={panel?.design?.name ?? ""}
              disabled={busy !== null}
              onChange={(event) => void associateDesign(event.target.value)}
            >
              <option value="">{t("cover.design.none")}</option>
              {designs.map((design) => (
                <option key={design.name} value={design.name}>{design.name}</option>
              ))}
            </select>
          </label>
          {panel?.design && (
            <Button
              type="button"
              variant="outline"
              size="sm"
              data-testid="cover-design-open"
              onClick={() => void openDesign(panel.design!.name)}
              disabled={busy !== null || !panel.design.present}
            >
              {t("cover.design.open")}
            </Button>
          )}
        </div>
        {panel?.design && !panel.design.present && (
          <p className="text-sm text-destructive" data-testid="cover-design-missing">
            {panel.design.problem ?? t("cover.design.missing")}
          </p>
        )}
        {panel?.design?.present && panel.design.stale && (
          <p className="text-sm text-amber-600" data-testid="cover-design-stale">
            {t("cover.design.stale")}
          </p>
        )}
        {panel?.preview_stale && (
          <p className="text-sm text-amber-600" data-testid="cover-preview-stale">
            {t("cover.design.previewStale")}
          </p>
        )}
      </div>

      <section className="space-y-3" data-testid="cover-artwork">
        <h3 className="text-sm font-semibold">{t("cover.artwork.title")}</h3>
        <ArtworkRow
          slot="front"
          file={panel?.artwork.front ?? null}
          busy={busy}
          onChoose={() => void chooseArtwork("front")}
          onClear={() => void clearArtwork("front")}
        />
        <ArtworkRow
          slot="wrap"
          file={panel?.artwork.wrap ?? null}
          busy={busy}
          onChoose={() => void chooseArtwork("wrap")}
          onClear={() => void clearArtwork("wrap")}
        />
      </section>

      <label className="block space-y-1 text-sm">
        <span>{t("cover.output.label")}</span>
        <select
          className="w-full rounded-md border bg-background px-2 py-1"
          value={profile ?? ""}
          disabled={busy !== null}
          onChange={(event) => {
            const selected = profiles.find((item) => item.profile === event.target.value);
            setWrapPreview(null);
            setError(null);
            setForm(emptyForm);
            setSetupDirty(false);
            setPanel(null);
            setProfile(selected?.profile ?? null);
          }}
        >
          <option value="">{t("cover.output.ebook")}</option>
          {profiles.map(({ profile, label, width, height }) => (
            <option key={profile} value={profile}>{label} — {width} × {height}</option>
          ))}
        </select>
      </label>

      {profile && <section className="space-y-3" data-testid="cover-print-setup">
        <h3 className="text-sm font-semibold">{t("cover.setup.title")}</h3>
        <p className="text-sm text-muted-foreground" data-testid="cover-setup-defaults-hint">
          {t("cover.setup.defaultsHint")}
        </p>
        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
          <label className="space-y-1 text-sm">
            <span>{t("cover.setup.printer")}</span>
            <input
              className="w-full rounded-md border bg-background px-2 py-1"
              data-testid="cover-printer"
              value={form.printer}
              onChange={(event) => update("printer", event.target.value)}
            />
          </label>
          <label className="space-y-1 text-sm">
            <span>{t("cover.setup.binding")}</span>
            <select
              className="w-full rounded-md border bg-background px-2 py-1"
              data-testid="cover-binding"
              value={form.binding}
              onChange={(event) => update("binding", event.target.value)}
            >
              <option value="perfect_bound">{t("cover.binding.perfectBound")}</option>
            </select>
          </label>
          <label className="space-y-1 text-sm">
            <span>{t("cover.setup.interiorPaper")}</span>
            <input
              className="w-full rounded-md border bg-background px-2 py-1"
              data-testid="cover-interior-paper"
              value={form.interiorPaper}
              onChange={(event) => update("interiorPaper", event.target.value)}
            />
          </label>
          <label className="space-y-1 text-sm">
            <span>{t("cover.setup.coverStock")}</span>
            <input
              className="w-full rounded-md border bg-background px-2 py-1"
              data-testid="cover-cover-stock"
              value={form.coverStock}
              onChange={(event) => update("coverStock", event.target.value)}
            />
          </label>
          <label className="space-y-1 text-sm">
            <span>{t("cover.setup.coverFinish")}</span>
            <input
              className="w-full rounded-md border bg-background px-2 py-1"
              data-testid="cover-cover-finish"
              value={form.coverFinish}
              onChange={(event) => update("coverFinish", event.target.value)}
            />
          </label>
          <label className="space-y-1 text-sm">
            <span>{t("cover.setup.bleed")}</span>
            <input
              type="number"
              step="0.001"
              className="w-full rounded-md border bg-background px-2 py-1"
              data-testid="cover-bleed"
              value={form.bleed}
              onChange={(event) => update("bleed", event.target.value)}
            />
          </label>
          <label className="space-y-1 text-sm">
            <span>{t("cover.setup.foldSafety")}</span>
            <input
              type="number"
              step="0.001"
              className="w-full rounded-md border bg-background px-2 py-1"
              data-testid="cover-fold-safety"
              value={form.foldSafety}
              onChange={(event) => update("foldSafety", event.target.value)}
            />
          </label>
          <label className="space-y-1 text-sm">
            <span>{t("cover.setup.minSpineLettering")}</span>
            <input
              type="number"
              step="0.001"
              className="w-full rounded-md border bg-background px-2 py-1"
              data-testid="cover-min-spine-lettering"
              value={form.minSpineLettering}
              onChange={(event) => update("minSpineLettering", event.target.value)}
            />
          </label>
          <label className="space-y-1 text-sm">
            <span>{t("cover.setup.spineMode")}</span>
            <select
              className="w-full rounded-md border bg-background px-2 py-1"
              data-testid="cover-spine-mode"
              value={form.spineMode}
              onChange={(event) => update("spineMode", event.target.value)}
            >
              <option value="given">{t("cover.spine.given")}</option>
              <option value="per_page">{t("cover.spine.perPage")}</option>
              <option value="leaf_caliper">{t("cover.spine.leafCaliper")}</option>
            </select>
          </label>
          <label className="space-y-1 text-sm">
            <span>{t("cover.setup.spineWidth")}</span>
            <input
              type="number"
              step="0.001"
              className="w-full rounded-md border bg-background px-2 py-1"
              data-testid="cover-spine-width"
              value={form.spineWidth}
              disabled={form.spineMode !== "given"}
              onChange={(event) => update("spineWidth", event.target.value)}
            />
          </label>
          <label className="space-y-1 text-sm">
            <span>{t("cover.setup.thicknessPerPage")}</span>
            <input
              type="number"
              step="0.001"
              className="w-full rounded-md border bg-background px-2 py-1"
              data-testid="cover-thickness-per-page"
              value={form.thicknessPerPage}
              disabled={form.spineMode !== "per_page"}
              onChange={(event) => update("thicknessPerPage", event.target.value)}
            />
          </label>
          <label className="space-y-1 text-sm">
            <span>{t("cover.setup.leafCaliper")}</span>
            <input
              type="number"
              step="0.001"
              className="w-full rounded-md border bg-background px-2 py-1"
              data-testid="cover-leaf-caliper"
              value={form.leafCaliper}
              disabled={form.spineMode !== "leaf_caliper"}
              onChange={(event) => update("leafCaliper", event.target.value)}
            />
          </label>
          <label className="space-y-1 text-sm">
            <span>{t("cover.setup.allowance")}</span>
            <input
              type="number"
              step="0.001"
              className="w-full rounded-md border bg-background px-2 py-1"
              data-testid="cover-spine-allowance"
              value={form.allowance}
              disabled={form.spineMode === "given"}
              onChange={(event) => update("allowance", event.target.value)}
            />
          </label>
          <label className="space-y-1 text-sm">
            <span>{t("cover.setup.pageCount")}</span>
            <input
              type="number"
              min="1"
              step="1"
              className="w-full rounded-md border bg-background px-2 py-1"
              data-testid="cover-page-count"
              value={form.pageCount}
              onChange={(event) => update("pageCount", event.target.value)}
            />
          </label>
        </div>
        <Button
          type="button"
          size="sm"
          data-testid="cover-save-setup"
          onClick={saveSetup}
          disabled={busy !== null || !panel?.design}
        >
          {t("cover.setup.save")}
        </Button>
      </section>}

      {!profile && <section className="space-y-3">
        <h3 className="text-sm font-semibold">{t("cover.ebook.title")}</h3>
        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            variant="outline"
            size="sm"
            data-testid="cover-ebook-preview"
            onClick={previewFront}
            disabled={busy !== null}
          >
            {t("cover.ebook.preview")}
          </Button>
          <Button
            type="button"
            size="sm"
            data-testid="cover-use-as-ebook"
            aria-label="Use as ebook cover"
            onClick={adoptFront}
            disabled={busy !== null || !preview}
          >
            Use as ebook cover
          </Button>
        </div>
        {previewSrc && (
          <>
            <button
              type="button"
              className="w-fit cursor-zoom-in rounded focus:outline-none focus:ring-2 focus:ring-ring"
              data-testid="cover-ebook-preview-open"
              aria-label={t("cover.ebook.openPreview")}
              onClick={() => setPreviewOpen(true)}
            >
              <img
                src={previewSrc}
                alt={t("cover.ebook.previewAlt")}
                className="max-h-80 rounded border"
                data-testid="cover-ebook-preview-image"
              />
            </button>
            <ImagePreviewDialog
              open={previewOpen}
              onOpenChange={setPreviewOpen}
              src={previewSrc}
              alt={t("cover.ebook.previewAlt")}
            />
          </>
        )}
        <div className="flex flex-wrap gap-4 text-sm">
          <span data-testid="cover-adoption-state" data-state={adoption}>
            {adoption === "adopted" ? t("cover.state.adopted") : t("cover.state.preview")}
          </span>
          <span data-testid="cover-effective-cover" data-state={panel?.effective_cover ?? "none"}>
            {panel?.effective_cover === "book_root"
              ? t("cover.state.bookRootCover")
              : t("cover.state.noCover")}
          </span>
          <span
            data-testid="cover-legacy-profile-artwork"
            data-state={panel?.legacy_profile_artwork ?? "absent"}
          >
            {panel?.legacy_profile_artwork === "present"
              ? t("cover.state.legacyPresent")
              : t("cover.state.legacyAbsent")}
          </span>
        </div>
      </section>}

      {(profile || lastExport) && <section className="space-y-3">
        <h3 className="text-sm font-semibold">{t(profile ? "cover.wrap.title" : "cover.output.legacyWrap")}</h3>
        {profile && <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            variant="outline"
            size="sm"
            data-testid="cover-wrap-preview"
            onClick={previewWrap}
            disabled={busy !== null || !panel?.setup || setupDirty}
          >
            {t("cover.wrap.preview")}
          </Button>
          <Button
            type="button"
            size="sm"
            data-testid="cover-wrap-export"
            onClick={exportWrap}
            disabled={busy !== null || !panel?.setup || setupDirty}
          >
            {t("cover.wrap.export")}
          </Button>
        </div>}
        {wrapPreview && (
          <div
            className="flex flex-wrap items-center gap-2 text-sm"
            data-testid="cover-wrap-preview-result"
            data-path={wrapPreview.path}
          >
            <span>{t("cover.wrap.previewReady")}</span>
            <Button
              type="button"
              variant="link"
              size="sm"
              data-testid="cover-open-wrap-preview"
              onClick={() => void commands.openFile(wrapPreview.path)}
            >
              {t("cover.wrap.openPreview")}
            </Button>
          </div>
        )}
        <div
          className="rounded border bg-background/40 p-3 text-sm"
          data-testid="cover-export-state"
          data-state={panel?.export_state ?? "never_exported"}
        >
          {t(`cover.exportState.${panel?.export_state ?? "never_exported"}`)}
        </div>
        <div className="rounded border bg-background/40 p-3 text-sm" data-testid="cover-export-facts">
          {lastExport ? (
            <dl className="grid gap-1 sm:grid-cols-2">
              <dt>{t("cover.facts.pageCount")}</dt>
              <dd>{lastExport.page_count}</dd>
              <dt>{t("cover.facts.printer")}</dt>
              <dd>{lastExport.printer || "—"}</dd>
              <dt>{t("cover.facts.trim")}</dt>
              <dd>
                {lastExport.trim_width_mm} × {lastExport.trim_height_mm} mm
              </dd>
              <dt>{t("cover.facts.spine")}</dt>
              <dd>
                {lastExport.spine_width_mm != null
                  ? `${lastExport.spine_width_mm.toFixed(2)} mm`
                  : lastExport.spine_mode}
              </dd>
              <dt>{t("cover.facts.exportedAt")}</dt>
              <dd>{lastExport.exported_at}</dd>
              <dt>{t("cover.facts.design")}</dt>
              <dd className="truncate font-mono text-xs">{lastExport.design_sha256}</dd>
            </dl>
          ) : (
            <span>{t("cover.facts.none")}</span>
          )}
        </div>
        {lastExport && panel?.export_state !== "missing" && (
          <Button type="button" variant="link" size="sm" onClick={() => void commands.openFile(lastExport.path)}>
            {t("cover.output.openExport")}
          </Button>
        )}
      </section>}

      {error && (
        <div
          className="rounded border border-destructive/40 bg-destructive/10 p-3 text-sm text-destructive"
          data-testid="cover-error"
          data-error-code={error.code}
          role="alert"
        >
          {error.message}
        </div>
      )}
    </div>
  );
}
