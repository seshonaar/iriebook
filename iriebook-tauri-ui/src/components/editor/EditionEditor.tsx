import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  ArrowLeft,
  ArrowRight,
  CheckCircle2,
  RefreshCw,
  Save,
} from "lucide-react";
import { events, type EditorChapter, type OverlaySpan } from "../../bindings";
import { cn } from "../../lib/utils";
import { MarkdownEditor } from "./MarkdownEditor";
import { useEditorialWorkspace } from "../../hooks/useEditorialWorkspace";
import { EditorialOpeningPrompt } from "./EditorialOpeningPrompt";
import { EditorialResolution } from "./EditorialResolution";
import { EditorialSourceAdoption } from "./EditorialSourceAdoption";
import { TranslationGenerationPanel } from "./TranslationGenerationPanel";
import { AutoTranslationPanel } from "./AutoTranslationPanel";
import { TranslationSourceUpdatePanel } from "./TranslationSourceUpdatePanel";
import { TranslationKnowledgePanel } from "./TranslationKnowledgePanel";
import { TranslationAssessmentPanel, type AssessmentNavigationTarget } from "./TranslationAssessmentPanel";
import { CompanionTextPanel } from "./CompanionTextPanel";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import { useTranslationOverlays } from "../../hooks/useTranslationOverlays";
import { overlayLabel } from "./overlayText";

type ToolTab = "translate" | "assess" | "knowledge" | "source";
type ChapterPresentation = "retired" | "retained" | "pending" | "edited" | "accepted" | "draft";

function chapterPresentation(chapter: EditorChapter, pendingHere: boolean): ChapterPresentation {
  if (chapter.retired) return "retired";
  if (chapter.retained) return "retained";
  if (pendingHere || !chapter.saved) return "pending";
  if (chapter.accepted && chapter.edited_since_acceptance) return "edited";
  if (chapter.accepted) return "accepted";
  return "draft";
}

function presentationLabelKey(state: ChapterPresentation): string {
  switch (state) {
    case "retired": return "editor.retired";
    case "retained": return "editor.retained";
    case "pending": return "editor.pending";
    case "edited": return "editor.edited";
    case "accepted": return "editor.accepted";
    default: return "editor.draft";
  }
}

/** Thin bilingual presentation; every durable operation is one shared-Rust call. */
export function EditionEditor({ bookPath, active, libraryPath, attached = true }: { bookPath: string; active: boolean; libraryPath?: string; attached?: boolean }) {
  const { t } = useTranslation();
  const editor = useEditorialWorkspace(bookPath, active, libraryPath, attached);
  const [selected, setSelected] = useState<string | null>(null);
  const [toolTab, setToolTab] = useState<ToolTab>("translate");
  const [externalTextState, setExternalTextState] = useState<{ chapterId: string; text: string } | null>(null);
  const [assessmentTarget, setAssessmentTarget] = useState<{ chapterId: string; target: AssessmentNavigationTarget } | null>(null);
  const [activeOverlay, setActiveOverlay] = useState<OverlaySpan | null>(null);
  const [autoRunning, setAutoRunning] = useState(false);
  const autoReloadedRun = useRef<string | null>(null);
  const toolsRef = useRef<HTMLElement | null>(null);
  const editorRef = useRef<HTMLDivElement | null>(null);
  const acceptRef = useRef<HTMLButtonElement | null>(null);
  const chapter = editor.view?.chapters.find(chapter => chapter.id === selected) ?? editor.view?.chapters[0];
  const chapterIndex = editor.view?.chapters.findIndex(item => item.id === chapter?.id) ?? -1;
  const chapterNumber = chapterIndex >= 0 ? chapterIndex + 1 : 1;
  const chapterTotal = editor.view?.chapters.length ?? 0;
  const pendingHere = chapter !== undefined && editor.input?.id === chapter.id;
  const currentText = pendingHere && editor.input ? editor.input.text : chapter?.text ?? "";
  const chapterLabel = chapter?.heading ?? t(`editor.kind.${chapter?.kind ?? "chapter"}`, { number: chapterNumber });
  const presentation = chapter ? chapterPresentation(chapter, pendingHere) : "draft";
  const hasText = currentText.trim().length > 0;
  const workflowStep = chapter?.retired ? 0 : !hasText ? 1 : pendingHere || !chapter?.accepted || chapter?.edited_since_acceptance ? 2 : 4;
  const previousChapter = chapterIndex > 0 ? editor.view?.chapters[chapterIndex - 1] : undefined;
  const nextChapter = chapterIndex >= 0 ? editor.view?.chapters[chapterIndex + 1] : undefined;
  const overlays = useTranslationOverlays(
    bookPath,
    libraryPath ?? "",
    chapter?.id ?? "",
    chapter?.source ?? "",
    currentText,
    editor.view?.revision ?? "",
    active && !!chapter && !!libraryPath,
  );
  useEffect(() => { setActiveOverlay(null); }, [chapter?.id]);
  // A book-wide run changes the shared editorial session underneath this widget. Listen for
  // its progress even while this editor is on another tab, and reload once it settles.
  useEffect(() => {
    let alive = true;
    const unlisteners: Array<Promise<() => void>> = [];
    const reloadRun = (runId: string) => {
      if (autoReloadedRun.current === runId) return;
      autoReloadedRun.current = runId;
      void editor.reload();
    };
    unlisteners.push(events.translationAutoProgressEvent.listen(event => {
      if (!alive || event.payload.book_path !== bookPath) return;
      const running = event.payload.state === "running";
      if (!running) reloadRun(event.payload.run_id);
      setAutoRunning(running);
    }));
    unlisteners.push(events.translationAutoFinishedEvent.listen(event => {
      if (!alive || event.payload.book_path !== bookPath) return;
      setAutoRunning(false);
      reloadRun(event.payload.run_id);
    }));
    unlisteners.push(events.translationAutoFailedEvent.listen(event => {
      if (!alive || event.payload.book_path !== bookPath) return;
      setAutoRunning(false);
      void editor.reload();
    }));
    return () => {
      alive = false;
      unlisteners.forEach(unlisten => void unlisten.then(off => off()));
    };
  }, [bookPath, editor.reload]);
  const durablePaused = editor.recoveryPaused || editor.statusPaused || autoRunning;
  const sourceOverlays = overlays.view?.spans.filter(span => span.side === "source") ?? [];
  const translationOverlays = overlays.view?.spans.filter(span => span.side === "translation") ?? [];
  const hasLibrary = Boolean(libraryPath);
  const actionDisabled = editor.busy || editor.needsReconnect || durablePaused || !attached;
  const navigationDisabled = actionDisabled || editor.pending;
  const workflowHint = chapter?.retired
    ? t("editor.workflow.retired")
    : !hasText
      ? t("editor.workflow.empty")
      : pendingHere
        ? t("editor.workflow.pending")
        : chapter?.edited_since_acceptance
          ? t("editor.workflow.edited")
          : chapter?.accepted
            ? t("editor.workflow.accepted")
            : t("editor.workflow.draft");
  const workflow = [
    { key: "translate", label: t("editor.workflow.translate"), hint: t("editor.workflow.translateHint") },
    { key: "review", label: t("editor.workflow.review"), hint: t("editor.workflow.reviewHint") },
    { key: "accept", label: t("editor.workflow.accept"), hint: t("editor.workflow.acceptHint") },
  ];
  const openWorkflowStep = (key: string) => {
    if (key === "accept") {
      acceptRef.current?.focus();
      return;
    }
    setToolTab(key === "review" ? "assess" : "translate");
    requestAnimationFrame(() => toolsRef.current?.scrollIntoView?.({ behavior: "smooth", block: "start" }));
  };
  const applyGeneratedTranslation = async (text: string) => {
    if (!chapter) return;
    setExternalTextState({ chapterId: chapter.id, text });
    editor.change(chapter.id, text);
    await editor.write({ type: "save" });
    requestAnimationFrame(() => editorRef.current?.scrollIntoView?.({ behavior: "smooth", block: "start" }));
  };

  return (
    <section aria-label={t("editor.workspace")} className="flex min-h-0 flex-col gap-4">
      {editor.error && <p role="alert" className="rounded-lg border border-destructive/40 bg-destructive/10 px-3 py-2 text-destructive">{editor.error}</p>}
      {editor.busy && <p role="status" className="text-sm text-muted-foreground">{t("editor.saving")}</p>}

      <div className="native-actions">
        <EditorialOpeningPrompt opening={editor.opening} busy={editor.busy || editor.needsReconnect || editor.statusPaused || !attached}
          ownedCheckpointId={editor.view?.checkpoint_id}
          recover={editor.view ? editor.recoverLive : editor.recover}
          resume={editor.view ? editor.resumeLive : editor.resume}
          inspect={editor.view ? editor.inspectLive : editor.inspect} />
      </div>

      {editor.needsReconnect && (
        <div role="status" className="flex flex-wrap items-center gap-3 rounded-lg border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-sm">
          <p>{t("editor.connection.required")}</p>
          <Button type="button" variant="outline" size="sm" disabled={editor.busy || editor.statusPaused || !attached} onClick={() => void editor.reconnect()}>
            {t("editor.connection.reconnect")}
          </Button>
        </div>
      )}

      {editor.view && libraryPath && (
        <div className="flex flex-wrap items-center gap-2 rounded-lg border bg-card/60 px-3 py-2 text-xs text-muted-foreground">
          <span className="font-medium uppercase tracking-wide">{t("editor.diagnostics")}</span>
          <Button type="button" variant="ghost" size="sm" disabled={editor.busy || !attached} onClick={() => void editor.inspectStatus()}>
            {t("editor.status.inspect")}
          </Button>
          <Button type="button" variant="ghost" size="sm" disabled={editor.busy || editor.needsReconnect || editor.statusPaused || !attached} onClick={() => void editor.inspectLive()}>
            {t("editor.live.inspect")}
          </Button>
          {editor.statusPaused && <span role="status">{t("editor.status.paused")}</span>}
          {editor.recoveryPaused && <span role="status">{t("editor.live.paused")}</span>}
        </div>
      )}

      {active && attached && editor.view && libraryPath && (
        <AutoTranslationPanel
          bookPath={bookPath}
          libraryPath={libraryPath}
          attached={attached}
          dirty={editor.view.dirty}
          pending={editor.pending}
          busy={editor.busy}
          revision={editor.view.revision}
        />
      )}

      {editor.observedStatus && (
        <section aria-label={t("editor.status.title")} className="flex flex-col gap-2 rounded-xl border border-amber-500/40 bg-amber-500/10 p-4 text-sm">
          <p>{t("editor.status.explanation")}</p>
          <p>{t("editor.status.acknowledged")}: <code>{editor.view?.revision}</code></p>
          <p>{t("editor.status.observed")}: <code>{editor.observedStatus.workspace.revision}</code></p>
          <code>{editor.observedStatus.workspace.checkpoint_id}</code>
          {editor.observedStatus.workspace.chapters.map(chapter => <pre key={chapter.id} className="whitespace-pre-wrap">{chapter.text}</pre>)}
          {(editor.observedStatus.recovery_required || editor.observedStatus.requires_resume) && <p>{t("editor.status.recoveryRequired")}</p>}
          <div>
            <Button type="button" variant="outline" size="sm" disabled={editor.busy || !attached} onClick={() => void editor.confirmStatus()}>
              {t("editor.status.confirm")}
            </Button>
          </div>
        </section>
      )}

      {!editor.view && !editor.opening && editor.error && (
        <div>
          <Button type="button" variant="outline" disabled={editor.busy} onClick={() => void editor.inspect()}>{t("editor.retryOpen")}</Button>
        </div>
      )}
      {!editor.view && !editor.opening && !editor.busy && !editor.error && <p className="text-muted-foreground">{t("editor.chooseEdition")}</p>}

      {editor.view && chapter && (
        <div className="grid min-h-0 gap-4 xl:grid-cols-[17rem_minmax(0,1fr)]">
          <aside className="flex min-h-0 min-w-0 flex-col gap-2 xl:sticky xl:top-0 xl:max-h-[calc(100vh-12rem)]">
            <div className="flex items-end justify-between gap-2">
              <h3 className="text-sm font-semibold">{t("editor.chapters")}</h3>
              <span className="text-xs text-muted-foreground">{chapterNumber}/{chapterTotal}</span>
            </div>
            <nav aria-label={t("editor.chapters")} className="flex min-h-0 gap-1 overflow-x-auto pb-1 xl:flex-col xl:overflow-y-auto xl:overflow-x-visible xl:pr-1 xl:pb-0">
              {editor.view.chapters.map((item, index) => {
                const itemPresentation = chapterPresentation(item, item.id === chapter.id && pendingHere);
                const itemLabel = item.heading ?? t(`editor.kind.${item.kind}`, { number: index + 1 });
                return (
                  <div
                    key={item.id}
                    className={cn(
                      "min-w-[11rem] rounded-lg border transition-colors xl:min-w-0",
                      item.id === chapter.id
                        ? "border-primary/60 bg-primary/10"
                        : "border-transparent hover:border-border hover:bg-muted/60",
                    )}
                  >
                    <button
                      type="button"
                      data-testid={`chapter-${item.id}`}
                      aria-current={item.id === chapter.id ? "page" : undefined}
                      disabled={editor.pending || editor.busy}
                      onClick={() => setSelected(item.id)}
                      className="flex w-full items-start justify-between gap-2 px-3 pt-2 text-left text-sm"
                    >
                      <span className="min-w-0 flex-1 truncate font-medium">{itemLabel}</span>
                      {itemPresentation === "accepted" && <CheckCircle2 aria-hidden="true" className="mt-0.5 h-4 w-4 shrink-0 text-primary" />}
                    </button>
                    <span aria-hidden="true" className={cn(
                      "block px-3 pb-2 text-xs",
                      itemPresentation === "accepted" ? "text-primary" : "text-muted-foreground",
                    )}>
                      {t(presentationLabelKey(itemPresentation))}
                    </span>
                  </div>
                );
              })}
            </nav>
          </aside>

          <div className="flex min-w-0 flex-col gap-4">
            <header className="rounded-xl border bg-card p-4 shadow-sm">
              <div className="flex flex-wrap items-start justify-between gap-4">
                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-2">
                    <Badge variant="outline">{t(`editor.kind.${chapter.kind}`, { number: chapterNumber })}</Badge>
                    <span className="text-xs text-muted-foreground">
                      {t("editor.chapterPosition", { number: chapterNumber, total: chapterTotal })}
                    </span>
                  </div>
                  <h2 className="mt-2 text-2xl font-semibold tracking-tight">{chapterLabel}</h2>
                  <div className="mt-2 flex flex-wrap gap-2" role="status" aria-live="polite">
                    <Badge data-testid="editor-saved" variant={chapter.saved && !pendingHere ? "secondary" : "outline"}>
                      {t(chapter.saved && !pendingHere ? "editor.saved" : "editor.pending")}
                    </Badge>
                    <Badge data-testid="editor-accepted" variant={chapter.accepted && !pendingHere ? "default" : "outline"}>
                      {t(chapter.accepted && !pendingHere ? "editor.accepted" : "editor.notAccepted")}
                    </Badge>
                    {(chapter.edited_since_acceptance || (pendingHere && chapter.acceptances.length > 0)) && (
                      <Badge data-testid="editor-edited" variant="outline">{t("editor.edited")}</Badge>
                    )}
                    {chapter.retained && <Badge data-testid="editor-retained" variant="outline">{t("editor.retained")}</Badge>}
                    {chapter.retired && <Badge data-testid="editor-retired" variant="outline">{t("editor.retired")}</Badge>}
                    {chapter.observed_source_differs && <Badge data-testid="editor-source-differs" variant="outline">{t("editor.sourceDiffers")}</Badge>}
                    {editor.view.source_matches_at_last_refresh === false && <Badge data-testid="editor-source-stale" variant="destructive">{t("editor.sourceStale")}</Badge>}
                  </div>
                </div>
                <div className="flex w-full min-w-0 flex-wrap items-center gap-2 lg:w-auto lg:justify-end">
                  <Button type="button" variant="outline" size="icon" aria-label={t("editor.previousChapter")} title={t("editor.previousChapter")}
                    disabled={!previousChapter || navigationDisabled} onClick={() => previousChapter && setSelected(previousChapter.id)}>
                    <ArrowLeft />
                  </Button>
                  <Button type="button" variant="outline" size="icon" aria-label={t("editor.nextChapter")} title={t("editor.nextChapter")}
                    disabled={!nextChapter || navigationDisabled} onClick={() => nextChapter && setSelected(nextChapter.id)}>
                    <ArrowRight />
                  </Button>
                  <Button type="button" variant="outline" disabled={actionDisabled} onClick={() => void editor.write({ type: "save" })}>
                    <Save />{t("editor.save")}
                  </Button>
                  <Button type="button" variant="outline" disabled={actionDisabled} onClick={() => void editor.write({ type: "refresh" })}>
                    <RefreshCw />{t("editor.refresh")}
                  </Button>
                  <Button ref={acceptRef} type="button" disabled={actionDisabled} onClick={() => void editor.write({ type: "accept", chapter_id: chapter.id })}>
                    <CheckCircle2 />{t("editor.accept")}
                  </Button>
                </div>
              </div>

              <div className="mt-4 rounded-lg border border-border/70 bg-background/40 p-3">
                <ol aria-label={t("editor.workflow.title")} className="grid gap-2 sm:grid-cols-3">
                  {workflow.map((step, index) => {
                    const number = index + 1;
                    const current = workflowStep === number;
                    const done = workflowStep > number;
                    return (
                      <li
                        key={step.key}
                        aria-current={current ? "step" : undefined}
                        data-state={current ? "current" : done ? "done" : "upcoming"}
                      >
                        <button
                          type="button"
                          data-workflow-step={step.key}
                          onClick={() => openWorkflowStep(step.key)}
                          className={cn(
                            "flex w-full min-w-0 items-start gap-3 rounded-lg border px-3 py-2 text-left transition-colors hover:bg-muted/40",
                            current ? "border-primary/60 bg-primary/10" : "border-border/60 bg-card/40",
                          )}
                        >
                          <span className={cn(
                            "mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-xs font-semibold",
                            current ? "bg-primary text-primary-foreground" : done ? "bg-primary/15 text-primary" : "bg-muted text-muted-foreground",
                          )}>
                            {done ? <CheckCircle2 aria-hidden="true" className="h-3.5 w-3.5" /> : number}
                          </span>
                          <span className="min-w-0">
                            <span className="block text-sm font-medium">{step.label}</span>
                            <span className="block text-xs text-muted-foreground">{step.hint}</span>
                          </span>
                        </button>
                      </li>
                    );
                  })}
                </ol>
                <p data-testid="chapter-workflow-hint" className="mt-3 text-sm text-muted-foreground">{workflowHint}</p>
              </div>

              {editor.pending && <p className="mt-3 text-sm text-amber-500">{t("editor.settleBeforeNavigation")}</p>}
            </header>

            {!hasText && !chapter.retired && (
              <div data-testid="empty-chapter-start" className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-primary/40 bg-primary/5 p-4">
                <p className="text-sm text-muted-foreground">{t("editor.workflow.emptyCallout")}</p>
                <Button type="button" size="sm" onClick={() => openWorkflowStep("translate")}>
                  {t("editor.workflow.openTranslate")}
                </Button>
              </div>
            )}

            {overlays.error && <p role="alert" className="text-destructive">{overlays.error}</p>}
            {activeOverlay && (
              <div role="status" data-testid="overlay-activation" data-overlay-id={activeOverlay.id}
                data-overlay-kind={activeOverlay.kind} data-overlay-side={activeOverlay.side}
                data-snapshot-id={activeOverlay.snapshot_id}
                data-overlay-start={activeOverlay.start} data-overlay-end={activeOverlay.end}
                data-overlay-offset-unit="utf16"
                data-finding-id={activeOverlay.finding_id ?? undefined}
                data-knowledge-id={activeOverlay.knowledge_id ?? undefined}
                className="rounded-lg border border-primary/40 bg-primary/5 p-3 text-sm">
                <p>{overlayLabel(activeOverlay, t)}</p>
                {activeOverlay.detail && <p>{activeOverlay.detail}</p>}
                {activeOverlay.suggested_text && <p>{t("editor.overlay.suggestion", { suggestion: activeOverlay.suggested_text })}</p>}
              </div>
            )}

            <div ref={editorRef} className="flex flex-col gap-4">
            {editor.view.chapters.map(item => (
              <div key={item.id} hidden={item.id !== chapter.id} className={item.id === chapter.id ? "grid min-h-[22rem] grid-cols-1 gap-4 lg:grid-cols-2" : "hidden"}>
                <div className="native-actions flex min-w-0 flex-col gap-2">
                  <p className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">{t("editor.source")}</p>
                  <MarkdownEditor documentKey={`${item.id}:${item.source}`} initialText={item.source} label={t("editor.source")} readOnly
                    overlays={item.id === chapter.id ? sourceOverlays : []} overlaySide="source" onOverlayActivate={setActiveOverlay} />
                </div>
                <div className="native-actions flex min-w-0 flex-col gap-2">
                  <p className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">{t("editor.translation")}</p>
                  <MarkdownEditor documentKey={`${editor.view!.checkpoint_id}:${item.id}:${editor.loadedDocuments[item.id] ?? ""}`} initialText={editor.input?.id === item.id ? editor.input.text : item.text}
                    label={t("editor.translation")} placeholder={item.text.trim() ? undefined : t("editor.workflow.translationPlaceholder")}
                    onChange={text => editor.change(item.id, text)}
                    externalText={externalTextState?.chapterId === item.id ? externalTextState.text : undefined}
                    target={assessmentTarget?.chapterId === item.id ? assessmentTarget.target : undefined}
                    overlays={item.id === chapter.id ? translationOverlays : []} overlaySide="translation" onOverlayActivate={setActiveOverlay} />
                </div>
              </div>
            ))}
            </div>

            {editor.view.review && (
              <div className="native-actions flex flex-col gap-3 rounded-xl border border-destructive/40 bg-destructive/5 p-4">
                <EditorialResolution key={`${editor.view.review.id}:${editor.view.revision}`} workspace={editor.view}
                  disabled={editor.busy || editor.pending || editor.needsReconnect || durablePaused || !attached} resolve={(revision, reviewId, chapters) => void editor.resolve(revision, reviewId, chapters)} />
                <EditorialSourceAdoption key={`structure:${editor.view.review.id}:${editor.view.revision}`} workspace={editor.view}
                  libraryPath={libraryPath}
                  disabled={editor.busy || editor.pending || editor.needsReconnect || durablePaused || !attached} adopt={(revision, reviewId, assignments) => void editor.adopt(revision, reviewId, assignments)} />
              </div>
            )}

            <section ref={toolsRef} className="rounded-xl border bg-card p-4 shadow-sm">
              <div className="flex flex-wrap items-end justify-between gap-2">
                <div>
                  <h3 className="text-sm font-semibold">{t("editor.chapterTools")}</h3>
                  <p className="text-xs text-muted-foreground">{t("editor.chapterToolsHint")}</p>
                </div>
                <span className="text-xs text-muted-foreground">{t("editor.workflow.optional")}</span>
              </div>
              <Tabs value={toolTab} onValueChange={value => setToolTab(value as ToolTab)} className="mt-3">
                <TabsList className="grid h-auto w-full grid-cols-2 gap-1 bg-muted p-1 sm:grid-cols-4">
                  <TabsTrigger value="translate">{t("editor.toolsTab.translate")}</TabsTrigger>
                  {hasLibrary && <TabsTrigger value="assess">{t("editor.toolsTab.assess")}</TabsTrigger>}
                  {hasLibrary && <TabsTrigger value="knowledge">{t("editor.toolsTab.knowledge")}</TabsTrigger>}
                  {hasLibrary && <TabsTrigger value="source">{t("editor.toolsTab.source")}</TabsTrigger>}
                </TabsList>
                <TabsContent forceMount value="translate" className="native-actions mt-4 data-[state=inactive]:hidden">
                  <TranslationGenerationPanel bookPath={bookPath} libraryPath={libraryPath ?? ""} chapterId={chapter.id}
                    heading={chapter.heading ?? t(`editor.kind.${chapter.kind}`)}
                    disabled={editor.busy || editor.pending || editor.needsReconnect || durablePaused || !attached}
                    stopDisabled={editor.needsReconnect || durablePaused || !attached}
                    hasExistingText={hasText}
                    onUseTranslation={applyGeneratedTranslation} />
                </TabsContent>
                {hasLibrary && (
                  <TabsContent forceMount value="assess" className="native-actions mt-4 data-[state=inactive]:hidden">
                    <TranslationAssessmentPanel bookPath={bookPath} libraryPath={libraryPath!}
                      chapterId={chapter.id} currentText={currentText} revision={editor.view.revision}
                      disabled={editor.busy || editor.pending || editor.needsReconnect || durablePaused || !attached}
                      onNavigate={target => setAssessmentTarget({ chapterId: chapter.id, target })}
                      onWorkspace={(workspace, refused) => {
                        const adoptText = editor.acceptAssessmentWrite(workspace, refused);
                        const saved = workspace.chapters.find(item => item.id === chapter.id);
                        if (adoptText && saved) setExternalTextState({ chapterId: chapter.id, text: saved.text });
                      }} />
                  </TabsContent>
                )}
                {hasLibrary && (
                  <TabsContent forceMount value="knowledge" className="native-actions mt-4 data-[state=inactive]:hidden">
                    <TranslationKnowledgePanel bookPath={bookPath} libraryPath={libraryPath!}
                      chapterId={chapter.id}
                      acceptanceId={chapter.acceptances[chapter.acceptances.length - 1]?.id ?? null}
                      active={active} attached={attached && !editor.needsReconnect && !durablePaused}
                      onChanged={() => void overlays.reload()} />
                  </TabsContent>
                )}
                {hasLibrary && (
                  <TabsContent forceMount value="source" className="native-actions mt-4 data-[state=inactive]:hidden">
                    <TranslationSourceUpdatePanel bookPath={bookPath} libraryPath={libraryPath!}
                      workspace={editor.view} active={active}
                      disabled={editor.busy || editor.pending || editor.needsReconnect || durablePaused || !attached}
                      stopDisabled={editor.needsReconnect || durablePaused || !attached}
                      onWorkspace={workspace => { editor.acceptAssessmentWrite(workspace, false); }}
                      onNavigate={target => setAssessmentTarget({ chapterId: chapter.id, target })} />
                  </TabsContent>
                )}
              </Tabs>
            </section>

            {hasLibrary && (
              <details className="rounded-xl border bg-card p-4 shadow-sm" data-testid="book-setup">
                <summary className="cursor-pointer list-none [&::-webkit-details-marker]:hidden">
                  <span className="text-sm font-semibold">{t("editor.bookSetup")}</span>
                  <span className="ml-2 text-xs text-muted-foreground">{t("editor.bookSetupHint")}</span>
                </summary>
                <div className="native-actions mt-4">
                  <CompanionTextPanel bookPath={bookPath} libraryPath={libraryPath!}
                    active={active && attached}
                    disabled={editor.busy || editor.needsReconnect || durablePaused || !attached} />
                  <p className="mt-4 text-xs text-muted-foreground">{t("editor.publicationMoved")}</p>
                </div>
              </details>
            )}
          </div>
        </div>
      )}
    </section>
  );
}
