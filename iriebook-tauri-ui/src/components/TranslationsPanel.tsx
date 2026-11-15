import { useTranslation } from "react-i18next";
import { useAppContext } from "../contexts/AppContext";
import { setActiveTab, setViewedBook } from "../contexts/actions";
import { EditionEditor } from "./editor/EditionEditor";
import { TranslationConnectionsSettings } from "./editor/TranslationConnectionsSettings";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { useEffect, useState } from "react";

export function TranslationsPanel() {
  const { t } = useTranslation();
  const { state, dispatch } = useAppContext();
  const editions = state.books
    .map((book, index) => ({ book, index }))
    .filter(({ book }) => book.identity?.type === "translation");
  const active = state.viewedBookIndex === null ? null : state.books[state.viewedBookIndex];
  const activeEdition = active?.identity?.type === "translation" ? active : null;
  const [visited, setVisited] = useState<{ path: string; library: string }[]>([]);
  const editionPath = activeEdition?.path ?? null;
  useEffect(() => {
    if (editionPath && state.selectedFolder) setVisited(paths => paths.some(item => item.path === editionPath && item.library === state.selectedFolder)
      ? paths : [...paths, { path: editionPath, library: state.selectedFolder! }]);
  }, [editionPath, state.selectedFolder]);

  return (
    <div className="flex flex-col gap-5">
      <header className="rounded-xl border bg-card p-5 shadow-sm">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="min-w-0">
            <p className="text-xs font-semibold uppercase tracking-[0.18em] text-muted-foreground">{t("editor.tab")}</p>
            <h1 className="mt-1 text-2xl font-semibold tracking-tight">{t("editor.workspaceTitle")}</h1>
            <p className="mt-1 max-w-2xl text-sm text-muted-foreground">{t("editor.workspaceDescription")}</p>
          </div>
          {activeEdition?.identity?.type === "translation" && (
            <div className="flex flex-wrap gap-2">
              <Badge variant="secondary">
                {activeEdition.identity.source_language} → {activeEdition.identity.target_language}
              </Badge>
              <Badge variant="outline">{activeEdition.identity.name}</Badge>
            </div>
          )}
        </div>

        <label className="mt-5 flex max-w-xl flex-col gap-1.5 text-sm font-medium">
          {t("editor.activeBook")}
          <select
            aria-label={t("editor.activeBook")}
            className="h-10 rounded-md border border-input bg-background px-3 text-sm text-foreground shadow-sm"
            value={state.viewedBookIndex ?? ""}
            disabled={editions.length === 0}
            onChange={event => dispatch(setViewedBook(event.target.value === "" ? null : Number(event.target.value)))}
          >
            <option value="">{editions.length === 0 ? t("editor.noEditions") : t("editor.chooseBook")}</option>
            {editions.map(({ book, index }) => <option key={book.path} value={index}>{book.display_name}</option>)}
          </select>
        </label>
      </header>

      {editions.length === 0 && (
        <section className="rounded-xl border border-dashed bg-muted/20 p-8 text-center">
          <h2 className="text-lg font-semibold">{t("editor.noEditions")}</h2>
          <p className="mx-auto mt-1 max-w-xl text-sm text-muted-foreground">{t("editor.noEditionsHint")}</p>
          <Button type="button" variant="outline" className="mt-4" onClick={() => dispatch(setActiveTab("books"))}>
            {t("editor.goToBooks")}
          </Button>
        </section>
      )}

      {editions.length > 0 && !activeEdition && (
        <section className="rounded-xl border border-dashed bg-muted/20 p-6">
          <p className="text-sm text-muted-foreground">{t("editor.chooseEdition")}</p>
          <div className="mt-3 flex flex-wrap gap-2">
            {editions.map(({ book, index }) => (
              <Button key={book.path} type="button" variant="secondary" onClick={() => dispatch(setViewedBook(index))}>
                {book.display_name}
              </Button>
            ))}
          </div>
        </section>
      )}

      {/* Keep visited widget input/history alive across book and tab switches. */}
      {visited.map(({ path, library }) => (
        <div key={`${library}:${path}`} hidden={editionPath !== path || library !== state.selectedFolder}>
          <EditionEditor bookPath={path} libraryPath={library} attached={library === state.selectedFolder} active={library === state.selectedFolder && editionPath === path && state.activeTab === "translations"} />
        </div>
      ))}

      <details className="rounded-xl border bg-card p-4 shadow-sm" data-testid="connections-disclosure">
        <summary className="cursor-pointer list-none [&::-webkit-details-marker]:hidden">
          <span className="text-sm font-semibold">{t("translation.connections.title")}</span>
          <span className="ml-2 hidden text-xs text-muted-foreground sm:inline">{t("translation.connections.machineLocal")}</span>
        </summary>
        <div className="native-actions mt-4">
          <TranslationConnectionsSettings />
        </div>
      </details>
    </div>
  );
}
