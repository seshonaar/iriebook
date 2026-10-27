import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands, type BookInfo, type EditionCreationResult } from "../bindings";
import { Button } from "./ui/button";

export function CreateEditionForm({ source, disabled = false, onCreated }: {
  source: BookInfo; disabled?: boolean; onCreated: (result: EditionCreationResult) => void;
}) {
  const { t } = useTranslation();
  const id = useId();
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const [folder, setFolder] = useState("");
  const [sourceLanguage, setSourceLanguage] = useState(source.metadata?.language ?? "");
  const [targetLanguage, setTargetLanguage] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);
  if (source.identity?.type === "translation") return null;

  if (!open) return <Button variant="outline" disabled={disabled} onClick={() => setOpen(true)}>{t("books.edition.create")}</Button>;
  return <form className="my-3 border rounded p-3 space-y-3" onSubmit={async event => {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const result = await commands.createTranslationEdition(source.path, {
        name, folder_name: folder, source_language: sourceLanguage, target_language: targetLanguage,
      });
      if (!mounted.current) return;
      if (result.status === "error") { setError(result.error); return; }
      onCreated(result.data);
      setOpen(false);
    } catch (error) { if (mounted.current) setError(String(error)); }
    finally { if (mounted.current) setBusy(false); }
  }}>
    <p className="text-sm">{t("books.edition.description", { name: source.display_name })}</p>
    <fieldset disabled={busy || disabled} className="grid grid-cols-2 gap-3">
      <label htmlFor={`${id}-name`}>{t("books.edition.name")}
        <input id={`${id}-name`} className="border rounded w-full p-1 bg-background" required value={name} onChange={e => setName(e.target.value)} />
      </label>
      <label htmlFor={`${id}-folder`}>{t("books.edition.folder")}
        <input id={`${id}-folder`} className="border rounded w-full p-1 bg-background" required value={folder} onChange={e => setFolder(e.target.value)} />
      </label>
      <label htmlFor={`${id}-source`}>{t("books.edition.sourceLanguage")}
        <input id={`${id}-source`} className="border rounded w-full p-1 bg-background" required value={sourceLanguage} onChange={e => setSourceLanguage(e.target.value)} />
      </label>
      <label htmlFor={`${id}-target`}>{t("books.edition.targetLanguage")}
        <input id={`${id}-target`} className="border rounded w-full p-1 bg-background" required value={targetLanguage} onChange={e => setTargetLanguage(e.target.value)} />
      </label>
      <Button type="submit">{t(busy ? "books.edition.creating" : "books.edition.confirm")}</Button>
      <Button type="button" variant="ghost" onClick={() => setOpen(false)}>{t("books.edition.cancel")}</Button>
    </fieldset>
    {error && <p role="alert" className="text-destructive">{t("books.edition.error")}: {error}</p>}
  </form>;
}
