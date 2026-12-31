import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Copy, Minimize2, PencilLine, RefreshCw, Settings2, Trash, Upload } from "lucide-react";
import { toast } from "sonner";
import {
  commands,
  type ContentImageChapterOption,
  type ContentImageImportConflict,
  type ContentImageImportDecision,
  type ContentImageLayoutSettings,
  type ContentImageRow,
  type ContentImagesState,
} from "../bindings";
import { useAppContext } from "../contexts/AppContext";
import { setViewedBook } from "../contexts/actions";
import { ConfirmDialog } from "./ConfirmDialog";
import { ContentImageAttributesDialog } from "./ContentImageAttributesDialog";
import { ContentImageImportConflictDialog } from "./ContentImageImportConflictDialog";
import { ImagePreviewDialog } from "./ImagePreviewDialog";
import { PromptDialog } from "./PromptDialog";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";

const IMAGE_FILTER_EXTENSIONS = ["png", "jpg", "jpeg"];

function fileSize(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${bytes} B`;
}

function fileName(relativePath: string): string {
  return relativePath.split("/").pop() ?? relativePath;
}

interface PendingImport {
  bookPath: string;
  sources: string[];
  conflicts: ContentImageImportConflict[];
}

export function ContentImagesTab() {
  const { t } = useTranslation();
  const { state, dispatch } = useAppContext();
  const activeBook =
    state.viewedBookIndex !== null ? state.books[state.viewedBookIndex] ?? null : null;
  const activePath = activeBook?.path ?? null;
  const activePathRef = useRef<string | null>(activePath);
  activePathRef.current = activePath;
  const [images, setImages] = useState<ContentImageRow[]>([]);
  const [chapters, setChapters] = useState<ContentImageChapterOption[]>([]);
  const [hasDedication, setHasDedication] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<ContentImageRow | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [pendingImport, setPendingImport] = useState<PendingImport | null>(null);
  const [attributesTarget, setAttributesTarget] = useState<ContentImageRow | null>(null);
  const [attributesError, setAttributesError] = useState<string | null>(null);
  const [renameTarget, setRenameTarget] = useState<ContentImageRow | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<ContentImageRow | null>(null);
  const [optimizeConfirmOpen, setOptimizeConfirmOpen] = useState(false);

  useEffect(() => {
    let cancelled = false;
    setPreview(null);
    setPendingImport(null);
    setAttributesTarget(null);
    setAttributesError(null);
    setRenameTarget(null);
    setDeleteTarget(null);
    setOptimizeConfirmOpen(false);
    setBusy(null);
    if (!activePath) {
      setImages([]);
      setChapters([]);
      setHasDedication(false);
      setLoading(false);
      setError(null);
      return;
    }
    setImages([]);
    setChapters([]);
    setHasDedication(false);
    setError(null);
    setLoading(true);
    commands
      .contentImagesState(activePath)
      .then((result) => {
        if (cancelled) return;
        if (result.status === "error") {
          setError(result.error);
          setImages([]);
          setChapters([]);
          setHasDedication(false);
          return;
        }
        setImages(result.data.images);
        setChapters(result.data.chapters);
        setHasDedication(result.data.has_dedication);
      })
      .catch((reason) => {
        if (cancelled) return;
        setError(String(reason));
        setImages([]);
        setChapters([]);
        setHasDedication(false);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [activePath]);

  const fail = (message: string) => {
    setError(message);
    toast.error(message);
  };

  const applyStateFor = (bookPath: string, updated: ContentImagesState) => {
    if (activePathRef.current !== bookPath) return;
    setImages(updated.images);
    setChapters(updated.chapters);
    setHasDedication(updated.has_dedication);
    setError(null);
  };

  const copySyntax = async (row: ContentImageRow) => {
    try {
      await navigator.clipboard.writeText(row.syntax);
      toast.success(t("contentImages.copied", { name: row.relative_path }));
    } catch (reason) {
      toast.error(t("contentImages.copyFailed"), { description: String(reason) });
    }
  };

  const imageFilters = (): [string, string[]][] => [
    [t("contentImages.imageFilter"), IMAGE_FILTER_EXTENSIONS],
  ];

  const importImages = async () => {
    if (!activePath) return;
    const bookPath = activePath;
    setError(null);
    const picked = await commands.selectFiles(
      t("contentImages.importPickerTitle"),
      imageFilters()
    );
    if (picked.status === "error") {
      fail(picked.error);
      return;
    }
    if (picked.data.length === 0) return;
    setBusy("import");
    try {
      const result = await commands.contentImagesImport(bookPath, picked.data, []);
      if (result.status === "error") {
        fail(result.error);
        return;
      }
      if (result.data.status === "needs_decisions") {
        if (activePathRef.current === bookPath) {
          setPendingImport({
            bookPath,
            sources: picked.data,
            conflicts: result.data.conflicts,
          });
        }
        return;
      }
      applyStateFor(bookPath, result.data.state);
      toast.success(t("contentImages.imported"));
    } catch (reason) {
      fail(String(reason));
    } finally {
      setBusy(null);
    }
  };

  const resolveImport = async (decisions: ContentImageImportDecision[]) => {
    const pending = pendingImport;
    if (!pending) return;
    setBusy("import");
    setError(null);
    try {
      const result = await commands.contentImagesImport(
        pending.bookPath,
        pending.sources,
        decisions
      );
      if (result.status === "error") {
        setPendingImport(null);
        fail(result.error);
        return;
      }
      if (result.data.status === "needs_decisions") {
        if (activePathRef.current === pending.bookPath) {
          setPendingImport({ ...pending, conflicts: result.data.conflicts });
        }
        return;
      }
      applyStateFor(pending.bookPath, result.data.state);
      setPendingImport(null);
      toast.success(t("contentImages.imported"));
    } catch (reason) {
      setPendingImport(null);
      fail(String(reason));
    } finally {
      setBusy(null);
    }
  };

  const optimizeImages = async () => {
    if (!activePath) return;
    const bookPath = activePath;
    setBusy("optimize");
    setError(null);
    try {
      const result = await commands.contentImagesOptimize(bookPath);
      if (result.status === "error") {
        fail(result.error);
        return;
      }
      applyStateFor(bookPath, result.data.state);
      if (result.data.optimized === 0) {
        toast.success(t("contentImages.optimizedNone"));
      } else {
        toast.success(
          t("contentImages.optimized", {
            count: result.data.optimized,
            before: fileSize(result.data.bytes_before),
            after: fileSize(result.data.bytes_after),
          })
        );
      }
    } catch (reason) {
      fail(String(reason));
    } finally {
      setBusy(null);
    }
  };

  const replaceImage = async (row: ContentImageRow) => {
    if (!activePath) return;
    const bookPath = activePath;
    setError(null);
    const picked = await commands.selectFile(
      t("contentImages.replacePickerTitle"),
      imageFilters()
    );
    if (picked.status === "error") {
      fail(picked.error);
      return;
    }
    if (!picked.data) return;
    setBusy(`replace-${row.relative_path}`);
    try {
      const result = await commands.contentImagesReplace(
        bookPath,
        row.relative_path,
        picked.data
      );
      if (result.status === "error") {
        fail(result.error);
        return;
      }
      applyStateFor(bookPath, result.data);
      toast.success(t("contentImages.replaced", { name: row.relative_path }));
    } catch (reason) {
      fail(String(reason));
    } finally {
      setBusy(null);
    }
  };

  const submitRename = async (newFileName: string) => {
    const target = renameTarget;
    if (!target || !activePath) return;
    const bookPath = activePath;
    setRenameTarget(null);
    setBusy(`rename-${target.relative_path}`);
    setError(null);
    try {
      const result = await commands.contentImagesRename(
        bookPath,
        target.relative_path,
        newFileName
      );
      if (result.status === "error") {
        fail(result.error);
        return;
      }
      applyStateFor(bookPath, result.data);
      toast.success(t("contentImages.renamed", { name: target.relative_path }));
    } catch (reason) {
      fail(String(reason));
    } finally {
      setBusy(null);
    }
  };

  const saveAttributes = async (settings: ContentImageLayoutSettings) => {
    const target = attributesTarget;
    if (!target || !activePath) return;
    const bookPath = activePath;
    setBusy(`attributes-${target.relative_path}`);
    setAttributesError(null);
    setError(null);
    try {
      const result = await commands.contentImagesSaveLayout(
        bookPath,
        target.relative_path,
        settings
      );
      if (result.status === "error") {
        setAttributesError(result.error);
        fail(result.error);
        return;
      }
      applyStateFor(bookPath, result.data);
      setAttributesTarget(null);
      toast.success(
        t("contentImages.attributesDialog.saved", { name: target.relative_path })
      );
    } catch (reason) {
      const message = String(reason);
      setAttributesError(message);
      fail(message);
    } finally {
      setBusy(null);
    }
  };

  const confirmDelete = async () => {
    const target = deleteTarget;
    if (!target || !activePath) return;
    const bookPath = activePath;
    setBusy(`delete-${target.relative_path}`);
    setError(null);
    try {
      const result = await commands.contentImagesDelete(bookPath, target.relative_path);
      if (result.status === "error") {
        fail(result.error);
        return;
      }
      applyStateFor(bookPath, result.data);
      toast.success(t("contentImages.deleted", { name: target.relative_path }));
    } catch (reason) {
      fail(String(reason));
    } finally {
      setBusy(null);
      setDeleteTarget(null);
    }
  };

  const renameDescription = renameTarget?.used
    ? `${t("contentImages.renameDescription")} ${t("contentImages.renameUsedWarning")}`
    : t("contentImages.renameDescription");

  return (
    <div className="space-y-4" data-testid="content-images-tab">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h2 className="text-lg font-semibold">{t("contentImages.title")}</h2>
          <p className="text-sm text-muted-foreground">{t("contentImages.subtitle")}</p>
        </div>
        <div className="flex flex-wrap items-end gap-2">
          <label className="flex items-center gap-2 text-sm font-medium">
            <span className="whitespace-nowrap">{t("contentImages.book.label")}</span>
            <select
              aria-label={t("contentImages.book.label")}
              className="h-9 min-w-48 rounded-md border border-input bg-background px-2 text-sm text-foreground"
              value={activeBook && state.viewedBookIndex !== null ? state.viewedBookIndex : ""}
              disabled={state.books.length === 0}
              onChange={(event) => {
                const value = event.target.value;
                dispatch(setViewedBook(value === "" ? null : Number(value)));
              }}
            >
              <option value="">
                {state.books.length === 0
                  ? t("contentImages.book.noBooks")
                  : t("contentImages.book.choose")}
              </option>
              {state.books.map((book, index) => (
                <option key={book.path} value={index}>
                  {book.display_name}
                </option>
              ))}
            </select>
          </label>
          <Button
            type="button"
            variant="outline"
            data-testid="content-images-optimize"
            disabled={!activeBook || busy !== null || images.length === 0}
            onClick={() => setOptimizeConfirmOpen(true)}
          >
            <Minimize2 className="mr-2 h-4 w-4" />
            {t("contentImages.optimize")}
          </Button>
          <Button
            type="button"
            variant="outline"
            data-testid="content-images-import"
            disabled={!activeBook || busy !== null}
            onClick={() => void importImages()}
          >
            <Upload className="mr-2 h-4 w-4" />
            {t("contentImages.import")}
          </Button>
        </div>
      </div>

      {error && (
        <div
          className="rounded border border-destructive/40 bg-destructive/10 p-3 text-sm text-destructive"
          data-testid="content-images-error"
          role="alert"
        >
          {error}
        </div>
      )}

      {(!error || images.length > 0) &&
        (!activeBook ? (
          <p
            className="rounded border border-dashed p-6 text-sm text-muted-foreground"
            data-testid="content-images-empty"
          >
            {state.books.length === 0
              ? t("contentImages.emptyNoBooks")
              : t("contentImages.emptyChooseBook")}
          </p>
        ) : loading ? (
          <p
            className="rounded border border-dashed p-6 text-sm text-muted-foreground"
            data-testid="content-images-loading"
          >
            {t("contentImages.loading")}
          </p>
        ) : images.length === 0 ? (
          <p
            className="rounded border border-dashed p-6 text-sm text-muted-foreground"
            data-testid="content-images-empty"
          >
            {t("contentImages.empty")}
          </p>
        ) : (
          <div className="grid gap-3 xl:grid-cols-2" data-testid="content-images-list" data-cat-perch="panel">
            {images.map((row) => (
              <article
                key={row.relative_path}
                className="rounded-lg border bg-card p-3"
                data-testid={`content-image-row-${row.relative_path}`}
                data-used={row.used}
              >
                <div className="flex gap-3">
                  <button
                    type="button"
                    className="h-28 w-28 shrink-0 cursor-pointer overflow-hidden rounded-md border bg-muted transition-colors hover:border-primary focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
                    data-testid={`content-image-preview-${row.relative_path}`}
                    aria-label={t("contentImages.preview", { name: row.relative_path })}
                    onClick={() => setPreview(row)}
                  >
                    <img
                      src={`${convertFileSrc(row.path)}?v=${row.revision}`}
                      alt={t("contentImages.thumbnailAlt", { name: row.relative_path })}
                      className="h-full w-full object-contain"
                      draggable={false}
                      loading="lazy"
                      data-testid={`content-image-thumbnail-${row.relative_path}`}
                    />
                  </button>
                  <div className="min-w-0 flex-1 space-y-2">
                    <div className="flex items-start justify-between gap-2">
                      <h3
                        className="truncate text-sm font-medium"
                        title={row.relative_path}
                      >
                        {row.relative_path}
                      </h3>
                      <Badge
                        variant={row.used || row.layout.placement ? "secondary" : "outline"}
                        data-testid={`content-image-usage-${row.relative_path}`}
                      >
                        {row.layout.placement
                          ? t("contentImages.autoPlaced")
                          : row.used
                            ? t("contentImages.used")
                            : t("contentImages.unused")}
                      </Badge>
                    </div>
                    <p
                      className="text-xs text-muted-foreground"
                      data-testid={`content-image-facts-${row.relative_path}`}
                    >
                      {row.width_px > 0
                        ? `${row.width_px} × ${row.height_px}`
                        : t("contentImages.unreadable")}
                      {` · ${fileSize(row.byte_size)}`}
                    </p>
                    <div className="flex items-center gap-1 rounded-md border bg-muted/40 py-0.5 pl-2 pr-1">
                      <code
                        className="min-w-0 flex-1 truncate font-mono text-xs"
                        title={row.syntax}
                        data-testid={`content-image-syntax-${row.relative_path}`}
                      >
                        {row.syntax}
                      </code>
                      <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-7 w-7 shrink-0"
                        data-testid={`content-image-copy-${row.relative_path}`}
                        aria-label={t("contentImages.copyLabel", { name: row.relative_path })}
                        title={t("contentImages.copy")}
                        onClick={() => void copySyntax(row)}
                      >
                        <Copy className="h-4 w-4" />
                      </Button>
                    </div>
                    {row.layout.placement && (
                      <p
                        className="text-xs text-muted-foreground"
                        data-testid={`content-image-auto-placed-${row.relative_path}`}
                      >
                        {t("contentImages.autoPlacedNote")}
                      </p>
                    )}
                    <div className="flex flex-wrap items-center gap-1">
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="h-7 px-2 text-xs"
                        data-testid={`content-image-attributes-${row.relative_path}`}
                        aria-label={t("contentImages.attributesLabel", {
                          name: row.relative_path,
                        })}
                        disabled={busy !== null}
                        onClick={() => {
                          setAttributesError(null);
                          setAttributesTarget(row);
                        }}
                      >
                        <Settings2 className="mr-1 h-3.5 w-3.5" />
                        {t("contentImages.attributes")}
                      </Button>
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="h-7 px-2 text-xs"
                        data-testid={`content-image-rename-${row.relative_path}`}
                        aria-label={t("contentImages.renameLabel", {
                          name: row.relative_path,
                        })}
                        disabled={busy !== null}
                        onClick={() => setRenameTarget(row)}
                      >
                        <PencilLine className="mr-1 h-3.5 w-3.5" />
                        {t("contentImages.rename")}
                      </Button>
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="h-7 px-2 text-xs"
                        data-testid={`content-image-replace-${row.relative_path}`}
                        aria-label={t("contentImages.replaceLabel", {
                          name: row.relative_path,
                        })}
                        disabled={busy !== null}
                        onClick={() => void replaceImage(row)}
                      >
                        <RefreshCw className="mr-1 h-3.5 w-3.5" />
                        {t("contentImages.replace")}
                      </Button>
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="h-7 px-2 text-xs text-destructive hover:text-destructive"
                        data-testid={`content-image-delete-${row.relative_path}`}
                        aria-label={t("contentImages.deleteLabel", {
                          name: row.relative_path,
                        })}
                        disabled={busy !== null}
                        onClick={() => setDeleteTarget(row)}
                      >
                        <Trash className="mr-1 h-3.5 w-3.5" />
                        {t("contentImages.delete")}
                      </Button>
                    </div>
                  </div>
                </div>
              </article>
            ))}
          </div>
        ))}

      <ContentImageImportConflictDialog
        conflicts={pendingImport?.conflicts ?? []}
        busy={busy === "import"}
        onCancel={() => {
          if (busy !== "import") setPendingImport(null);
        }}
        onResolve={(decisions) => void resolveImport(decisions)}
      />

      <ContentImageAttributesDialog
        open={attributesTarget !== null}
        imagePath={attributesTarget?.relative_path ?? ""}
        initialSettings={attributesTarget?.layout ?? null}
        chapters={chapters}
        hasDedication={hasDedication}
        busy={busy !== null}
        error={attributesError}
        onCancel={() => {
          if (busy === null) {
            setAttributesTarget(null);
            setAttributesError(null);
          }
        }}
        onSubmit={(settings) => void saveAttributes(settings)}
      />

      <PromptDialog
        open={renameTarget !== null}
        onOpenChange={(open) => {
          if (!open) setRenameTarget(null);
        }}
        title={t("contentImages.renameTitle")}
        description={renameDescription}
        label={t("contentImages.renameField")}
        initialValue={renameTarget ? fileName(renameTarget.relative_path) : ""}
        confirmText={t("contentImages.renameConfirm")}
        busy={busy !== null}
        onSubmit={(value) => void submitRename(value)}
      />

      <ConfirmDialog
        open={optimizeConfirmOpen}
        onOpenChange={(open) => {
          if (busy === null) setOptimizeConfirmOpen(open);
        }}
        title={t("contentImages.optimizeTitle")}
        description={t("contentImages.optimizeDescription")}
        confirmText={t("contentImages.optimizeConfirm")}
        variant="destructive"
        onConfirm={() => void optimizeImages()}
        onCancel={() => setOptimizeConfirmOpen(false)}
      />

      <ConfirmDialog
        open={deleteTarget !== null}
        onOpenChange={(open) => {
          if (!open) setDeleteTarget(null);
        }}
        title={
          deleteTarget?.used
            ? t("contentImages.deleteUsedTitle")
            : t("contentImages.deleteTitle")
        }
        description={
          deleteTarget?.used
            ? t("contentImages.deleteUsedDescription")
            : t("contentImages.deleteDescription")
        }
        confirmText={t("contentImages.deleteConfirm")}
        variant="destructive"
        onConfirm={() => void confirmDelete()}
        onCancel={() => setDeleteTarget(null)}
      />

      <ImagePreviewDialog
        open={preview !== null}
        onOpenChange={(open) => {
          if (!open) setPreview(null);
        }}
        src={preview ? `${convertFileSrc(preview.path)}?v=${preview.revision}` : ""}
        alt={preview ? t("contentImages.previewAlt", { name: preview.relative_path }) : ""}
      />
    </div>
  );
}
