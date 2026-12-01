import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { BookOpen, Settings, ShieldCheck, Sparkles } from "lucide-react";
import { useAppContext } from "../contexts/AppContext";
import { setActiveTab, setBooks, setViewedBook } from "../contexts/actions";
import { EditionEditor, type EditionEditorActions } from "./editor/EditionEditor";
import { TranslationSettingsDialog, type TranslationSettingsTab } from "./editor/TranslationSettingsDialog";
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
  const [settingsTab, setSettingsTab] = useState<TranslationSettingsTab>("appearance");
  const [settingsRevision, setSettingsRevision] = useState(0);
  const editionPath = activeEdition?.path ?? null;
  useEffect(() => {
    if (editionPath && state.selectedFolder) setVisited(paths => paths.some(item => item.path === editionPath && item.library === state.selectedFolder)
      ? paths : [...paths, { path: editionPath, library: state.selectedFolder! }]);
  }, [editionPath, state.selectedFolder]);

  return (
    <div className="flex h-full min-h-0 min-w-0 flex-col gap-3 pb-3">
      <header className="grid shrink-0 grid-cols-[minmax(0,0.8fr)_minmax(0,1.6fr)] items-center gap-3 rounded-lg border bg-card px-3 py-2">
        <section aria-label={t("editor.workspaceTitle")} className="flex min-w-0 flex-wrap items-center gap-2">
          <h1 className="mr-1 whitespace-nowrap text-lg font-semibold tracking-tight">{t("editor.workspaceTitle")}</h1>
          <CreateEditionForm key={state.selectedFolder} books={state.books} preferredSourcePath={active?.path}
            disabled={state.isProcessing || state.gitOperationInProgress} onCreated={result => {
              dispatch(setBooks(result.books, result.created_path));
              toast.success(t("books.edition.created"));
            }} />
          <Button type="button" variant="outline" size="icon"
            aria-label={t("translation.settings.open")} title={t("translation.settings.open")}
            onClick={() => { setSettingsTab("appearance"); setSettingsOpen(true); }}>
            <Settings aria-hidden="true" />
          </Button>
        </section>
        <section aria-label={t("editor.activeBook")} className="flex min-w-0 flex-wrap items-center gap-2">
          <label className="flex min-w-0 items-center gap-2 text-sm font-medium">
            <span className="whitespace-nowrap">{t("editor.activeBook")}</span>
            <select
              aria-label={t("editor.activeBook")}
              className="h-9 min-w-0 max-w-full rounded-md border border-input bg-background px-2 text-sm text-foreground sm:w-64"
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
              <div className="ml-auto flex flex-wrap items-center gap-2" data-testid="active-book-actions">
                <Button type="button" variant="outline" size="sm" data-testid="book-setup-open"
                  onClick={() => activeEditorRef.current?.openBookSetup()}>
                  <BookOpen aria-hidden="true" />{t("editor.bookSetup")}
                </Button>
                <Button type="button" variant="outline" size="sm" data-testid="auto-translate"
                  onClick={() => activeEditorRef.current?.openAutoTranslation()}>
                  <Sparkles aria-hidden="true" />{t("translation.auto.open")}
                </Button>
                <Button type="button" variant="outline" size="sm" data-testid="validate-structure"
                  onClick={() => activeEditorRef.current?.validateStructure()}>
                  <ShieldCheck aria-hidden="true" />{t("translation.structureValidation.run")}
                </Button>
              </div>
            </>
          )}
        </section>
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
        const isActive = library === state.selectedFolder && editionPath === path && state.activeTab === "translations";
        return (
          <div key={`${library}:${path}`} hidden={!isActive} className={isActive ? "flex min-h-0 flex-1 flex-col" : "hidden"}>
            <EditionEditor bookPath={path} libraryPath={library} attached={library === state.selectedFolder} active={isActive}
              ref={isActive ? activeEditorRef : undefined}
              targetLanguage={targetLanguage}
              onOpenTranslationSettings={() => { setSettingsTab("connections"); setSettingsOpen(true); }}
              settingsRevision={settingsRevision} />
          </div>
        );
      })}

      <TranslationSettingsDialog open={settingsOpen} initialTab={settingsTab} onOpenChange={next => {
        setSettingsOpen(next);
        if (!next) setSettingsRevision(value => value + 1);
      }} />
    </div>
  );
}
