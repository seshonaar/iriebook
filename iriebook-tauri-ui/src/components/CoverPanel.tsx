import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { convertFileSrc } from "@tauri-apps/api/core";
import { LoaderCircle } from "lucide-react";
import { toast } from "sonner";
import { commands, type CoverArtworkFileView, type CoverArtworkSlot, type CoverDesignRow, type CoverPanelFailure, type CoverPanelState, type CoverSetupView, type PdfPageProfile, type PdfPageProfileInfo } from "../bindings";
import { Button } from "./ui/button";
import { ImagePreviewDialog } from "./ImagePreviewDialog";
import { CoverVariablesSection } from "./CoverVariablesSection";
import { useCoverVariables } from "../hooks/useCoverVariables";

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
  useFrontArtworkOnWrap: boolean;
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
  useFrontArtworkOnWrap: false,
};

function storedPreview(state: CoverPanelState): {
  path: string;
  revision: string;
  contentSha256: string;
} | null {
  if (!state.preview_path || !state.preview_content_sha256) {
    return null;
  }
  return {
    path: state.preview_path,
    revision: state.preview_revision ?? "0",
    contentSha256: state.preview_content_sha256,
  };
}

function storedWrapPreview(state: CoverPanelState): {
  path: string;
  revision: string;
  edgesPath: string | null;
} | null {
  if (!state.wrap_preview_path) {
    return null;
  }
  return {
    path: state.wrap_preview_path,
    revision: state.wrap_preview_revision ?? "0",
    edgesPath: state.wrap_edges_preview_path ?? null,
  };
}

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
    useFrontArtworkOnWrap: setup.use_front_artwork_on_wrap,
  };
}

function fileSize(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${bytes} B`;
}

const ARTWORK_COPY: Record<
  CoverArtworkSlot,
  { title: string; hint: string; chooseTitle: string; removeConfirm: string; setToast: string }
> = {
  front: {
    title: "cover.artwork.front",
    hint: "cover.artwork.frontHint",
    chooseTitle: "cover.artwork.chooseFrontTitle",
    removeConfirm: "cover.artwork.removeFrontConfirm",
    setToast: "cover.artwork.frontSet",
  },
  wrap: {
    title: "cover.artwork.wrap",
    hint: "cover.artwork.wrapHint",
    chooseTitle: "cover.artwork.chooseWrapTitle",
    removeConfirm: "cover.artwork.removeWrapConfirm",
    setToast: "cover.artwork.wrapSet",
  },
  edge_top: {
    title: "cover.artwork.edgeTop",
    hint: "cover.artwork.edgeTopHint",
    chooseTitle: "cover.artwork.chooseEdgeTopTitle",
    removeConfirm: "cover.artwork.removeEdgeTopConfirm",
    setToast: "cover.artwork.edgeTopSet",
  },
  edge_side: {
    title: "cover.artwork.edgeSide",
    hint: "cover.artwork.edgeSideHint",
    chooseTitle: "cover.artwork.chooseEdgeSideTitle",
    removeConfirm: "cover.artwork.removeEdgeSideConfirm",
    setToast: "cover.artwork.edgeSideSet",
  },
  edge_bottom: {
    title: "cover.artwork.edgeBottom",
    hint: "cover.artwork.edgeBottomHint",
    chooseTitle: "cover.artwork.chooseEdgeBottomTitle",
    removeConfirm: "cover.artwork.removeEdgeBottomConfirm",
    setToast: "cover.artwork.edgeBottomSet",
  },
};

interface ArtworkRowProps {
  slot: CoverArtworkSlot;
  file: CoverArtworkFileView | null;
  busy: string | null;
  onChoose: () => void;
  onClear: () => void;
}

function ArtworkRow({ slot, file, busy, onChoose, onClear }: ArtworkRowProps) {
  const { t } = useTranslation();
  const copy = ARTWORK_COPY[slot];
  const title = t(copy.title);
  const hint = t(copy.hint);
  return (
    <div
      className="flex items-center gap-3"
      data-testid={`cover-artwork-${slot}`}
      data-state={file ? "present" : "absent"}
    >
      {file ? (
        <img
          src={`${convertFileSrc(file.path)}?v=${file.revision}`}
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
  const [wrapPreview, setWrapPreview] = useState<{
    path: string;
    revision: string;
    edgesPath: string | null;
  } | null>(null);
  const [error, setError] = useState<CoverPanelFailure | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [detectedPageCount, setDetectedPageCount] = useState<number | null>(null);
  const [designs, setDesigns] = useState<CoverDesignRow[]>([]);

  const applyPanel = useCallback((state: CoverPanelState) => {
    setPanel(state);
    setForm(formFromSetup(state.setup));
    setDetectedPageCount(state.detected_page_count);
    setSetupDirty(false);
  }, []);

  const fail = useCallback((failure: CoverPanelFailure) => {
    setError(failure);
  }, []);

  const {
    fields: variableFields,
    dirty: variablesDirty,
    saving: variablesSaving,
    sync: syncVariables,
    add: addVariable,
    updateName: updateVariableName,
    updateValue: updateVariableValue,
    toggleFormatting: toggleVariableFormatting,
    remove: removeVariable,
    save: saveVariables,
  } = useCoverVariables({ bookPath, onFailure: fail, onSaved: setPanel });

  const load = useCallback(async () => {
    setBusy("load");
    const result = await commands.coverPanelState(bookPath, profile);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error);
      return;
    }
    applyPanel(result.data);
    syncVariables(result.data);
    setPreview(storedPreview(result.data));
    setWrapPreview(storedWrapPreview(result.data));
  }, [applyPanel, bookPath, fail, profile, syncVariables]);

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

  const update = <K extends keyof CoverFormState>(field: K, value: CoverFormState[K]) => {
    setForm((previous) => ({ ...previous, [field]: value }));
    setSetupDirty(true);
    setWrapPreview(null);
  };

  const openVariablesFile = async () => {
    if (!panel?.custom_variables_path) return;
    const result = await commands.openFile(panel.custom_variables_path);
    if (result.status === "error") {
      fail({ code: "resource_failure", message: result.error });
    }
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
      t(ARTWORK_COPY[slot].chooseTitle),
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
    toast.success(t(ARTWORK_COPY[slot].setToast));
  };

  const clearArtwork = async (slot: CoverArtworkSlot) => {
    const question = t(ARTWORK_COPY[slot].removeConfirm);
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
      use_front_artwork_on_wrap: form.useFrontArtworkOnWrap,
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
    setPanel((previous) =>
      previous
        ? {
            ...previous,
            preview_path: result.data.path,
            preview_revision: result.data.revision,
            preview_content_sha256: result.data.content_sha256,
            preview_stale: false,
          }
        : previous
    );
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

  // Transport value only: the profile command resolves the generated PDF
  // count and returns the effective count it rendered with.
  const pageCountValue = (): number => Number.parseInt(form.pageCount, 10) || 0;

  const refreshPageCount = async () => {
    if (!profile) return;
    setError(null);
    setBusy("page-count");
    const result = await commands.coverProfilePageCount(bookPath, profile);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error);
      return;
    }
    setDetectedPageCount(result.data);
    if (result.data != null) {
      setForm((previous) => ({ ...previous, pageCount: String(result.data) }));
      setWrapPreview(null);
    } else {
      toast.info(t("cover.setup.pageCountMissing"));
    }
  };

  const previewWrap = async () => {
    setError(null);
    setBusy("preview-wrap");
    const result = await commands.coverPreviewWrap(bookPath, pageCountValue(), profile);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error);
      return;
    }
    setDetectedPageCount(result.data.detected_page_count);
    setForm((previous) => ({
      ...previous,
      pageCount: String(result.data.page_count),
    }));
    setWrapPreview({
      path: result.data.path,
      revision: result.data.revision,
      edgesPath: result.data.printed_edges_path ?? null,
    });
    if (result.data.printed_edges_error) {
      toast.warning(
        t("cover.toasts.printedEdgesFailed", {
          message: result.data.printed_edges_error,
        })
      );
    }
  };

  const exportWrap = async () => {
    setError(null);
    setBusy("export");
    const result = await commands.coverExportWrap(bookPath, pageCountValue(), profile);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error);
      return;
    }
    applyPanel(result.data.panel);
    toast.success(t("cover.toasts.exported"));
    if (result.data.printed_edges_error) {
      toast.warning(
        t("cover.toasts.printedEdgesFailed", {
          message: result.data.printed_edges_error,
        })
      );
    }
  };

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
        <div className="space-y-2 border-t pt-3" data-testid="cover-edge-artwork">
          <div>
            <h4 className="text-sm font-medium">{t("cover.artwork.edgesTitle")}</h4>
            <p className="text-xs text-muted-foreground">{t("cover.artwork.edgesHint")}</p>
          </div>
          <ArtworkRow
            slot="edge_top"
            file={panel?.artwork.edge_top ?? null}
            busy={busy}
            onChoose={() => void chooseArtwork("edge_top")}
            onClear={() => void clearArtwork("edge_top")}
          />
          <ArtworkRow
            slot="edge_side"
            file={panel?.artwork.edge_side ?? null}
            busy={busy}
            onChoose={() => void chooseArtwork("edge_side")}
            onClear={() => void clearArtwork("edge_side")}
          />
          <ArtworkRow
            slot="edge_bottom"
            file={panel?.artwork.edge_bottom ?? null}
            busy={busy}
            onChoose={() => void chooseArtwork("edge_bottom")}
            onClear={() => void clearArtwork("edge_bottom")}
          />
        </div>
      </section>

      <CoverVariablesSection
        fields={variableFields}
        dirty={variablesDirty}
        busy={busy !== null || variablesSaving}
        error={panel?.custom_variables_error ?? null}
        onAdd={addVariable}
        onSave={() => {
          setError(null);
          void saveVariables();
        }}
        onUpdateName={updateVariableName}
        onUpdateValue={updateVariableValue}
        onToggleFormatting={toggleVariableFormatting}
        onRemove={removeVariable}
        onOpenFile={() => void openVariablesFile()}
        onReload={() => void load()}
      />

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
            setDetectedPageCount(null);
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
          <div className="space-y-1 text-sm">
            <div className="flex items-center justify-between gap-2">
              <label htmlFor="cover-page-count">{t("cover.setup.pageCount")}</label>
              <button
                type="button"
                className="text-xs text-sky-300 hover:text-sky-200 disabled:opacity-50"
                data-testid="cover-refresh-page-count"
                disabled={busy !== null}
                onClick={() => void refreshPageCount()}
              >
                {t("cover.setup.refreshPageCount")}
              </button>
            </div>
            <input
              id="cover-page-count"
              type="number"
              min="1"
              step="1"
              className={`w-full rounded-md border px-2 py-1 ${
                detectedPageCount !== null ? "bg-muted" : "bg-background"
              }`}
              data-testid="cover-page-count"
              value={form.pageCount}
              readOnly={detectedPageCount !== null}
              onChange={(event) => update("pageCount", event.target.value)}
            />
            {detectedPageCount !== null && (
              <span
                className="block text-xs text-muted-foreground"
                data-testid="cover-page-count-detected"
              >
                {t("cover.setup.pageCountDetected")}
              </span>
            )}
          </div>
        </div>
        <label className="flex items-start gap-2 text-sm">
          <input
            type="checkbox"
            className="mt-1"
            data-testid="cover-use-front-artwork-on-wrap"
            checked={form.useFrontArtworkOnWrap}
            onChange={(event) => update("useFrontArtworkOnWrap", event.target.checked)}
          />
          <span>
            <span className="block">{t("cover.setup.useFrontArtworkOnWrap")}</span>
            <span className="block text-xs text-muted-foreground">
              {t("cover.setup.useFrontArtworkOnWrapHint")}
            </span>
          </span>
        </label>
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
            aria-busy={busy === "preview"}
            onClick={previewFront}
            disabled={busy !== null || variablesDirty}
          >
            {busy === "preview" && (
              <LoaderCircle
                aria-hidden="true"
                data-testid="cover-ebook-preview-spinner"
                className="size-4 motion-safe:animate-spin"
              />
            )}
            {busy === "preview"
              ? t("cover.preview.renderingFront")
              : t("cover.ebook.preview")}
          </Button>
          <Button
            type="button"
            size="sm"
            data-testid="cover-use-as-ebook"
            aria-label="Use as ebook cover"
            onClick={adoptFront}
            disabled={busy !== null || !preview || panel?.preview_stale}
          >
            Use as ebook cover
          </Button>
        </div>
        {busy === "preview" && (
          <p
            className="flex items-center gap-2 text-sm text-muted-foreground"
            data-testid="cover-ebook-preview-loading"
            role="status"
            aria-live="polite"
          >
            <LoaderCircle aria-hidden="true" className="size-4 motion-safe:animate-spin" />
            <span>{t("cover.preview.wait")}</span>
          </p>
        )}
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
            aria-busy={busy === "preview-wrap"}
            onClick={previewWrap}
            disabled={busy !== null || !panel?.setup || setupDirty || variablesDirty}
          >
            {busy === "preview-wrap" && (
              <LoaderCircle
                aria-hidden="true"
                data-testid="cover-wrap-preview-spinner"
                className="size-4 motion-safe:animate-spin"
              />
            )}
            {busy === "preview-wrap"
              ? t("cover.preview.renderingWrap")
              : t("cover.wrap.preview")}
          </Button>
          <Button
            type="button"
            size="sm"
            data-testid="cover-wrap-export"
            aria-busy={busy === "export"}
            onClick={exportWrap}
            disabled={busy !== null || !panel?.setup || setupDirty || variablesDirty}
          >
            {busy === "export" && (
              <LoaderCircle
                aria-hidden="true"
                data-testid="cover-wrap-export-spinner"
                className="size-4 motion-safe:animate-spin"
              />
            )}
            {busy === "export" ? t("cover.wrap.exporting") : t("cover.wrap.export")}
          </Button>
        </div>}
        {profile && busy === "preview-wrap" && (
          <p
            className="flex items-center gap-2 text-sm text-muted-foreground"
            data-testid="cover-wrap-preview-loading"
            role="status"
            aria-live="polite"
          >
            <LoaderCircle aria-hidden="true" className="size-4 motion-safe:animate-spin" />
            <span>{t("cover.preview.wait")}</span>
          </p>
        )}
        {profile && busy === "export" && (
          <p
            className="flex items-center gap-2 text-sm text-muted-foreground"
            data-testid="cover-wrap-export-loading"
            role="status"
            aria-live="polite"
          >
            <LoaderCircle aria-hidden="true" className="size-4 motion-safe:animate-spin" />
            <span>{t("cover.preview.wait")}</span>
          </p>
        )}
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
              className="h-auto px-0 text-sky-300 hover:text-sky-200"
              data-testid="cover-open-wrap-preview"
              onClick={() => void commands.openFile(wrapPreview.path)}
            >
              {t("cover.wrap.openPreview")}
            </Button>
            {wrapPreview.edgesPath && (
              <Button
                type="button"
                variant="link"
                size="sm"
                className="h-auto px-0 text-sky-300 hover:text-sky-200"
                data-testid="cover-open-printed-edges-preview"
                onClick={() => void commands.openFile(wrapPreview.edgesPath!)}
              >
                {t("cover.printedEdges.openPreview")}
              </Button>
            )}
          </div>
        )}
        <div
          className="space-y-2 rounded border bg-background/40 p-3 text-sm"
          data-testid="cover-export-state"
          data-state={panel?.export_state ?? "never_exported"}
        >
          <p>{t(`cover.exportState.${panel?.export_state ?? "never_exported"}`)}</p>
          <div
            className="flex flex-wrap items-center gap-3 text-xs text-muted-foreground"
            data-testid="cover-printed-edges-state"
            data-state={panel?.printed_edges_state ?? "never_exported"}
          >
            <span>
              {t("cover.printedEdges.title")}:{" "}
              {t(`cover.exportState.${panel?.printed_edges_state ?? "never_exported"}`)}
            </span>
            {panel?.printed_edges_path && (
              <Button
                type="button"
                variant="link"
                size="sm"
                className="h-auto px-0 text-sky-300 hover:text-sky-200"
                onClick={() => void commands.openFile(panel.printed_edges_path!)}
              >
                {t("cover.printedEdges.open")}
              </Button>
            )}
          </div>
          {lastExport && panel?.export_state !== "missing" && (
            <div className="flex flex-wrap items-center gap-3">
              <Button
                type="button"
                variant="link"
                size="sm"
                className="h-auto px-0 text-sky-300 hover:text-sky-200"
                data-testid="cover-open-export"
                onClick={() => void commands.openFile(lastExport.path)}
              >
                {t("cover.output.openExport")}
              </Button>
              {lastExport.measurements_path && (
                <Button
                  type="button"
                  variant="link"
                  size="sm"
                  className="h-auto px-0 text-sky-300 hover:text-sky-200"
                  data-testid="cover-open-measurements"
                  onClick={() => void commands.openFile(lastExport.measurements_path!)}
                >
                  {t("cover.output.openMeasurements")}
                </Button>
              )}
            </div>
          )}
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
