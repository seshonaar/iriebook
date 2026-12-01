import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Settings, ShieldCheck } from "lucide-react";
import { useAppContext } from "../contexts/AppContext";
import { setActiveTab, setBooks, setViewedBook } from "../contexts/actions";
import { EditionEditor, type EditionEditorActions } from "./editor/EditionEditor";
import { TranslationSettingsDialog } from "./editor/TranslationSettingsDialog";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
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
  const activeEditorRef = useRef<EditionEditorActions>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsRevision, setSettingsRevision] = useState(0);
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
          <Button type="button" variant="outline" size="icon"
            aria-label={t("translation.settings.open")} title={t("translation.settings.open")}
            onClick={() => setSettingsOpen(true)}>
            <Settings aria-hidden="true" />
          </Button>
        </div>
        {activeEdition && (
          <Button type="button" variant="outline" size="sm" data-testid="validate-structure"
            onClick={() => activeEditorRef.current?.validateStructure()}>
            <ShieldCheck aria-hidden="true" />{t("translation.structureValidation.run")}
          </Button>
        )}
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
      {visited.map(({ path, library }) => {
        const book = state.books.find(item => item.path === path);
        const targetLanguage = book?.identity?.type === "translation" ? book.identity.target_language : null;
        return (
          <div key={`${library}:${path}`} hidden={editionPath !== path || library !== state.selectedFolder}>
            <EditionEditor bookPath={path} libraryPath={library} attached={library === state.selectedFolder} active={library === state.selectedFolder && editionPath === path && state.activeTab === "translations"}
              ref={library === state.selectedFolder && editionPath === path && state.activeTab === "translations" ? activeEditorRef : undefined}
              targetLanguage={targetLanguage}
              onOpenTranslationSettings={() => setSettingsOpen(true)}
              settingsRevision={settingsRevision} />
          </div>
        );
      })}

      <TranslationSettingsDialog open={settingsOpen} onOpenChange={next => {
        setSettingsOpen(next);
        if (!next) setSettingsRevision(value => value + 1);
      }} />
    </div>
  );
}
