import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Asterisk, CaseUpper, Pencil, Trash2 } from "lucide-react";
import type {
  CoverFieldFormattingToggle,
  CoverFieldFormattingView,
  CoverFieldKind,
} from "../bindings";
import { Button } from "./ui/button";
import { Label } from "./ui/label";
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "./ui/tooltip";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "./ui/dialog";

export interface CoverFieldRow {
  id: string;
  name: string;
  kind: CoverFieldKind;
  value: string;
  defaultValue: string;
  formatting: CoverFieldFormattingView;
}

function singleLine(text: string): string {
  return text.replace(/\r?\n/g, " ");
}

interface CoverVariablesSectionProps {
  fields: CoverFieldRow[];
  dirty: boolean;
  busy: boolean;
  error: string | null;
  onAdd: () => void;
  onSave: () => void;
  onUpdateName: (id: string, name: string) => void;
  onUpdateValue: (id: string, value: string) => void;
  onToggleFormatting: (id: string, toggle: CoverFieldFormattingToggle) => void;
  onRemove: (id: string) => void;
  onOpenFile: () => void;
  onReload: () => void;
}

export function CoverVariablesSection({
  fields,
  dirty,
  busy,
  error,
  onAdd,
  onSave,
  onUpdateName,
  onUpdateValue,
  onToggleFormatting,
  onRemove,
  onOpenFile,
  onReload,
}: CoverVariablesSectionProps) {
  const { t } = useTranslation();
  const [editingId, setEditingId] = useState<string | null>(null);
  const locked = busy || error != null;
  const editing = fields.find((field) => field.id === editingId) ?? null;

  useEffect(() => {
    if (editingId && !fields.some((field) => field.id === editingId)) {
      setEditingId(null);
    }
  }, [editingId, fields]);

  const rowName = (field: CoverFieldRow) =>
    field.name || t("cover.variables.newVariable");

  return (
    <section className="space-y-3" data-testid="cover-fields" data-dirty={dirty}>
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div className="space-y-1">
          <h3 className="text-sm font-semibold">{t("cover.variables.title")}</h3>
          <p className="text-xs text-muted-foreground">{t("cover.variables.hint")}</p>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            variant="outline"
            size="sm"
            data-testid="cover-add-variable"
            disabled={locked}
            onClick={onAdd}
          >
            {t("cover.variables.add")}
          </Button>
          <Button
            type="button"
            size="sm"
            data-testid="cover-save-variables"
            disabled={locked || !dirty}
            onClick={onSave}
          >
            {t("cover.variables.save")}
          </Button>
        </div>
      </div>
      {error && (
        <div
          className="space-y-2 rounded border border-destructive/40 bg-destructive/10 p-3 text-sm text-destructive"
          data-testid="cover-variables-error"
          role="alert"
        >
          <p>{error}</p>
          <p className="text-xs">{t("cover.variables.problem")}</p>
          <div className="flex flex-wrap gap-2">
            <Button
              type="button"
              variant="outline"
              size="sm"
              data-testid="cover-variables-open"
              onClick={onOpenFile}
            >
              {t("cover.variables.openFile")}
            </Button>
            <Button
              type="button"
              variant="outline"
              size="sm"
              data-testid="cover-variables-reload"
              disabled={busy}
              onClick={onReload}
            >
              {t("cover.variables.reload")}
            </Button>
          </div>
        </div>
      )}
      {fields.length === 0 && (
        <p className="text-sm text-muted-foreground" data-testid="cover-variables-empty">
          {t("cover.variables.empty")}
        </p>
      )}
      {fields.length > 0 && (
        <div className="divide-y overflow-hidden rounded-md border bg-background/40">
          <div
            className="grid grid-cols-[minmax(0,1fr)_minmax(0,2fr)] items-center gap-2 bg-muted/30 px-2 py-1.5 text-xs font-medium text-muted-foreground"
            data-testid="cover-fields-header"
          >
            <span>{t("cover.variables.name")}</span>
            <span>{t("cover.variables.value")}</span>
          </div>
          {fields.map((field) => (
            <div
              key={field.id}
              className="grid grid-cols-[minmax(0,1fr)_minmax(0,2fr)] items-center gap-2 px-2 py-1.5"
              data-testid={`cover-field-row-${field.id}`}
              data-field-name={field.name}
              data-field-kind={field.kind}
            >
              <div className="min-w-0">
                <Label
                  htmlFor={`cover-field-name-${field.id}`}
                  className="sr-only"
                >
                  {t("cover.variables.name")}
                </Label>
                <input
                  id={`cover-field-name-${field.id}`}
                  className={`w-full rounded-md border bg-background px-2 py-1 font-mono text-sm ${
                    field.kind === "standard" ? "cursor-default bg-muted/40" : ""
                  }`}
                  data-testid={`cover-field-name-${field.id}`}
                  value={field.name}
                  placeholder={
                    field.kind === "custom"
                      ? t("cover.variables.namePlaceholder")
                      : undefined
                  }
                  readOnly={field.kind === "standard"}
                  disabled={locked}
                  onChange={(event) => {
                    if (field.kind === "custom") {
                      onUpdateName(field.id, event.target.value);
                    }
                  }}
                />
              </div>
              <div className="min-w-0">
                <Label
                  htmlFor={`cover-field-value-${field.id}`}
                  className="sr-only"
                >
                  {t("cover.variables.value")}
                </Label>
                <div className="flex items-center gap-1">
                  <div className="group relative min-w-0 flex-1">
                    <input
                      id={`cover-field-value-${field.id}`}
                      className={`w-full truncate rounded-md border bg-background px-2 py-1 text-sm text-ellipsis placeholder:text-muted-foreground ${
                        field.kind === "custom" ? "pr-10" : ""
                      }`}
                      data-testid={`cover-field-value-${field.id}`}
                      value={singleLine(field.value)}
                      placeholder={singleLine(
                        field.kind === "standard"
                          ? field.defaultValue
                          : t("cover.variables.valuePlaceholder")
                      )}
                      title={
                        field.value ||
                        (field.kind === "standard" ? field.defaultValue : "")
                      }
                      readOnly
                      disabled={locked}
                    />
                    {field.kind === "custom" && (
                      <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="pointer-events-none absolute right-1 top-1/2 h-7 w-7 -translate-y-1/2 text-muted-foreground opacity-0 transition-opacity group-hover:pointer-events-auto group-hover:opacity-100 hover:text-destructive focus-visible:pointer-events-auto focus-visible:opacity-100 max-sm:pointer-events-auto max-sm:opacity-100"
                        data-testid={`cover-field-remove-${field.id}`}
                        aria-label={`${t("cover.variables.remove")} ${rowName(field)}`}
                        title={t("cover.variables.remove")}
                        disabled={locked}
                        onClick={() => onRemove(field.id)}
                      >
                        <Trash2 className="h-4 w-4" />
                      </Button>
                    )}
                  </div>
                  <Button
                    type="button"
                    variant="outline"
                    size="icon"
                    className="h-8 w-8 shrink-0"
                    data-testid={`cover-field-pencil-${field.id}`}
                    aria-label={`${t("cover.variables.edit")} ${rowName(field)}`}
                    title={t("cover.variables.edit")}
                    disabled={locked}
                    onClick={() => setEditingId(field.id)}
                  >
                    <Pencil className="h-4 w-4" />
                  </Button>
                </div>
              </div>
            </div>
          ))}
        </div>
      )}
      {dirty && (
        <p className="text-xs text-amber-600" data-testid="cover-variables-dirty">
          {t("cover.variables.dirty")}
        </p>
      )}
      <Dialog
        open={editing !== null}
        onOpenChange={(open) => {
          if (!open) setEditingId(null);
        }}
      >
        <DialogContent data-testid="cover-field-popup">
          {editing && (
            <>
              <DialogHeader>
                <DialogTitle>
                  {t("cover.variables.editTitle", { name: rowName(editing) })}
                </DialogTitle>
                <DialogDescription>
                  {editing.kind === "standard"
                    ? t("cover.variables.editDefaultHint")
                    : t("cover.variables.editHint")}
                </DialogDescription>
              </DialogHeader>
              <div className="space-y-1 text-sm">
                <Label
                  htmlFor="cover-field-popup-value"
                  className="text-muted-foreground"
                >
                  {t("cover.variables.value")}
                </Label>
                <textarea
                  id="cover-field-popup-value"
                  rows={6}
                  className="min-h-32 w-full resize-y rounded-md border bg-background px-2 py-1 text-sm placeholder:text-muted-foreground"
                  data-testid="cover-field-popup-value"
                  value={editing.value}
                  placeholder={
                    editing.kind === "standard"
                      ? editing.defaultValue
                      : t("cover.variables.valuePlaceholder")
                  }
                  disabled={locked}
                  onChange={(event) =>
                    onUpdateValue(editing.id, event.target.value)
                  }
                />
              </div>
              <div
                className="flex items-center gap-1 rounded-md border bg-background/40 p-1"
                data-testid="cover-field-formatting"
                role="toolbar"
                aria-label={t("cover.variables.formatting")}
              >
                <span className="sr-only">{t("cover.variables.formatting")}</span>
                <span className="sr-only">
                  {t("cover.variables.markdownHint")}
                </span>
                <span className="sr-only">
                  {t("cover.variables.uppercaseHint")}
                </span>
                <TooltipProvider delayDuration={200}>
                  <Tooltip>
                    <TooltipTrigger asChild>
                      <Button
                        type="button"
                        role="switch"
                        aria-checked={editing.formatting.markdown}
                        aria-label={t("cover.variables.markdown")}
                        data-testid="cover-field-popup-markdown"
                        variant={
                          editing.formatting.markdown ? "default" : "ghost"
                        }
                        size="icon"
                        className="h-7 w-7"
                        disabled={locked}
                        onClick={() =>
                          onToggleFormatting(editing.id, "markdown")
                        }
                      >
                        <Asterisk className="h-4 w-4" />
                      </Button>
                    </TooltipTrigger>
                    <TooltipContent side="bottom" className="max-w-64">
                      <p className="font-medium">
                        {t("cover.variables.markdown")}
                      </p>
                      <p className="text-xs text-muted-foreground">
                        {t("cover.variables.markdownHint")}
                      </p>
                    </TooltipContent>
                  </Tooltip>
                  <Tooltip>
                    <TooltipTrigger asChild>
                      <Button
                        type="button"
                        role="switch"
                        aria-checked={editing.formatting.uppercase}
                        aria-label={t("cover.variables.uppercase")}
                        data-testid="cover-field-popup-uppercase"
                        variant={
                          editing.formatting.uppercase ? "default" : "ghost"
                        }
                        size="icon"
                        className="h-7 w-7"
                        disabled={locked}
                        onClick={() =>
                          onToggleFormatting(editing.id, "uppercase")
                        }
                      >
                        <CaseUpper className="h-4 w-4" />
                      </Button>
                    </TooltipTrigger>
                    <TooltipContent side="bottom" className="max-w-64">
                      <p className="font-medium">
                        {t("cover.variables.uppercase")}
                      </p>
                      <p className="text-xs text-muted-foreground">
                        {t("cover.variables.uppercaseHint")}
                      </p>
                    </TooltipContent>
                  </Tooltip>
                </TooltipProvider>
              </div>
              <DialogFooter>
                <Button
                  type="button"
                  data-testid="cover-field-popup-done"
                  onClick={() => setEditingId(null)}
                >
                  {t("cover.variables.done")}
                </Button>
              </DialogFooter>
            </>
          )}
        </DialogContent>
      </Dialog>
    </section>
  );
}
