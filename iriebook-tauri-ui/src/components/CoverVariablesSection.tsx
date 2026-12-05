import { useTranslation } from "react-i18next";
import { Trash2 } from "lucide-react";
import { Button } from "./ui/button";
import { Label } from "./ui/label";

export interface CoverVariableRow {
  id: number;
  name: string;
  value: string;
}

interface CoverVariablesSectionProps {
  variables: CoverVariableRow[];
  dirty: boolean;
  busy: boolean;
  error: string | null;
  onAdd: () => void;
  onSave: () => void;
  onUpdate: (id: number, field: "name" | "value", value: string) => void;
  onRemove: (id: number) => void;
  onOpenFile: () => void;
  onReload: () => void;
}

export function CoverVariablesSection({
  variables,
  dirty,
  busy,
  error,
  onAdd,
  onSave,
  onUpdate,
  onRemove,
  onOpenFile,
  onReload,
}: CoverVariablesSectionProps) {
  const { t } = useTranslation();

  return (
    <section className="space-y-3" data-testid="cover-custom-variables" data-dirty={dirty}>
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
            disabled={busy || error != null}
            onClick={onAdd}
          >
            {t("cover.variables.add")}
          </Button>
          <Button
            type="button"
            size="sm"
            data-testid="cover-save-variables"
            disabled={busy || !dirty}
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
      {!error && variables.length === 0 && (
        <p className="text-sm text-muted-foreground" data-testid="cover-variables-empty">
          {t("cover.variables.empty")}
        </p>
      )}
      {variables.map((variable) => (
        <div
          key={variable.id}
          className="grid gap-2 rounded border bg-background/40 p-2 sm:grid-cols-[minmax(0,1fr)_minmax(0,2fr)]"
          data-testid={`cover-variable-row-${variable.id}`}
        >
          <div className="space-y-1 text-sm">
            <Label
              htmlFor={`cover-variable-name-${variable.id}`}
              className="text-muted-foreground"
            >
              {t("cover.variables.name")}
            </Label>
            <input
              id={`cover-variable-name-${variable.id}`}
              className="w-full rounded-md border bg-background px-2 py-1 font-mono text-sm"
              data-testid={`cover-variable-name-${variable.id}`}
              value={variable.name}
              placeholder={t("cover.variables.namePlaceholder")}
              disabled={busy}
              onChange={(event) => onUpdate(variable.id, "name", event.target.value)}
            />
          </div>
          <div className="space-y-1 text-sm">
            <Label
              htmlFor={`cover-variable-value-${variable.id}`}
              className="text-muted-foreground"
            >
              {t("cover.variables.value")}
            </Label>
            <div className="group relative">
              <textarea
                id={`cover-variable-value-${variable.id}`}
                rows={3}
                className="min-h-20 w-full resize-y rounded-md border bg-background px-2 py-1 pr-10 text-sm"
                data-testid={`cover-variable-value-${variable.id}`}
                value={variable.value}
                placeholder={t("cover.variables.valuePlaceholder")}
                disabled={busy}
                onChange={(event) => onUpdate(variable.id, "value", event.target.value)}
              />
              <Button
                type="button"
                variant="ghost"
                size="icon"
                className="pointer-events-none absolute right-1 top-1 h-7 w-7 text-muted-foreground opacity-0 transition-opacity group-hover:pointer-events-auto group-hover:opacity-100 hover:text-destructive focus-visible:pointer-events-auto focus-visible:opacity-100 max-sm:pointer-events-auto max-sm:opacity-100"
                data-testid={`cover-variable-remove-${variable.id}`}
                aria-label={t("cover.variables.remove")}
                title={t("cover.variables.remove")}
                disabled={busy}
                onClick={() => onRemove(variable.id)}
              >
                <Trash2 className="h-4 w-4" />
              </Button>
            </div>
          </div>
        </div>
      ))}
      {dirty && (
        <p className="text-xs text-amber-600" data-testid="cover-variables-dirty">
          {t("cover.variables.dirty")}
        </p>
      )}
    </section>
  );
}
