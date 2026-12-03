import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { convertFileSrc } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { commands, type CoverDesignRow, type CoverDesignsState } from "../bindings";
import { Button } from "./ui/button";
import { ConfirmDialog } from "./ConfirmDialog";
import { PromptDialog } from "./PromptDialog";

type PromptRequest =
  | { kind: "create" }
  | { kind: "import"; source: string }
  | { kind: "duplicate"; row: CoverDesignRow }
  | { kind: "rename"; row: CoverDesignRow };

function baseName(path: string): string {
  const file = path.split(/[\\/]/).pop() ?? "design";
  return file.replace(/\.designcraft$/i, "");
}

export function CoverDesignsTab() {
  const { t } = useTranslation();
  const [rows, setRows] = useState<CoverDesignRow[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [prompt, setPrompt] = useState<PromptRequest | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<CoverDesignRow | null>(null);

  const fail = useCallback((message: string) => {
    setError(message);
    toast.error(message);
  }, []);

  const apply = useCallback((state: CoverDesignsState) => {
    setRows(state.designs);
  }, []);

  const load = useCallback(async () => {
    setBusy("load");
    const result = await commands.coverDesignsState();
    setBusy(null);
    if (result.status === "error") {
      fail(result.error.message);
      return;
    }
    apply(result.data);
  }, [apply, fail]);

  useEffect(() => {
    void load();
  }, [load]);

  const create = async (name: string) => {
    setError(null);
    setBusy("create");
    const result = await commands.coverDesignCreate(name);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error.message);
      return;
    }
    apply(result.data);
    toast.success(t("cover.designs.created"));
  };

  const importDesign = async () => {
    const picked = await commands.selectFile(t("cover.designs.importTitle"), [
      ["DesignCraft", ["designcraft"]],
    ]);
    if (picked.status === "error") {
      fail(picked.error);
      return;
    }
    if (!picked.data) return;
    setPrompt({ kind: "import", source: picked.data });
  };

  const duplicate = async (row: CoverDesignRow, name: string) => {
    setError(null);
    setBusy(`duplicate-${row.name}`);
    const result = await commands.coverDesignDuplicate(row.name, name);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error.message);
      return;
    }
    apply(result.data);
    toast.success(t("cover.designs.duplicated"));
  };

  const rename = async (row: CoverDesignRow, name: string) => {
    if (name === row.name) return;
    setError(null);
    setBusy(`rename-${row.name}`);
    const result = await commands.coverDesignRename(row.name, name);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error.message);
      return;
    }
    apply(result.data);
    toast.success(t("cover.designs.renamed"));
  };

  const remove = async (row: CoverDesignRow) => {
    setError(null);
    setBusy(`delete-${row.name}`);
    const result = await commands.coverDesignDelete(row.name);
    setBusy(null);
    if (result.status === "error") {
      fail(result.error.message);
      return;
    }
    apply(result.data);
    toast.success(t("cover.designs.deleted"));
  };

  const submitPrompt = (name: string) => {
    const request = prompt;
    setPrompt(null);
    if (!request) return;
    switch (request.kind) {
      case "create":
        void create(name);
        break;
      case "import":
        void (async () => {
          setError(null);
          setBusy("import");
          const result = await commands.coverDesignImport(request.source, name);
          setBusy(null);
          if (result.status === "error") {
            fail(result.error.message);
            return;
          }
          apply(result.data);
          toast.success(t("cover.designs.imported"));
        })();
        break;
      case "duplicate":
        void duplicate(request.row, name);
        break;
      case "rename":
        void rename(request.row, name);
        break;
    }
  };

  const promptTitle = prompt
    ? t(
        prompt.kind === "create"
          ? "cover.designs.createTitle"
          : prompt.kind === "import"
            ? "cover.designs.import"
            : prompt.kind === "duplicate"
              ? "cover.designs.duplicateTitle"
              : "cover.designs.renameTitle"
      )
    : "";
  const promptDescription = prompt
    ? t(
        prompt.kind === "create"
          ? "cover.designs.createDescription"
          : prompt.kind === "import"
            ? "cover.designs.importDescription"
            : prompt.kind === "duplicate"
              ? "cover.designs.duplicateDescription"
              : "cover.designs.renameDescription",
        {
          name:
            prompt.kind === "duplicate" || prompt.kind === "rename"
              ? prompt.row.name
              : "",
        }
      )
    : undefined;
  const promptInitial =
    prompt?.kind === "import"
      ? baseName(prompt.source)
      : prompt?.kind === "duplicate"
        ? `${prompt.row.name} copy`
        : prompt?.kind === "rename"
          ? prompt.row.name
          : "";

  const open = async (row: CoverDesignRow) => {
    const resolved = await commands.coverDesignPath(row.name);
    if (resolved.status === "error") {
      fail(resolved.error.message);
      return;
    }
    const opened = await commands.openFile(resolved.data);
    if (opened.status === "error") {
      fail(opened.error);
    }
  };

  return (
    <div className="space-y-4" data-testid="cover-designs-tab">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h2 className="text-lg font-semibold">{t("cover.designs.title")}</h2>
          <p className="text-sm text-muted-foreground">{t("cover.designs.subtitle")}</p>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            size="sm"
            data-testid="cover-design-create"
            onClick={() => setPrompt({ kind: "create" })}
            disabled={busy !== null}
          >
            {t("cover.designs.create")}
          </Button>
          <Button
            type="button"
            variant="outline"
            size="sm"
            data-testid="cover-design-import"
            onClick={() => void importDesign()}
            disabled={busy !== null}
          >
            {t("cover.designs.import")}
          </Button>
        </div>
      </div>

      {error && (
        <div
          className="rounded border border-destructive/40 bg-destructive/10 p-3 text-sm text-destructive"
          data-testid="cover-designs-error"
          role="alert"
        >
          {error}
        </div>
      )}

      {rows.length === 0 ? (
        <p className="rounded border border-dashed p-6 text-sm text-muted-foreground" data-testid="cover-designs-empty">
          {t("cover.designs.empty")}
        </p>
      ) : (
        <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3" data-testid="cover-designs-list">
          {rows.map((row) => (
            <article
              key={row.name}
              className="space-y-3 rounded-lg border bg-card p-3"
              data-testid={`cover-design-row-${row.name}`}
              data-used-by={row.used_by.length}
            >
              <div className="flex gap-3">
                <div className="h-28 w-20 shrink-0 overflow-hidden rounded border bg-muted">
                  {row.thumbnail_path ? (
                    <img
                      src={convertFileSrc(row.thumbnail_path)}
                      alt={t("cover.designs.thumbnailAlt", { name: row.name })}
                      className="h-full w-full object-cover"
                      data-testid={`cover-design-thumbnail-${row.name}`}
                    />
                  ) : (
                    <div className="flex h-full items-center justify-center text-xs text-muted-foreground">
                      {t("cover.designs.noThumbnail")}
                    </div>
                  )}
                </div>
                <div className="min-w-0 space-y-1">
                  <h3 className="truncate font-medium" title={row.name}>{row.name}</h3>
                  <p className="text-xs text-muted-foreground" data-testid={`cover-design-usage-${row.name}`}>
                    {row.used_by.length > 0
                      ? t("cover.designs.usedBy", { count: row.used_by.length })
                      : t("cover.designs.unused")}
                  </p>
                  {row.problem && (
                    <p className="text-xs text-destructive" data-testid={`cover-design-problem-${row.name}`}>
                      {row.problem}
                    </p>
                  )}
                </div>
              </div>
              <div className="flex flex-wrap gap-2">
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  data-testid={`cover-design-open-${row.name}`}
                  onClick={() => void open(row)}
                  disabled={busy !== null}
                >
                  {t("cover.designs.open")}
                </Button>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  data-testid={`cover-design-duplicate-${row.name}`}
                  onClick={() => setPrompt({ kind: "duplicate", row })}
                  disabled={busy !== null}
                >
                  {t("cover.designs.duplicate")}
                </Button>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  data-testid={`cover-design-rename-${row.name}`}
                  onClick={() => setPrompt({ kind: "rename", row })}
                  disabled={busy !== null}
                >
                  {t("cover.designs.rename")}
                </Button>
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  data-testid={`cover-design-delete-${row.name}`}
                  onClick={() => setDeleteTarget(row)}
                  disabled={busy !== null || row.used_by.length > 0}
                  title={row.used_by.length > 0 ? t("cover.designs.deleteInUse") : undefined}
                >
                  {t("cover.designs.delete")}
                </Button>
              </div>
            </article>
          ))}
        </div>
      )}

      <PromptDialog
        open={prompt !== null}
        onOpenChange={(open) => {
          if (!open) setPrompt(null);
        }}
        title={promptTitle}
        description={promptDescription}
        label={t("cover.designs.namePrompt")}
        initialValue={promptInitial}
        busy={busy !== null}
        onSubmit={submitPrompt}
      />
      <ConfirmDialog
        open={deleteTarget !== null}
        onOpenChange={(open) => {
          if (!open) setDeleteTarget(null);
        }}
        title={t("cover.designs.deleteTitle")}
        description={t("cover.designs.deleteConfirm", { name: deleteTarget?.name ?? "" })}
        variant="destructive"
        confirmText={t("cover.designs.delete")}
        onConfirm={() => {
          if (deleteTarget) void remove(deleteTarget);
        }}
        onCancel={() => setDeleteTarget(null)}
      />
    </div>
  );
}
