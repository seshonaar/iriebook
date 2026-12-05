import { useState } from "react";
import { useTranslation } from "react-i18next";
import { commands, type EditorLibraryStatus } from "../bindings";
import { useAppContext } from "../contexts/AppContext";
import { setError, setLibraryRecoveryOpen, setLibraryView } from "../contexts/actions";
import { Button } from "./ui/button";

/** Explicit presentation reattachment to an observed Rust owner, never a switch. */
export function LibraryOwnerRecovery() {
  const { t } = useTranslation();
  const { state, dispatch } = useAppContext();
  const [status, setStatus] = useState<EditorLibraryStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setLocalError] = useState<string | null>(null);
  const inspect = async () => {
    setBusy(true); setStatus(null); setLocalError(null);
    try {
      const result = await commands.editorialInspectLibraryStatus();
      if (result.status === "error") throw new Error(result.error);
      setStatus(result.data);
    } catch (error) { setLocalError(String(error)); }
    finally { setBusy(false); }
  };
  const confirm = async () => {
    if (!status) return;
    setBusy(true); setLocalError(null);
    try {
      const result = await commands.editorialConfirmLibraryStatus(status, state.selectedFolder ?? "");
      if (result.status === "error") throw new Error(result.error);
      // One atomic view replacement: never pair the newly attached catalog with the
      // previous folder or the previous catalog with the new folder.
      dispatch(setLibraryView(result.data.presentation_path, result.data.books,
        result.data.presentation_path !== state.selectedFolder ? (result.data.books.length ? 0 : null) : state.viewedBookIndex));
      dispatch(setError(null));
      close();
    } catch (error) { setLocalError(String(error)); }
    finally { setBusy(false); }
  };
  const close = () => {
    setStatus(null);
    setLocalError(null);
    void dispatch(setLibraryRecoveryOpen(false));
  };
  if (!state.selectedFolder) return null;
  return <section aria-label={t("editor.owner.title")} className="px-6 py-2" data-testid="library-owner-recovery">
    <div className="flex flex-wrap items-center gap-2">
      <Button
        type="button"
        variant="outline"
        size="sm"
        disabled={busy || state.loading}
        onClick={() => void inspect()}
      >
        {t("editor.owner.inspect")}
      </Button>
      <Button type="button" variant="ghost" size="sm" disabled={busy} onClick={close}>
        {t("editor.owner.close")}
      </Button>
    </div>
    {error && <div className="mt-2 space-y-2 text-sm">
      <p role="alert" className="text-destructive">{error}</p>
      <Button type="button" variant="outline" size="sm" disabled={busy} onClick={close}>
        {t("editor.owner.ignore")}
      </Button>
    </div>}
    {status && <div role="status" className="mt-2 space-y-2 text-sm">
      <p className="max-w-3xl text-muted-foreground">{t("editor.owner.explanation")}</p>
      <p>{t("editor.owner.displayed")}: <code>{state.selectedFolder}</code></p>
      <p>{t("editor.owner.actual")}: <code>{status.library_path}</code></p>
      <code className="block text-xs text-muted-foreground">{status.generation}</code>
      <div className="flex flex-wrap gap-2">
        <Button type="button" size="sm" disabled={busy || state.loading} onClick={() => void confirm()}>
          {t("editor.owner.confirm")}
        </Button>
        <Button type="button" variant="outline" size="sm" disabled={busy} onClick={close}>
          {t("editor.owner.ignore")}
        </Button>
      </div>
    </div>}
  </section>;
}
