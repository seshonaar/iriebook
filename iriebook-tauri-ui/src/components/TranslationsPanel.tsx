import { useTranslation } from "react-i18next";
import { useAppContext } from "../contexts/AppContext";
import { setActiveTab, setBooks, setViewedBook } from "../contexts/actions";
import { EditionEditor } from "./editor/EditionEditor";
import { TranslationConnectionsSettings } from "./editor/TranslationConnectionsSettings";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { useEffect, useState } from "react";
import { ChevronDown } from "lucide-react";
import { toast } from "sonner";
import { CreateEditionForm } from "./CreateEditionForm";

export function TranslationsPanel() {
  const { t } = useTranslation();
  const { state, dispatch } = useAppContext();
  const editions = state.books
    .map((book, index) => ({ book, index }))
    .filter(({ book }) => book.identity?.type === "translation");
  const active = state.viewedBookIndex === null ? null : state.books[state.viewedBookIndex];
  const activeEdition = active?.identity?.type === "translation" ? active : null;
  const hasSource = state.books.some(book => book.identity?.type !== "translation");
  const [visited, setVisited] = useState<{ path: string; library: string }[]>([]);
  const editionPath = activeEdition?.path ?? null;
  useEffect(() => {
    if (editionPath && state.selectedFolder) setVisited(paths => paths.some(item => item.path === editionPath && item.library === state.selectedFolder)
      ? paths : [...paths, { path: editionPath, library: state.selectedFolder! }]);
  }, [editionPath, state.selectedFolder]);

  return (
    <div className="flex min-w-0 flex-col gap-3 pb-3">
      <header className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3 rounded-lg border bg-card px-4 py-3">
        <div className="min-w-0">
          <h1 className="text-lg font-semibold tracking-tight">{t("editor.workspaceTitle")}</h1>
          {!activeEdition && <p className="mt-1 max-w-2xl text-sm text-muted-foreground">{t("editor.workspaceDescription")}</p>}
        </div>
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <label className="flex min-w-0 flex-wrap items-center gap-2 text-sm font-medium">
            {t("editor.activeBook")}
            <select
              aria-label={t("editor.activeBook")}
              className="h-9 min-w-0 max-w-full rounded-md border border-input bg-background px-2 text-sm text-foreground sm:max-w-72"
              value={activeEdition ? state.viewedBookIndex ?? "" : ""}
              disabled={editions.length === 0}
              onChange={event => dispatch(setViewedBook(event.target.value === "" ? null : Number(event.target.value)))}
            >
              <option value="">{editions.length === 0 ? t("editor.noEditions") : t("editor.chooseBook")}</option>
              {editions.map(({ book, index }) => <option key={book.path} value={index}>{book.display_name}</option>)}
            </select>
          </label>
          {activeEdition?.identity?.type === "translation" && (
            <>
              <Badge variant="secondary">
                {activeEdition.identity.source_language} → {activeEdition.identity.target_language}
              </Badge>
              <Badge variant="outline">{activeEdition.identity.name}</Badge>
            </>
          )}
        </div>
        <CreateEditionForm key={state.selectedFolder} books={state.books} preferredSourcePath={active?.path}
          disabled={state.isProcessing || state.gitOperationInProgress} onCreated={result => {
            dispatch(setBooks(result.books, result.created_path));
            toast.success(t("books.edition.created"));
          }} />
      </header>

      {editions.length === 0 && (
        <section className="rounded-xl border border-dashed bg-muted/20 p-8 text-center">
          <h2 className="text-lg font-semibold">{t("editor.noEditions")}</h2>
          <p className="mx-auto mt-1 max-w-xl text-sm text-muted-foreground">{t(hasSource ? "editor.noEditionsHint" : "editor.noSourcesHint")}</p>
          {!hasSource && (
            <Button type="button" variant="outline" className="mt-4" onClick={() => dispatch(setActiveTab("books"))}>
              {t("editor.goToBooks")}
            </Button>
          )}
        </section>
      )}

      {/* Keep visited widget input/history alive across book and tab switches. */}
      {visited.map(({ path, library }) => (
        <div key={`${library}:${path}`} hidden={editionPath !== path || library !== state.selectedFolder}>
          <EditionEditor bookPath={path} libraryPath={library} attached={library === state.selectedFolder} active={library === state.selectedFolder && editionPath === path && state.activeTab === "translations"} />
        </div>
      ))}

      <details className="group rounded-lg border bg-card p-3" data-testid="connections-disclosure">
        <summary className="flex cursor-pointer list-none flex-wrap items-center gap-2 [&::-webkit-details-marker]:hidden">
          <ChevronDown aria-hidden="true" className="size-4 shrink-0 text-muted-foreground group-open:rotate-180" />
          <span className="text-sm font-semibold">{t("translation.connections.title")}</span>
          <span className="text-xs text-muted-foreground">{t("translation.connections.machineLocal")}</span>
        </summary>
        <div className="native-actions mt-4">
          <TranslationConnectionsSettings />
        </div>
      </details>
    </div>
  );
}
