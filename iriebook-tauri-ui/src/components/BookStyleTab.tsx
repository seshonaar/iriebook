import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { commands, type BookStyleOptions } from "../bindings";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { Label } from "./ui/label";
import { Switch } from "./ui/switch";

interface BookStyleTabProps {
  bookPath: string;
}

/**
 * Book-level style choices. The backend resolves defaults and normalizes
 * storage; this component only renders explicit operator choices.
 */
export function BookStyleTab({ bookPath }: BookStyleTabProps) {
  const { t } = useTranslation();
  const [options, setOptions] = useState<BookStyleOptions | null>(null);
  const [initial, setInitial] = useState<BookStyleOptions | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;

    const load = async () => {
      setLoading(true);
      setError(null);
      try {
        const result = await commands.getBookStyleOptions(bookPath);
        if (cancelled) {
          return;
        }
        if (result.status === "error") {
          setError(result.error);
          setOptions(null);
          setInitial(null);
        } else {
          setOptions(result.data);
          setInitial(result.data);
        }
      } catch (loadError) {
        if (!cancelled) {
          setError(String(loadError));
        }
      } finally {
        if (!cancelled) {
          setLoading(false);
        }
      }
    };

    void load();

    return () => {
      cancelled = true;
    };
  }, [bookPath]);

  const update = (changes: Partial<BookStyleOptions>) => {
    setOptions((current) => (current ? { ...current, ...changes } : current));
  };

  const dirty =
    options !== null &&
    initial !== null &&
    JSON.stringify(options) !== JSON.stringify(initial);

  const save = async () => {
    if (!options || !dirty || saving) {
      return;
    }
    setSaving(true);
    setError(null);
    try {
      const result = await commands.saveBookStyleOptions(bookPath, options);
      if (result.status === "error") {
        setError(result.error);
        return;
      }
      const reloaded = await commands.getBookStyleOptions(bookPath);
      if (reloaded.status === "ok") {
        setOptions(reloaded.data);
        setInitial(reloaded.data);
      } else {
        setInitial(options);
      }
      toast.success(t("style.messages.saved"));
    } catch (saveError) {
      setError(String(saveError));
    } finally {
      setSaving(false);
    }
  };

  if (loading) {
    return (
      <div className="text-sm text-muted-foreground" data-testid="style-loading">
        {t("common.status.loading")}
      </div>
    );
  }

  if (!options) {
    return (
      <div
        role="alert"
        className="rounded-lg border border-destructive/50 bg-destructive/10 p-3 text-sm"
        data-testid="style-load-error"
      >
        <p className="font-medium">{t("style.errors.load")}</p>
        {error && <p className="mt-1 text-xs text-muted-foreground">{error}</p>}
      </div>
    );
  }

  return (
    <section className="space-y-4" data-testid="style-options">
      <div>
        <h3 className="text-base font-semibold">{t("style.title")}</h3>
        <p className="text-sm text-muted-foreground">{t("style.description")}</p>
      </div>

      <div className="rounded-lg border p-4">
        <Label htmlFor="style-series-star" className="text-sm font-medium">
          {t("style.fields.seriesStar.label")}
        </Label>
        <p className="mt-1 text-xs text-muted-foreground">
          {t("style.fields.seriesStar.description")}
        </p>
        <Input
          id="style-series-star"
          data-testid="style-series-star-input"
          className="mt-2 max-w-40"
          value={options.title_page_series_star}
          onChange={(event) =>
            update({ title_page_series_star: event.target.value })
          }
        />
      </div>

      <div className="rounded-lg border p-4">
        <Label htmlFor="style-scene-break" className="text-sm font-medium">
          {t("style.fields.sceneBreak.label")}
        </Label>
        <p className="mt-1 text-xs text-muted-foreground">
          {t("style.fields.sceneBreak.description")}
        </p>
        <Input
          id="style-scene-break"
          data-testid="style-scene-break-input"
          className="mt-2 max-w-40"
          value={options.scene_break}
          onChange={(event) => update({ scene_break: event.target.value })}
        />
      </div>

      <div className="rounded-lg border p-4">
        <div className="flex items-start justify-between gap-3">
          <div className="min-w-0">
            <Label
              htmlFor="style-previous-books-enabled"
              className="cursor-pointer text-sm font-medium"
            >
              {t("style.fields.previousBooksEnabled.label")}
            </Label>
            <p className="mt-1 text-xs text-muted-foreground">
              {t("style.fields.previousBooksEnabled.description")}
            </p>
          </div>
          <Switch
            id="style-previous-books-enabled"
            data-testid="style-previous-books-enabled"
            checked={options.previous_books_enabled}
            onCheckedChange={(checked) =>
              update({ previous_books_enabled: checked })
            }
          />
        </div>

        {options.previous_books_enabled && (
          <div className="mt-4 border-t pt-4">
            <Label
              htmlFor="style-previous-books-heading"
              className="text-sm font-medium"
            >
              {t("style.fields.previousBooksHeading.label")}
            </Label>
            <p className="mt-1 text-xs text-muted-foreground">
              {t("style.fields.previousBooksHeading.description")}
            </p>
            <Input
              id="style-previous-books-heading"
              data-testid="style-previous-books-heading-input"
              className="mt-2 max-w-md"
              value={options.previous_books_heading}
              onChange={(event) =>
                update({ previous_books_heading: event.target.value })
              }
            />
          </div>
        )}
      </div>

      {error && (
        <div
          role="alert"
          className="rounded-lg border border-destructive/50 bg-destructive/10 p-3 text-sm"
          data-testid="style-save-error"
        >
          <p className="font-medium">{t("style.errors.save")}</p>
          <p className="mt-1 text-xs text-muted-foreground">{error}</p>
        </div>
      )}

      <div className="flex justify-end">
        <Button
          type="button"
          onClick={() => void save()}
          disabled={!dirty || saving}
          data-testid="style-save"
        >
          {saving ? t("style.actions.saving") : t("style.actions.save")}
        </Button>
      </div>
    </section>
  );
}
