import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands, type BookInfo, type EditionCreationResult } from "../bindings";
import { Button } from "./ui/button";
import { Select } from "./ui/select";

export function CreateEditionForm({ books, preferredSourcePath, disabled = false, onCreated }: {
  books: BookInfo[]; preferredSourcePath?: string; disabled?: boolean; onCreated: (result: EditionCreationResult) => void;
}) {
  const { t } = useTranslation();
  const id = useId();
  const [open, setOpen] = useState(false);
  const [sourcePath, setSourcePath] = useState("");
  const [name, setName] = useState("");
  const [sourceLanguageOverride, setSourceLanguageOverride] = useState<string | null>(null);
  const [targetLanguage, setTargetLanguage] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);
  const sources = books.filter(book => book.identity?.type !== "translation");
  const source = sources.find(book => book.path === sourcePath);
  const sourceLanguage = source ? sourceLanguageOverride ?? source.metadata?.language ?? "" : "";
  if (sources.length === 0 && !open) return null;

  if (!open) return <Button type="button" size="sm" disabled={disabled} onClick={() => {
    const preferred = sources.find(book => book.path === preferredSourcePath);
    setSourcePath(preferred?.path ?? (sources.length === 1 ? sources[0].path : ""));
    setSourceLanguageOverride(null);
    setOpen(true);
  }}>{t("books.edition.create")}</Button>;

  return <form className="basis-full space-y-3 border-t pt-3" onSubmit={async event => {
    event.preventDefault();
    if (!source || busy || disabled) return;
    setBusy(true);
    setError(null);
    try {
      const result = await commands.createTranslationEdition(source.path, {
        name, source_language: sourceLanguage, target_language: targetLanguage,
      });
      if (!mounted.current) return;
      if (result.status === "error") { setError(result.error); return; }
      onCreated(result.data);
      setOpen(false);
    } catch (error) { if (mounted.current) setError(String(error)); }
    finally { if (mounted.current) setBusy(false); }
  }}>
    <label htmlFor={`${id}-book`} className="block max-w-md space-y-1 text-sm font-medium">
      {t("books.edition.source")}
      <Select
        id={`${id}-book`}
        aria-label={t("books.edition.source")}
        disabled={busy || disabled}
        value={source?.path ?? ""}
        options={[
          { value: "", label: t("books.edition.chooseSource") },
          ...sources.map(book => ({ value: book.path, label: book.display_name })),
        ]}
        onChange={value => {
          setSourcePath(value);
          setSourceLanguageOverride(null);
          setError(null);
        }}
      />
    </label>
    {source && <p className="text-sm text-muted-foreground">{t("books.edition.description", { name: source.display_name })}</p>}
    <fieldset disabled={busy || disabled || !source} className="grid max-w-3xl gap-3 sm:grid-cols-2">
      <label htmlFor={`${id}-name`}>{t("books.edition.name")}
        <input id={`${id}-name`} className="border rounded w-full p-1 bg-background" required value={name} onChange={e => setName(e.target.value)} />
      </label>
      <label htmlFor={`${id}-source`}>{t("books.edition.sourceLanguage")}
        <input id={`${id}-source`} className="border rounded w-full p-1 bg-background" required value={sourceLanguage} onChange={e => setSourceLanguageOverride(e.target.value)} />
      </label>
      <label htmlFor={`${id}-target`}>{t("books.edition.targetLanguage")}
        <input id={`${id}-target`} className="border rounded w-full p-1 bg-background" required value={targetLanguage} onChange={e => setTargetLanguage(e.target.value)} />
      </label>
    </fieldset>
    <div className="flex flex-wrap gap-2">
      <Button type="submit" disabled={busy || disabled || !source}>{t(busy ? "books.edition.creating" : "books.edition.confirm")}</Button>
      <Button type="button" variant="ghost" disabled={busy} onClick={() => {
        setOpen(false);
        setError(null);
      }}>{t("books.edition.cancel")}</Button>
    </div>
    {error && <p role="alert" className="text-destructive">{t("books.edition.error")}: {error}</p>}
  </form>;
}
