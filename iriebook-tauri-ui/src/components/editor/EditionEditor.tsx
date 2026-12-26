import { useCallback, useEffect, useImperativeHandle, useRef, useState, type CSSProperties, type Ref, type UIEvent } from "react";
import { useTranslation } from "react-i18next";
import {
  ArrowLeft,
  ArrowRight,
  BookmarkPlus,
  CheckCircle2,
  FileSearch,
  History,
  ListChecks,
  LoaderCircle,
  Maximize2,
  MoreHorizontal,
  Sparkles,
  Minimize2,
  RefreshCw,
  Save,
} from "lucide-react";
import { commands, events, type EditorChapter, type MetadataRefreshPreview, type OverlaySpan } from "../../bindings";
import { cn } from "../../lib/utils";
import { readTranslationLocation, saveTranslationLocation } from "../../translationLocation";
import { MarkdownEditor } from "./MarkdownEditor";
import type { MarkdownLineTarget } from "./markdownNavigation";
import { useEditorialWorkspace } from "../../hooks/useEditorialWorkspace";
import { EditorialOpeningPrompt } from "./EditorialOpeningPrompt";
import { EditorialResolution } from "./EditorialResolution";
import { EditorialSourceAdoption } from "./EditorialSourceAdoption";
import { TranslationGenerationPanel } from "./TranslationGenerationPanel";
import { AutoTranslationPanel } from "./AutoTranslationPanel";
import { TranslationSourceUpdatePanel } from "./TranslationSourceUpdatePanel";
import { TranslationKnowledgePanel } from "./TranslationKnowledgePanel";
import { TranslationKnowledgeRevision } from "./TranslationKnowledgeRevision";
import { TranslationAssessmentPanel, type AssessmentNavigationTarget, type TranslationAssessmentActions } from "./TranslationAssessmentPanel";
import { ReviewConnectionSelector } from "./ReviewConnectionSelector";
import { StructureValidationPanel, type StructureValidationActions } from "./StructureValidationPanel";
import { MetadataRefreshDialog } from "./MetadataRefreshDialog";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "../ui/dropdown-menu";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import { ConfirmDialog } from "../ConfirmDialog";
import { toast } from "sonner";
import { useTranslationOverlays } from "../../hooks/useTranslationOverlays";
import { useTranslationAuto } from "../../hooks/useTranslationAuto";
import { useTranslationConnections } from "../../hooks/useTranslationConnections";
import { isKnowledgeRevisionFinished, knowledgeReviewForAcceptance, useKnowledgeRevision } from "../../hooks/useKnowledgeRevision";
import { overlayLabel } from "./overlayText";
import { useManuscriptFontSize, useManuscriptTheme, useScrollSync } from "./manuscriptPreferences";
import { syncMarkdownScroll } from "./markdownScrollSync";

const REVIEW_VISIBLE_KEY = "iriebook.review-highlights";
// Keep scroll ownership through CodeMirror's measurement/anchoring pass after a gesture.
const SCROLL_DRIVER_SETTLE_MS = 250;
const SCROLL_DRIVER_IDLE_MS = 500;

function readReviewVisible(): boolean {
  try {
    return window.localStorage.getItem(REVIEW_VISIBLE_KEY) !== "0";
  } catch {
    return true;
  }
}

function saveReviewVisible(visible: boolean) {
  try {
    window.localStorage.setItem(REVIEW_VISIBLE_KEY, visible ? "1" : "0");
  } catch {
    // A blocked storage area only loses the preference.
  }
}

export interface EditionEditorActions {
  validateStructure: () => void;
  openAutoTranslation: () => void;
}

type ToolTab = "translate" | "assess" | "knowledge" | "source";
type ChapterTab = "manuscript" | "tools";
type ChapterPresentation = "retired" | "retained" | "pending" | "edited" | "accepted" | "draft";

function chapterPresentation(chapter: EditorChapter, pendingHere: boolean): ChapterPresentation {
  if (chapter.retired) return "retired";
  if (chapter.retained) return "retained";
  if (pendingHere || !chapter.saved) return "pending";
  if (chapter.edited_since_acceptance) return "edited";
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
export function EditionEditor({ ref, bookPath, active, libraryPath, attached = true, targetLanguage = null, onOpenTranslationSettings, settingsRevision = 0 }: {
  ref?: Ref<EditionEditorActions>;
  bookPath: string;
  active: boolean;
  libraryPath?: string;
  attached?: boolean;
  targetLanguage?: string | null;
  onOpenTranslationSettings?: () => void;
  settingsRevision?: number;
}) {
  const { t } = useTranslation();
  const editor = useEditorialWorkspace(bookPath, active, libraryPath, attached);
  const [selected, setSelected] = useState(() => readTranslationLocation("chapter", bookPath));
  const selectChapter = (chapterId: string) => {
    setSelected(chapterId);
    saveTranslationLocation("chapter", bookPath, chapterId);
  };
  const [chapterTab, setChapterTab] = useState<ChapterTab>("manuscript");
  const [fullscreen, setFullscreen] = useState(false);
  const fontSize = useManuscriptFontSize();
  const manuscriptTheme = useManuscriptTheme();
  const scrollSynced = useScrollSync();
  const workspaceDialog = useRef<HTMLDialogElement>(null);
  const fullscreenButton = useRef<HTMLButtonElement>(null);
  const [toolTab, setToolTab] = useState<ToolTab>("translate");
  const [externalTextState, setExternalTextState] = useState<{ chapterId: string; text: string } | null>(null);
  const [manuscriptTarget, setManuscriptTarget] = useState<{
    chapterId: string;
    side: "source" | "translation";
    target: AssessmentNavigationTarget | MarkdownLineTarget;
  } | null>(null);
  const [activeOverlay, setActiveOverlay] = useState<OverlaySpan | null>(null);
  // Findings the reviewer skipped. This is view state: the report stays intact on disk, and a
  // dismissed finding is simply out of the queue until the review is reopened.
  const [dismissedFindings, setDismissedFindings] = useState<ReadonlySet<string>>(() => new Set());
  const [translationPreview, setTranslationPreview] = useState<HTMLDivElement | null>(null);
  const [revealSelectionAt, setRevealSelectionAt] = useState(0);
  const revealSelection = useCallback(() => setRevealSelectionAt(value => value + 1), []);
  const [reviewVisible, setReviewVisible] = useState(readReviewVisible);
  const [reviewClearedAt, setReviewClearedAt] = useState(0);
  const [undoRequestAt, setUndoRequestAt] = useState(0);
  const pendingApplied = useRef<{
    chapterId: string;
    snapshot: string;
    target: AssessmentNavigationTarget | null;
  } | null>(null);
  const appliedQueue = useRef<{ chapterId: string; findingId: string; order: string[] } | null>(null);
  const appliedNextRequested = useRef(false);
  const toggleReview = () => {
    const next = !reviewVisible;
    setReviewVisible(next);
    saveReviewVisible(next);
    if (!next) {
      setActiveOverlay(null);
      setManuscriptTarget(null);
      setReviewClearedAt(value => value + 1);
    }
  };
  const [autoRunning, setAutoRunning] = useState(false);
  const [beforeState, setBeforeState] = useState<{ chapterId: string; status: "saving" | "saved" } | null>(null);
  const [draftConfirmOpen, setDraftConfirmOpen] = useState(false);
  const [beforeError, setBeforeError] = useState<string | null>(null);
  const [knowledgePanel, setKnowledgePanel] = useState<{ acceptance: string; open: boolean } | null>(null);
  const [skippedKnowledge, setSkippedKnowledge] = useState<string | null>(null);
  const autoReloadedRun = useRef<{ id: string; reload: Promise<void> } | null>(null);
  const draftRequestedFor = useRef<string | null>(null);
  const draftRef = useRef<HTMLButtonElement>(null);
  const manuscriptTabRef = useRef<HTMLButtonElement>(null);
  const assessTabRef = useRef<HTMLButtonElement>(null);
  const assessmentActions = useRef<TranslationAssessmentActions>(null);
  const structureValidationActions = useRef<StructureValidationActions>(null);
  const [structureValidationOpen, setStructureValidationOpen] = useState(false);
  const [autoTranslationOpen, setAutoTranslationOpen] = useState(false);
  const [metadataRefresh, setMetadataRefresh] = useState<MetadataRefreshPreview | null>(null);
  const [metadataRefreshOpen, setMetadataRefreshOpen] = useState(false);
  useImperativeHandle(ref, () => ({
    validateStructure: () => {
      setStructureValidationOpen(true);
      structureValidationActions.current?.validate();
    },
    openAutoTranslation: () => setAutoTranslationOpen(true),
  }), []);
  const acceptRef = useRef<HTMLButtonElement | null>(null);
  const knowledgeActionRef = useRef<HTMLButtonElement>(null);
  const knowledgePanelRef = useRef<HTMLDivElement>(null);
  const translationPaneRef = useRef<HTMLDivElement>(null);
  const sourceScroller = useRef<HTMLElement | null>(null);
  const translationScroller = useRef<HTMLElement | null>(null);
  const mirroredScroll = useRef(new WeakMap<HTMLElement, number>());
  const scrollDriver = useRef<HTMLElement | null>(null);
  const scrollDriverRelease = useRef<number | null>(null);
  const scrollDriverReleaseDelay = useRef<number>(SCROLL_DRIVER_IDLE_MS);
  useEffect(() => {
    mirroredScroll.current = new WeakMap();
    scrollDriver.current = null;
    scrollDriverReleaseDelay.current = SCROLL_DRIVER_IDLE_MS;
    if (scrollDriverRelease.current !== null) {
      window.clearTimeout(scrollDriverRelease.current);
      scrollDriverRelease.current = null;
    }
    return () => {
      if (scrollDriverRelease.current !== null) {
        window.clearTimeout(scrollDriverRelease.current);
        scrollDriverRelease.current = null;
      }
    };
  }, [scrollSynced]);
  const chapter = editor.view?.chapters.find(chapter => chapter.id === selected) ?? editor.view?.chapters[0];
  const isMetadata = chapter?.kind === "metadata";
  const chapterIndex = editor.view?.chapters.findIndex(item => item.id === chapter?.id) ?? -1;
  const chapterNumber = chapterIndex >= 0 ? chapterIndex + 1 : 1;
  const chapterTotal = editor.view?.chapters.length ?? 0;
  const structureChapters = (editor.view?.chapters ?? [])
    .map((item, index) => ({
      id: item.id,
      label: item.heading ?? t(`editor.kind.${item.kind}`, { number: index + 1 }),
      savedText: item.saved_text,
      retired: item.retired,
      metadata: item.kind === "metadata",
    }))
    .filter(item => !item.retired && !item.metadata)
    .map(item => ({ id: item.id, label: item.label, savedText: item.savedText }));
  const pendingHere = chapter !== undefined && editor.input?.id === chapter.id;
  const currentText = pendingHere && editor.input ? editor.input.text : chapter?.text ?? "";
  const chapterLabel = chapter?.heading ?? t(`editor.kind.${chapter?.kind ?? "chapter"}`, { number: chapterNumber });
  const presentation = chapter ? chapterPresentation(chapter, pendingHere) : "draft";
  const hasText = currentText.trim().length > 0;
  const isAccepted = chapter?.accepted && !chapter.edited_since_acceptance && !pendingHere;
  const latestAcceptance = chapter?.acceptances[chapter.acceptances.length - 1]?.id ?? null;
  const acceptance = isAccepted && !isMetadata ? latestAcceptance : null;
  const hasLibrary = Boolean(libraryPath);
  const canReviewWithAi = hasLibrary && !isMetadata && hasText && !isAccepted && !chapter?.retired;
  // The header review selector and the tools-tab role hints share one settings view.
  // Hidden visited editions stay quiet.
  const connections = useTranslationConnections(
    active && (canReviewWithAi || (chapterTab === "tools" && onOpenTranslationSettings !== undefined)),
    settingsRevision,
  );
  const requiredRole = toolTab === "translate" ? "translator"
    : toolTab === "assess" ? "assessor"
      : toolTab === "knowledge" ? "knowledge"
        : null;
  const roleMissing = requiredRole !== null && connections.view !== null
    && connections.view.roles[requiredRole] === null;
  const currentAcceptance = useRef(acceptance);
  currentAcceptance.current = acceptance;
  const previousChapter = chapterIndex > 0 ? editor.view?.chapters[chapterIndex - 1] : undefined;
  const nextChapter = chapterIndex >= 0 ? editor.view?.chapters[chapterIndex + 1] : undefined;
  const overlays = useTranslationOverlays(
    bookPath,
    libraryPath ?? "",
    chapter?.id ?? "",
    chapter?.source ?? "",
    currentText,
    editor.view?.revision ?? "",
    active && !!chapter && !!libraryPath && !isMetadata,
  );
  const focusTranslation = () => {
    translationPaneRef.current?.querySelector<HTMLElement>('[contenteditable="true"]')?.focus();
  };
  useEffect(() => { setActiveOverlay(null); }, [chapter?.id]);
  useEffect(() => {
    if (isMetadata && chapterTab === "tools") setChapterTab("manuscript");
  }, [isMetadata, chapterTab]);
  useEffect(() => {
    if (active || !fullscreen) return;
    const dialog = workspaceDialog.current;
    if (dialog) {
      dialog.close();
      dialog.open = true;
    }
    setFullscreen(false);
  }, [active, fullscreen]);
  // A book-wide run changes the shared editorial session underneath this widget. Listen for
  // its progress even while this editor is on another tab, and reload once it settles.
  useEffect(() => {
    let alive = true;
    const unlisteners: Array<Promise<() => void>> = [];
    const reloadRun = (runId: string) => {
      if (autoReloadedRun.current?.id !== runId) {
        autoReloadedRun.current = { id: runId, reload: editor.reload() };
      }
      return autoReloadedRun.current.reload;
    };
    unlisteners.push(events.translationAutoProgressEvent.listen(event => {
      if (!alive || event.payload.book_path !== bookPath) return;
      const running = event.payload.state === "running";
      if (!running) void reloadRun(event.payload.run_id);
      setAutoRunning(running);
    }));
    unlisteners.push(events.translationAutoFinishedEvent.listen(event => {
      if (!alive || event.payload.book_path !== bookPath) return;
      setAutoRunning(false);
      const drafted = event.payload.applied.some(item => item.chapter === draftRequestedFor.current);
      draftRequestedFor.current = null;
      const reload = reloadRun(event.payload.run_id);
      if (drafted) void reload.then(() => {
        if (alive) requestAnimationFrame(focusTranslation);
      });
    }));
    unlisteners.push(events.translationAutoFailedEvent.listen(event => {
      if (!alive || event.payload.book_path !== bookPath) return;
      draftRequestedFor.current = null;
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
  const isDismissedFinding = (span: OverlaySpan) =>
    span.kind === "finding" && span.finding_id !== null && dismissedFindings.has(span.finding_id);
  const reviewFindings = translationOverlays.filter(span => span.kind === "finding" && !isDismissedFinding(span));
  const reviewIssues = translationOverlays.filter(span =>
    span.kind === "quote" || (span.kind === "finding" && !isDismissedFinding(span)));
  const visibleTranslationOverlays = reviewVisible
    ? translationOverlays.filter(span => !isDismissedFinding(span))
    : translationOverlays.filter(span => span.kind !== "finding" && span.kind !== "quote");
  const selectedFinding = reviewVisible
    ? translationOverlays.find(span =>
      span.id === activeOverlay?.id && span.kind === "finding" && !isDismissedFinding(span))
    : undefined;
  const findingToolbar = chapterTab === "manuscript" && translationPreview && selectedFinding?.finding_id
    ? { previewHost: translationPreview, findingId: selectedFinding.finding_id }
    : undefined;
  const overlayDetail = selectedFinding ?? (activeOverlay?.kind !== "finding" ? activeOverlay : null);
  const overlayExplanation = overlayDetail && (
    <div role="status" data-testid="overlay-activation" data-overlay-id={overlayDetail.id}
      data-overlay-kind={overlayDetail.kind} data-overlay-side={overlayDetail.side}
      data-snapshot-id={overlayDetail.snapshot_id}
      data-overlay-start={overlayDetail.start} data-overlay-end={overlayDetail.end}
      data-overlay-offset-unit="utf16"
      data-finding-id={overlayDetail.finding_id ?? undefined}
      data-knowledge-id={overlayDetail.knowledge_id ?? undefined}
      className={cn("min-w-0 break-words rounded-lg border border-primary/40 bg-primary/5 px-3 py-2 text-sm",
        selectedFinding && "mx-2 mt-2 max-h-[25dvh] shrink-0 overflow-y-auto text-base leading-relaxed")}>
      <p className="text-sm font-medium">{overlayLabel(overlayDetail, t)}</p>
      {overlayDetail.detail && <p>
        {selectedFinding && <strong>{t("editor.overlay.whyFlagged")} </strong>}{overlayDetail.detail}
      </p>}
      {overlayDetail.suggested_text && <p>{t("editor.overlay.suggestion", { suggestion: overlayDetail.suggested_text })}</p>}
    </div>
  );
  const selectNextAfterApplied = (spans?: OverlaySpan[]) => {
    if (!chapter) return false;
    const queue = appliedQueue.current;
    if (!queue || queue.chapterId !== chapter.id) return false;
    const fresh = (spans ?? overlays.view?.spans ?? []).filter(span =>
      span.side === "translation" && span.kind === "finding" && !isDismissedFinding(span));
    const next = queue.order.map(id => fresh.find(span => span.id === id)).find(Boolean)
      ?? fresh.find(span => span.finding_id !== queue.findingId)
      ?? fresh[0];
    appliedQueue.current = null;
    if (!next) return false;
    setActiveOverlay(next);
    setManuscriptTarget({ chapterId: chapter.id, side: "translation",
      target: { from: next.start, to: next.end, label: overlayLabel(next, t) } });
    return true;
  };
  const recordAppliedCorrection = (findingId: string, target: AssessmentNavigationTarget | null) => {
    if (!chapter) return;
    const index = reviewFindings.findIndex(span => span.finding_id === findingId);
    const order = index >= 0
      ? [...reviewFindings.slice(index + 1), ...reviewFindings.slice(0, index)].map(span => span.id)
      : reviewFindings.filter(span => span.finding_id !== findingId).map(span => span.id);
    appliedQueue.current = { chapterId: chapter.id, findingId, order };
    appliedNextRequested.current = false;
    pendingApplied.current = {
      chapterId: chapter.id,
      snapshot: overlays.view?.translation_snapshot_id ?? "",
      target,
    };
    setActiveOverlay(null);
  };
  useEffect(() => {
    const pending = pendingApplied.current;
    const view = overlays.view;
    if (!pending || !view || !chapter || chapter.id !== pending.chapterId) return;
    // Wait for the projection of the text that the apply saved, not the pre-apply ranges.
    if (view.translation_snapshot_id === pending.snapshot) return;
    pendingApplied.current = null;
    if (appliedNextRequested.current) {
      appliedNextRequested.current = false;
      if (selectNextAfterApplied(view.spans)) return;
    }
    setActiveOverlay(null);
    if (pending.target) {
      setManuscriptTarget({ chapterId: pending.chapterId, side: "translation", target: pending.target });
      // The applied card replaces the correction bubble, so reveal the replacement again after
      // that layout change, centered rather than merely at the viewport edge.
      revealSelection();
    }
  }, [overlays.view, chapter, t, dismissedFindings, revealSelection]);
  const requestNextFinding = () => {
    if (!chapter) return;
    if (pendingApplied.current) {
      appliedNextRequested.current = true;
      return;
    }
    selectNextAfterApplied();
  };
  const undoAppliedCorrection = () => {
    pendingApplied.current = null;
    appliedQueue.current = null;
    appliedNextRequested.current = false;
    setUndoRequestAt(value => value + 1);
  };
  useEffect(() => {
    pendingApplied.current = null;
    appliedQueue.current = null;
    appliedNextRequested.current = false;
  }, [chapter?.id]);
  // Skipping is local and immediate: no text changes, so unlike apply there is no new projection
  // to wait for. Move to the next finding in cyclic order, or close the bubble when none remain.
  const dismissFinding = (findingId: string) => {
    setDismissedFindings(previous => {
      const next = new Set(previous);
      next.add(findingId);
      return next;
    });
    if (!chapter) return;
    const index = reviewFindings.findIndex(span => span.finding_id === findingId);
    if (index < 0) return;
    let nextSpan: OverlaySpan | undefined;
    // The queue is already the dismissed set subtracted from the findings, so the only spans
    // left to consider are eligible; the loop exists to skip the current one and wrap.
    for (let step = 1; step < reviewFindings.length; step += 1) {
      const span = reviewFindings[(index + step) % reviewFindings.length];
      if (span.finding_id !== null) {
        nextSpan = span;
        break;
      }
    }
    if (!nextSpan) {
      setActiveOverlay(null);
      setManuscriptTarget(null);
      return;
    }
    setActiveOverlay(nextSpan);
    setManuscriptTarget({
      chapterId: chapter.id, side: "translation",
      target: { from: nextSpan.start, to: nextSpan.end, label: overlayLabel(nextSpan, t) },
    });
  };

  const reviewToggle = reviewIssues.length > 0 && (
    <Button type="button" variant="ghost" size="icon" className={cn("h-7 w-7 shrink-0", !reviewVisible && "text-muted-foreground")}
      aria-label={t("editor.toggleReview")} title={t("editor.toggleReview")}
      aria-pressed={reviewVisible} onClick={toggleReview}>
      <ListChecks aria-hidden="true" />
    </Button>
  );
  const actionDisabled = editor.busy || editor.needsReconnect || durablePaused || !attached;
  const beforeSaved = chapter !== undefined && beforeState?.chapterId === chapter.id && beforeState.status === "saved";
  const chapterAuto = useTranslationAuto(bookPath, libraryPath ?? "", Boolean(active && attached && libraryPath && chapter), editor.view?.revision ?? "", { kind: "chapter_draft", chapter: chapter?.id ?? "" });
  const bookAuto = useTranslationAuto(bookPath, libraryPath ?? "", Boolean(active && attached && libraryPath && editor.view), editor.view?.revision ?? "", { kind: "book" });
  const draftRunning = chapterAuto.running || chapterAuto.busy || bookAuto.running || bookAuto.busy;
  const draftChapterHasText = (chapter?.text ?? "").trim().length > 0;
  const knowledgeToolsOpen = chapterTab === "tools" && toolTab === "knowledge";
  const knowledge = useKnowledgeRevision(bookPath, libraryPath ?? "", chapter?.id ?? "",
    active && hasLibrary && attached && !isMetadata && !editor.needsReconnect && (Boolean(acceptance) || knowledgeToolsOpen),
    () => void overlays.reload());
  const knowledgeReview = knowledgeReviewForAcceptance(knowledge.view, chapter?.id ?? "", acceptance);
  const navigationDisabled = actionDisabled || editor.pending || draftRunning || knowledge.busy;
  const knowledgeMounted = acceptance !== null && knowledgePanel?.acceptance === acceptance;
  const knowledgeOpen = knowledgeMounted && knowledgePanel?.open === true;
  const knowledgeRecord = knowledgeReview.record;
  const knowledgeReady = knowledgeRecord?.can_review || knowledgeRecord?.status === "applying";
  const knowledgeDone = Boolean(isAccepted && (!hasLibrary || isKnowledgeRevisionFinished(knowledgeRecord)
    || (acceptance !== null && skippedKnowledge === acceptance)));
  const emptyKnowledge = knowledgeRecord?.can_review && knowledgeRecord.changes.length === 0;
  const nextStepAvailable = knowledgeDone || emptyKnowledge;
  // The onward action belongs in the chapter header ribbon as a first-class action; never
  // buried in the knowledge panel where a long review can push it out of view.
  const canSkipKnowledge = !emptyKnowledge || knowledge.error || knowledge.approval?.state === "conflict"
    || knowledge.approval?.state === "needs_reconciliation";
  const workflowStep = chapter?.retired ? 0 : !hasText ? 1 : !isAccepted ? 2 : knowledgeDone ? 5 : 4;
  const startDraft = async () => {
    if (!chapter) return;
    setChapterTab("manuscript");
    draftRequestedFor.current = chapter.id;
    // A saved draft is not an accepted translation: the editor still reviews and accepts it.
    if (!await chapterAuto.start()) draftRequestedFor.current = null;
  };
  const requestDraft = async () => {
    if (!chapter) return;
    if (draftChapterHasText) {
      setDraftConfirmOpen(true);
      return;
    }
    await startDraft();
  };
  const setDraftAsBefore = async () => {
    if (!chapter) return;
    setBeforeError(null);
    setBeforeState({ chapterId: chapter.id, status: "saving" });
    try {
      const result = await commands.translationGenerationSetKnowledgeBefore(bookPath, chapter.id);
      if (result.status === "error") throw new Error(result.error);
      setBeforeState({ chapterId: chapter.id, status: "saved" });
    } catch (error) {
      setBeforeState(null);
      setBeforeError(String(error));
    }
  };
  const manuscriptEditorClassName = cn(
    "manuscript-editor min-h-0 flex-1 rounded-none border-0 [--markdown-editor-min-height:0px]",
    manuscriptTheme === "old-book" && "manuscript-old-book",
  );
  const workflowHint = chapter?.retired
    ? t("editor.workflow.retired")
    : !hasText
      ? t(hasLibrary ? "editor.workflow.empty" : "editor.workflow.emptyManual")
      : pendingHere
        ? t("editor.workflow.pending")
        : chapter?.edited_since_acceptance
          ? t("editor.workflow.edited")
          : isAccepted
            ? t(knowledgeDone ? "editor.workflow.done" : "editor.workflow.accepted")
            : t(hasLibrary ? "editor.workflow.draft" : "editor.workflow.draftManual");
  const workflow = [
    { key: "translate", label: t("editor.workflow.translate") },
    { key: "review", label: t("editor.workflow.review") },
    { key: "accept", label: t("editor.workflow.accept") },
    ...(hasLibrary ? [{ key: "knowledge", label: t("editor.workflow.knowledge") }] : []),
  ];
  const reviewTranslation = () => {
    setKnowledgePanel(previous => previous && { ...previous, open: false });
    setChapterTab("manuscript");
    requestAnimationFrame(focusTranslation);
  };
  const reviewWithAi = () => {
    setToolTab("assess");
    setChapterTab("tools");
    assessmentActions.current?.start();
    requestAnimationFrame(() => assessTabRef.current?.focus());
  };
  const showKnowledge = () => {
    if (!acceptance) return;
    setKnowledgePanel({ acceptance, open: true });
    setChapterTab("manuscript");
    requestAnimationFrame(() => knowledgePanelRef.current?.focus());
  };
  const nextInWorkflow = () => {
    setKnowledgePanel(null);
    if (nextChapter) {
      selectChapter(nextChapter.id);
      setChapterTab("manuscript");
      requestAnimationFrame(() => manuscriptTabRef.current?.focus());
    } else if (acceptance) {
      setSkippedKnowledge(acceptance);
    }
  };
  const finishAndContinue = async () => {
    if (emptyKnowledge && knowledgeRecord) {
      showKnowledge();
      const result = await knowledge.apply(knowledgeRecord.operation, []);
      if (!isKnowledgeRevisionFinished(result?.record) || currentAcceptance.current !== acceptance) return;
    }
    nextInWorkflow();
  };
  const openWorkflowStep = (key: string) => {
    switch (key) {
      case "translate": draftRef.current?.focus(); break;
      case "accept":
        if (acceptRef.current) acceptRef.current.focus();
        else reviewTranslation();
        break;
      case "knowledge":
        if (knowledgeReview.record || knowledgeReview.running) showKnowledge();
        else {
          setSkippedKnowledge(null);
          requestAnimationFrame(() => knowledgeActionRef.current?.focus());
        }
        break;
      default: reviewTranslation();
    }
  };
  const showManuscriptTarget = (
    target: AssessmentNavigationTarget | MarkdownLineTarget,
    chapterId: string,
    side: "source" | "translation" = "translation",
  ) => {
    selectChapter(chapterId);
    setManuscriptTarget({ chapterId, side, target });
    setChapterTab("manuscript");
  };
  const applyGeneratedTranslation = async (text: string) => {
    if (!chapter) return;
    setExternalTextState({ chapterId: chapter.id, text });
    editor.change(chapter.id, text);
    await editor.write({ type: "save" });
    setChapterTab("manuscript");
    manuscriptTabRef.current?.focus();
  };

  const requestMetadataRefresh = async () => {
    if (!editor.view) return;
    const result = await commands.editorialMetadataRefreshPreview({
      edition_id: editor.view.edition_id,
      expected_revision: editor.view.revision,
    }, libraryPath ?? null);
    if (result.status === "error") {
      toast.error(result.error);
      return;
    }
    setMetadataRefresh(result.data);
    setMetadataRefreshOpen(true);
  };
  const applyMetadataRefresh = () => {
    setMetadataRefreshOpen(false);
    void editor.write({ type: "refresh_metadata" });
  };

  const toggleFullscreen = () => {
    const dialog = workspaceDialog.current;
    if (!dialog) return;
    // Reuse the inline dialog node so the editors keep their selection and undo history.
    dialog.close();
    if (fullscreen) dialog.open = true;
    else dialog.showModal();
    setFullscreen(!fullscreen);
    fullscreenButton.current?.focus();
  };

  const scrollGesturePane = (target: EventTarget | null) => {
    if (!(target instanceof Node)) return null;
    const source = sourceScroller.current;
    const translation = translationScroller.current;
    if (source && (source === target || source.contains(target))) return source;
    if (translation && (translation === target || translation.contains(target))) return translation;
    return null;
  };

  const releaseScrollDriverAfter = (delay: number) => {
    if (scrollDriverRelease.current !== null) {
      window.clearTimeout(scrollDriverRelease.current);
      scrollDriverRelease.current = null;
    }
    if (!scrollDriver.current) return;
    scrollDriverReleaseDelay.current = delay;
    scrollDriverRelease.current = window.setTimeout(() => {
      scrollDriver.current = null;
      scrollDriverRelease.current = null;
    }, delay);
  };

  const markScrollGesture = (event: { type: string; target: EventTarget | null }) => {
    const pane = scrollGesturePane(event.target);
    if (!pane) return;
    if (scrollDriverRelease.current !== null) {
      window.clearTimeout(scrollDriverRelease.current);
      scrollDriverRelease.current = null;
    }
    scrollDriver.current = pane;
    // Pointer and touch gestures release from the window listeners when they end.
    if (event.type === "wheel" || event.type === "keydown") {
      releaseScrollDriverAfter(SCROLL_DRIVER_IDLE_MS);
    }
  };

  useEffect(() => {
    if (!active) return;
    const release = () => releaseScrollDriverAfter(SCROLL_DRIVER_SETTLE_MS);
    const names = ["pointerup", "pointercancel", "touchend", "touchcancel"];
    for (const name of names) window.addEventListener(name, release, true);
    return () => {
      for (const name of names) window.removeEventListener(name, release, true);
    };
  }, [active]);

  const syncScroll = ({ target }: UIEvent) => {
    const source = sourceScroller.current;
    const translation = translationScroller.current;
    if (!source || !translation || (target !== source && target !== translation)) return;
    const [scrolled, other] = target === source ? [source, translation] : [translation, source];
    const owner = scrollDriver.current;
    // A programmatic mirror, including CodeMirror's own measurement adjustment,
    // is not a user scroll while another pane owns the gesture.
    if (owner && owner !== scrolled) return;
    // Keep ownership through momentum or trailing gesture scroll events.
    if (owner === scrolled && scrollDriverRelease.current !== null) {
      releaseScrollDriverAfter(scrollDriverReleaseDelay.current);
    }
    const top = scrolled.scrollTop;
    // The browser also emits a scroll event for the mirrored pane.
    if (!owner && mirroredScroll.current.get(scrolled) === top) return;
    mirroredScroll.current.delete(scrolled);
    syncMarkdownScroll(scrolled, other, mirroredScroll.current);
  };

  const chapterScrollHandlers = scrollSynced && active && chapterTab === "manuscript"
    ? {
        onScrollCapture: syncScroll,
        onWheelCapture: markScrollGesture,
        onPointerDownCapture: markScrollGesture,
        onTouchStartCapture: markScrollGesture,
        onKeyDownCapture: markScrollGesture,
      }
    : undefined;

  return (
    <section aria-label={t("editor.workspace")} className="flex min-h-0 flex-1 flex-col gap-3">
      {editor.error && <p role="alert" className="rounded-lg border border-destructive/40 bg-destructive/10 px-3 py-2 text-destructive">{editor.error}</p>}

      {editor.opening && <div className="native-actions">
        <EditorialOpeningPrompt opening={editor.opening} busy={editor.busy || editor.needsReconnect || editor.statusPaused || !attached}
          ownedCheckpointId={editor.view?.checkpoint_id}
          recover={editor.view ? editor.recoverLive : editor.recover}
          resume={editor.view ? editor.resumeLive : editor.resume}
          inspect={editor.view ? editor.inspectLive : editor.inspect} />
      </div>}

      {editor.needsReconnect && (
        <div role="status" className="flex flex-wrap items-center gap-3 rounded-lg border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-sm">
          <p>{t("editor.connection.required")}</p>
          <Button type="button" size="sm" disabled={editor.busy || editor.statusPaused || !attached} onClick={() => void editor.reconnect()}>
            {t("editor.connection.reconnect")}
          </Button>
        </div>
      )}

      {editor.statusPaused && <p role="status" className="rounded-lg border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-sm">{t("editor.status.paused")}</p>}
      {editor.recoveryPaused && (
        <div role="status" className="flex flex-wrap items-center gap-3 rounded-lg border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-sm">
          <p>{t("editor.live.paused")}</p>
          <Button type="button" variant="outline" size="sm"
            disabled={editor.busy || !attached} onClick={() => void editor.inspectLive()}>
            {t("editor.live.inspect")}
          </Button>
        </div>
      )}

      {!editor.view && !editor.opening && editor.busy && (
        <p
          role="status"
          aria-live="polite"
          data-testid="editor-opening"
          className="flex items-center gap-2 rounded-lg border bg-card px-3 py-2 text-sm text-muted-foreground"
        >
          <LoaderCircle aria-hidden="true" data-testid="editor-opening-spinner" className="size-4 motion-safe:animate-spin" />
          <span>{t("editor.saving")}</span>
        </p>
      )}

      {!editor.view && !editor.opening && editor.error && (
        <div>
          <Button type="button" disabled={editor.busy} onClick={() => void editor.inspect()}>{t("editor.retryOpen")}</Button>
        </div>
      )}

      {editor.view && chapter && (
        <div className="grid min-h-0 flex-1 gap-3 lg:grid-rows-[minmax(0,1fr)] lg:grid-cols-[12rem_minmax(0,1fr)]">
          <aside className="flex min-h-0 min-w-0 flex-col gap-2 rounded-lg border bg-card p-2 lg:sticky lg:top-0 lg:max-h-full lg:self-start">
            <div className="flex items-center justify-between gap-2 px-2 py-1">
              <h3 className="text-sm font-semibold">{t("editor.chapters")}</h3>
              <span className="text-xs text-muted-foreground">{chapterNumber}/{chapterTotal}</span>
            </div>
            <nav aria-label={t("editor.chapters")} className="flex min-h-0 gap-1 overflow-x-auto pb-1 lg:flex-col lg:overflow-y-auto lg:overflow-x-hidden lg:pb-0">
              {editor.view.chapters.map((item, index) => {
                const itemPresentation = chapterPresentation(item, item.id === chapter.id && pendingHere);
                const itemLabel = item.heading ?? t(`editor.kind.${item.kind}`, { number: index + 1 });
                return (
                  <div
                    key={item.id}
                    className="w-40 shrink-0 lg:w-auto"
                  >
                    <button
                      type="button"
                      data-testid={`chapter-${item.id}`}
                      aria-current={item.id === chapter.id ? "page" : undefined}
                      disabled={navigationDisabled}
                      onClick={() => selectChapter(item.id)}
                      aria-label={itemLabel}
                      className={cn(
                        "flex w-full items-start justify-between gap-2 rounded-md border px-2 py-1.5 text-left text-sm transition-colors focus-visible:outline-2 focus-visible:outline-ring disabled:opacity-60",
                        item.id === chapter.id
                          ? "border-primary/60 bg-primary/10"
                          : "border-transparent hover:border-border hover:bg-muted/60",
                      )}
                    >
                      <span className="min-w-0 flex-1">
                        <span className="block break-words font-medium">{itemLabel}</span>
                        <span aria-hidden="true" className={cn(
                          "block text-xs",
                          itemPresentation === "accepted" ? "text-status-blue" : "text-muted-foreground",
                        )}>
                          {t(presentationLabelKey(itemPresentation))}
                        </span>
                      </span>
                      {itemPresentation === "accepted" && <CheckCircle2 aria-hidden="true" className="mt-0.5 h-4 w-4 shrink-0 text-status-blue" />}
                    </button>
                  </div>
                );
              })}
            </nav>
          </aside>

          <div className="flex min-h-0 min-w-0 flex-col">
          <Tabs value={chapterTab} onValueChange={value => setChapterTab(value as ChapterTab)} asChild>
          <dialog ref={workspaceDialog} open role={fullscreen ? undefined : "presentation"}
            aria-label={fullscreen ? t("editor.chapterView") : undefined}
            onCancel={event => {
              event.preventDefault();
              toggleFullscreen();
            }}
            style={{ "--manuscript-font-size": `${fontSize}px` } as CSSProperties}
            className={cn(
              "m-0 flex min-h-0 max-h-none w-full min-w-0 max-w-none flex-col gap-3 text-foreground",
              fullscreen
                ? "fixed inset-0 h-dvh max-h-none overflow-auto bg-background p-3 sm:p-5"
                : "relative overflow-visible bg-transparent lg:flex-1",
            )}>
            <header className="min-w-0 shrink-0 rounded-lg border bg-card p-2.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex min-w-0 flex-1 flex-wrap items-center gap-x-2 gap-y-1">
                  <span className="text-xs text-muted-foreground">
                    {t("editor.chapterPosition", { number: chapterNumber, total: chapterTotal })}
                  </span>
                  <h2 className="break-words text-lg font-semibold tracking-tight">{chapterLabel}</h2>
                  <div className="flex flex-wrap gap-1" role="status" aria-live="polite">
                    <Badge data-testid="editor-saved" variant={chapter.saved && !pendingHere ? "secondary" : "outline"}>
                      {t(chapter.saved && !pendingHere ? "editor.saved" : "editor.pending")}
                    </Badge>
                    <Badge data-testid="editor-accepted" variant="outline"
                      className={isAccepted ? "border-status-blue/40 bg-status-blue/15 text-status-blue" : undefined}>
                      {t(isAccepted ? "editor.accepted" : "editor.notAccepted")}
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
                <div className={cn("flex w-full min-w-0 flex-wrap items-center gap-1.5 lg:justify-end", fullscreen ? "sm:w-auto" : "lg:w-auto")}>
                  <Button type="button" variant="outline" size="icon" aria-label={t("editor.previousChapter")} title={t("editor.previousChapter")}
                    disabled={!previousChapter || navigationDisabled} onClick={() => previousChapter && selectChapter(previousChapter.id)}>
                    <ArrowLeft />
                  </Button>
                  {(!nextStepAvailable || chapter.retired) && <Button type="button" variant="outline" size="icon" aria-label={t("editor.nextChapter")} title={t("editor.nextChapter")}
                    disabled={!nextChapter || navigationDisabled} onClick={() => nextChapter && selectChapter(nextChapter.id)}>
                    <ArrowRight />
                  </Button>}
                  {hasLibrary && !chapter.retired && <Button ref={draftRef} type="button" size="sm" data-testid="draft-with-ai"
                    variant={!hasText || draftRunning ? "default" : "outline"}
                    disabled={navigationDisabled} onClick={() => void requestDraft()}>
                    {draftRunning ? <LoaderCircle aria-hidden="true" className="animate-spin" /> : <Sparkles aria-hidden="true" />}
                    {t(draftRunning ? "editor.draftWithAi.running" : "editor.draftWithAi.action")}
                  </Button>}
                  {chapterAuto.running && (
                    <Button type="button" size="sm" variant="outline" onClick={() => void chapterAuto.cancel()}>
                      {t("editor.draftWithAi.stop")}
                    </Button>
                  )}
                  {draftRunning && (
                    <span role="status" data-testid="draft-progress" className="text-xs text-muted-foreground">
                      {chapterAuto.progress
                        ? [
                          t(`translation.auto.stage.${chapterAuto.progress.stage}`),
                          chapterAuto.progress.heading,
                          chapterAuto.progress.total_batches > 0
                            ? t("translation.auto.batch", {
                              completed: chapterAuto.progress.completed_batches,
                              total: chapterAuto.progress.total_batches,
                            })
                            : null,
                        ].filter(Boolean).join(" · ")
                        : t("editor.draftWithAi.preparing")}
                    </span>
                  )}
                  <Button type="button" size="sm" variant="outline" disabled={actionDisabled || draftRunning} onClick={() => void editor.write({ type: "save" })}>
                    <Save />{t("editor.save")}
                  </Button>
                  {beforeSaved && <span role="status" data-testid="editor-before-saved" className="text-xs font-medium text-status-blue">
                    {t("editor.beforeSaved")}
                  </span>}
                  {beforeError && <p role="alert" className="w-full text-sm text-destructive">{beforeError}</p>}
                  {canReviewWithAi && (
                    <>
                      <Button type="button" size="sm" variant="outline" disabled={navigationDisabled} onClick={reviewWithAi}>
                        <ListChecks aria-hidden="true" />{t("editor.workflow.reviewWithAi")}
                      </Button>
                      <ReviewConnectionSelector
                        view={connections.view}
                        busy={connections.busy}
                        onSelect={connection => void connections.setRole("assessor", connection)}
                      />
                    </>
                  )}
                  {canReviewWithAi && connections.error && (
                    <p role="alert" className="w-full text-xs text-destructive">{connections.error}</p>
                  )}
                  {!isAccepted && !chapter.retired && (
                    <Button ref={acceptRef} type="button" size="sm" variant={hasText ? "default" : "outline"}
                      disabled={!hasText || actionDisabled || draftRunning}
                      onClick={() => void editor.write({ type: "accept", chapter_id: chapter.id })}>
                      <CheckCircle2 />{t(chapter.acceptances.length ? "editor.workflow.acceptChanges" : "editor.accept")}
                    </Button>
                  )}
                  {!chapter.retired && acceptance && hasLibrary && !knowledgeDone && (
                    <>
                      {!emptyKnowledge && (!knowledgeReady || !knowledgeOpen || chapterTab !== "manuscript") && (
                        <Button ref={knowledgeActionRef} type="button" size="sm"
                          disabled={actionDisabled || knowledge.busy || draftRunning}
                          onClick={() => {
                            showKnowledge();
                            if (!knowledgeReady && !knowledgeReview.running) void knowledge.start(acceptance);
                          }}>
                          {t(knowledgeReview.running ? "editor.workflow.generatingKnowledge"
                            : knowledgeReady ? "editor.workflow.reviewKnowledge"
                            : knowledgeReview.operation?.status === "incomplete" ? "editor.workflow.resumeKnowledge"
                            : "editor.workflow.generateKnowledge")}
                        </Button>
                      )}
                      {canSkipKnowledge && <Button type="button" size="sm" variant="ghost"
                        disabled={navigationDisabled} onClick={nextInWorkflow}>
                        {t(nextChapter ? "editor.workflow.skipToNextChapter" : "editor.workflow.skipKnowledge")}
                      </Button>}
                    </>
                  )}
                  {!chapter.retired && nextStepAvailable && (
                    <Button type="button" size="sm" disabled={navigationDisabled} onClick={() => void finishAndContinue()}>
                      {t(nextChapter ? "editor.workflow.nextChapter" : "editor.workflow.finishKnowledge")}
                      {nextChapter && <ArrowRight aria-hidden="true" />}
                    </Button>
                  )}
                  {(chapterAuto.error ?? bookAuto.error) && <p role="alert" data-testid="draft-error" className="w-full text-sm text-destructive">{chapterAuto.error ?? bookAuto.error}</p>}
                  <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                      <Button type="button" variant="ghost" size="icon" data-testid="editor-actions-menu"
                        aria-label={t("editor.moreActions")} title={t("editor.moreActions")}>
                        <MoreHorizontal aria-hidden="true" />
                      </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end" className="w-64">
                      {!isMetadata && (
                        <DropdownMenuItem disabled={actionDisabled || beforeState?.status === "saving"}
                          title={t("editor.setBeforeHint")} onSelect={() => void setDraftAsBefore()}>
                          <BookmarkPlus aria-hidden="true" />
                          {t("editor.setBefore")}
                        </DropdownMenuItem>
                      )}
                      {isMetadata ? (
                        <DropdownMenuItem disabled={actionDisabled || editor.pending} onSelect={() => void requestMetadataRefresh()}>
                          <RefreshCw aria-hidden="true" />
                          {t("editor.metadataRefresh.action")}
                        </DropdownMenuItem>
                      ) : (
                        <DropdownMenuItem disabled={actionDisabled} onSelect={() => void editor.write({ type: "refresh" })}>
                          <RefreshCw aria-hidden="true" />
                          {t("editor.refresh")}
                        </DropdownMenuItem>
                      )}
                      <DropdownMenuSeparator />
                      <DropdownMenuLabel>{t("editor.diagnostics")}</DropdownMenuLabel>
                      <DropdownMenuItem disabled={editor.busy || !attached} onSelect={() => void editor.inspectStatus()}>
                        <FileSearch aria-hidden="true" />
                        {t("editor.status.inspect")}
                      </DropdownMenuItem>
                      <DropdownMenuItem
                        disabled={editor.busy || editor.needsReconnect || editor.statusPaused || !attached}
                        onSelect={() => void editor.inspectLive()}>
                        <History aria-hidden="true" />
                        {t("editor.live.inspect")}
                      </DropdownMenuItem>
                    </DropdownMenuContent>
                  </DropdownMenu>
                </div>
              </div>

              <div className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1.5 border-t pt-1.5">
                <TabsList aria-label={t("editor.chapterView")} className="h-auto">
                  <TabsTrigger ref={manuscriptTabRef} value="manuscript">{t("editor.manuscript")}</TabsTrigger>
                  {!isMetadata && <TabsTrigger value="tools">{t("editor.chapterTools")}</TabsTrigger>}
                </TabsList>
                {!isMetadata && <ol aria-label={t("editor.workflow.title")} className="flex flex-wrap gap-0.5">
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
                          disabled={(step.key === "accept" && actionDisabled)
                            || (step.key === "translate" && (!hasLibrary || chapter.retired))
                            || (step.key === "knowledge" && (!acceptance || chapter.retired))}
                          className={cn(
                            "flex items-center gap-1 rounded-md px-1.5 py-0.5 text-xs font-medium transition-colors hover:bg-muted focus-visible:outline-2 focus-visible:outline-ring disabled:opacity-60",
                            current ? "bg-status-blue/10 text-status-blue" : "text-muted-foreground",
                          )}
                        >
                          <span aria-hidden="true" className={cn(
                            "flex size-4 shrink-0 items-center justify-center rounded-full text-[10px] font-semibold",
                            current ? "bg-status-blue text-status-blue-foreground" : done ? "bg-status-blue/15 text-status-blue" : "bg-muted text-muted-foreground",
                          )}>
                            {done ? <CheckCircle2 aria-hidden="true" className="h-3 w-3" /> : number}
                          </span>
                          {step.label}
                        </button>
                      </li>
                    );
                  })}
                </ol>}
                <p data-testid="chapter-workflow-hint" title={workflowHint} className="min-w-0 flex-[1_1_8rem] truncate text-xs text-muted-foreground">{isMetadata ? t("editor.metadataHint") : workflowHint}</p>
                <div className="ml-auto flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                  <Button ref={fullscreenButton} type="button" variant="outline" size="sm" onClick={toggleFullscreen}>
                    {fullscreen ? <Minimize2 /> : <Maximize2 />}
                    {t(fullscreen ? "editor.exitFullscreen" : "editor.enterFullscreen")}
                  </Button>
                </div>
              </div>
            </header>

            {/* Keep both panels mounted so tab changes preserve editor history and tool state. */}
            <TabsContent value="manuscript" forceMount hidden={chapterTab !== "manuscript"}
              className={cn("mt-0 flex min-h-0 min-w-0 flex-1 flex-col gap-3", fullscreen && "min-h-72")}>
              {overlays.error && <p role="alert" className="text-destructive">{overlays.error}</p>}
              {!selectedFinding && overlayExplanation}

              {knowledgeMounted && !chapter.retired && (
                <div key={acceptance} ref={knowledgePanelRef} tabIndex={-1} hidden={!knowledgeOpen}
                  data-testid="knowledge-flow-panel"
                  className={cn("native-actions shrink-0", fullscreen && "max-h-[42dvh] overflow-y-auto")}>
                  <div className="mb-2 flex flex-wrap gap-2">
                    <Button type="button" size="sm" variant="outline" onClick={reviewTranslation}>
                      <ArrowLeft aria-hidden="true" />{t("editor.workflow.backToTranslation")}
                    </Button>
                  </div>
                  <TranslationKnowledgeRevision revision={knowledge} chapter={chapter.id} acceptance={acceptance}
                    guided disabled={actionDisabled || draftRunning} />
                </div>
              )}

              <div className="min-h-0 flex-1">
                {editor.view.chapters.map(item => (
                  <div key={item.id} hidden={item.id !== chapter.id}
                    className={item.id !== chapter.id ? "hidden" : cn("grid h-full min-h-0 min-w-0 gap-3", fullscreen ? "grid-cols-2" : "md:grid-cols-2")}
                    {...(item.id === chapter.id && chapterScrollHandlers ? chapterScrollHandlers : {})}>
                    <div className="native-actions flex min-h-0 min-w-0 flex-col overflow-hidden rounded-lg border bg-muted/25">
                      <MarkdownEditor documentKey={`${item.id}:${item.source}`} initialText={item.source} label={t("editor.source")} readOnly paragraphNumbers
                        className={manuscriptEditorClassName}
                        scrollContainerRef={item.id === chapter.id ? sourceScroller : undefined}
                        target={manuscriptTarget?.chapterId === item.id && manuscriptTarget.side === "source" ? manuscriptTarget.target : undefined}
                         overlays={item.id === chapter.id ? sourceOverlays : []} overlaySide="source"
                         activeOverlayId={activeOverlay?.id} onOverlayActivate={setActiveOverlay} />
                    </div>
                    <div ref={item.id === chapter.id ? translationPaneRef : undefined} tabIndex={-1}
                      className="native-actions flex min-h-0 min-w-0 flex-col overflow-hidden rounded-lg border border-primary/40 bg-card focus-visible:outline-2 focus-visible:outline-ring">
                      <MarkdownEditor documentKey={`${editor.view!.checkpoint_id}:${item.id}:${editor.loadedDocuments[item.id] ?? ""}`} initialText={editor.input?.id === item.id ? editor.input.text : item.text}
                        label={t("editor.translation")} placeholder={item.text.trim() ? undefined : t("editor.workflow.translationPlaceholder")}
                        paragraphNumbers
                        className={manuscriptEditorClassName}
                        scrollContainerRef={item.id === chapter.id ? translationScroller : undefined}
                        onChange={text => editor.change(item.id, text)}
                        externalText={externalTextState?.chapterId === item.id ? externalTextState.text : undefined}
                        target={manuscriptTarget?.chapterId === item.id && manuscriptTarget.side === "translation" ? manuscriptTarget.target : undefined}
                         overlays={item.id === chapter.id ? visibleTranslationOverlays : []} overlaySide="translation"
                         activeOverlayId={reviewVisible ? activeOverlay?.id : undefined} onOverlayActivate={setActiveOverlay}
                         reviewToggle={item.id === chapter.id ? reviewToggle : undefined}
                         clearSelectionAt={item.id === chapter.id ? reviewClearedAt : undefined}
                         revealSelectionAt={item.id === chapter.id ? revealSelectionAt : undefined}
                         undoRequestAt={item.id === chapter.id ? undoRequestAt : undefined}
                         toolbarPreviewRef={item.id === chapter.id ? setTranslationPreview : undefined} />
                    </div>
                  </div>
                ))}
              </div>

            </TabsContent>

            {!isMetadata && <TabsContent value="tools" forceMount hidden={chapterTab !== "tools"} className="mt-0 min-w-0 rounded-lg border bg-card p-3">
              <Tabs value={toolTab} onValueChange={value => setToolTab(value as ToolTab)}>
                <TabsList aria-label={t("editor.chapterTools")} className="flex h-auto w-fit max-w-full flex-wrap justify-start gap-1">
                  <TabsTrigger value="translate" className="whitespace-normal px-2">{t("editor.toolsTab.translate")}</TabsTrigger>
                  {hasLibrary && <TabsTrigger ref={assessTabRef} value="assess" className="whitespace-normal px-2">{t("editor.toolsTab.assess")}</TabsTrigger>}
                  {hasLibrary && <TabsTrigger value="knowledge" className="whitespace-normal px-2">{t("editor.toolsTab.knowledge")}</TabsTrigger>}
                  {hasLibrary && <TabsTrigger value="source" className="whitespace-normal px-2">{t("editor.toolsTab.source")}</TabsTrigger>}
                </TabsList>
                {roleMissing && onOpenTranslationSettings && (
                  <div data-testid="translation-settings-hint"
                    className="mt-3 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-dashed bg-muted/20 px-3 py-2 text-sm">
                    <span className="text-muted-foreground">{t(`translation.settings.missing.${toolTab}`)}</span>
                    <Button type="button" size="sm" variant="outline" onClick={onOpenTranslationSettings}>
                      {t("translation.settings.configure")}
                    </Button>
                  </div>
                )}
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
                    <Button type="button" size="sm" variant="outline" className="mb-3" onClick={reviewTranslation}>
                      <ArrowLeft aria-hidden="true" />{t("editor.workflow.backToTranslation")}
                    </Button>
                    <p className="mb-3 text-xs text-muted-foreground">{t("editor.workflow.optional")}</p>
                    <TranslationAssessmentPanel ref={assessmentActions} bookPath={bookPath} libraryPath={libraryPath!}
                      chapterId={chapter.id} currentText={currentText} revision={editor.view.revision}
                      toolbar={findingToolbar}
                      dismissed={dismissedFindings}
                      onDismiss={dismissFinding}
                      onRestoreDismissed={() => setDismissedFindings(new Set())}
                      disabled={actionDisabled || editor.pending || draftRunning}
                      onNavigate={(target, findingId) => {
                        setReviewVisible(true);
                        saveReviewVisible(true);
                        const span = translationOverlays.find(candidate =>
                          candidate.kind === "finding" && candidate.finding_id === findingId);
                        if (span) setActiveOverlay(span);
                        showManuscriptTarget(target, chapter.id);
                      }}
                      onApplied={recordAppliedCorrection}
                      onUndo={undoAppliedCorrection}
                      onNextFinding={requestNextFinding}
                      previewHost={translationPreview ?? undefined}
                      onBubbleShown={revealSelection}
                      onNavigateLine={(side, target) => showManuscriptTarget(target, chapter.id, side)}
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
                      chapterReview={knowledgeToolsOpen && (
                        <TranslationKnowledgeRevision revision={knowledge} chapter={chapter.id}
                          acceptance={latestAcceptance} disabled={actionDisabled || draftRunning} />
                      )}
                      active={active && knowledgeToolsOpen}
                      attached={attached && !editor.needsReconnect && !durablePaused}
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
                      onNavigate={showManuscriptTarget} />
                  </TabsContent>
                )}
              </Tabs>
            </TabsContent>}

            {editor.view.review && (
              <div className="native-actions flex flex-col gap-3 rounded-xl border border-destructive/40 bg-destructive/5 p-4">
                <EditorialResolution key={`${editor.view.review.id}:${editor.view.revision}`} workspace={editor.view}
                  disabled={editor.busy || editor.pending || editor.needsReconnect || durablePaused || !attached} resolve={(revision, reviewId, chapters) => void editor.resolve(revision, reviewId, chapters)} />
                <EditorialSourceAdoption key={`structure:${editor.view.review.id}:${editor.view.revision}`} workspace={editor.view}
                  libraryPath={libraryPath}
                  disabled={editor.busy || editor.pending || editor.needsReconnect || durablePaused || !attached} adopt={(revision, reviewId, assignments) => void editor.adopt(revision, reviewId, assignments)} />
              </div>
            )}


            {active && attached && editor.view && libraryPath && (
              <div role="dialog" aria-modal="false"
                style={{ display: autoTranslationOpen ? "block" : "none" }}
                className="fixed right-3 top-20 z-40 w-[min(42rem,calc(100vw-1.5rem))] max-h-[80dvh] overflow-auto">
                <AutoTranslationPanel
                  auto={bookAuto}
                  dirty={editor.view.dirty}
                  pending={editor.pending}
                  busy={editor.busy}
                  onClose={() => setAutoTranslationOpen(false)}
                />
              </div>
            )}
            <MetadataRefreshDialog open={metadataRefreshOpen} preview={metadataRefresh}
              onOpenChange={setMetadataRefreshOpen} onConfirm={applyMetadataRefresh} />
            <StructureValidationPanel
              ref={structureValidationActions}
              open={structureValidationOpen}
              onClose={() => setStructureValidationOpen(false)}
              bookPath={bookPath}
              editionId={editor.view.edition_id}
              chapters={structureChapters}
              targetLanguage={targetLanguage}
              revision={editor.view.revision}
              pending={editor.pending}
              disabled={editor.busy || editor.needsReconnect || durablePaused || !attached}
              onNavigate={(chapterId, target) => showManuscriptTarget(target, chapterId)}
              onWorkspace={(workspace, chapterId, refused) => {
                const adoptText = editor.acceptAssessmentWrite(workspace, refused);
                const saved = workspace.chapters.find(item => item.id === chapterId);
                if (adoptText && saved) setExternalTextState({ chapterId, text: saved.text });
              }}
            />
            <div role="status" className="pointer-events-none absolute bottom-1 right-2 z-10 flex h-5 items-center justify-end gap-1.5 rounded bg-background/80 px-1 text-xs text-muted-foreground empty:hidden">
              {editor.busy && (
                <>
                  <LoaderCircle aria-hidden="true" className="size-3 shrink-0 motion-safe:animate-spin" />
                  <span className="truncate">{t("editor.saving")}</span>
                </>
              )}
              {!editor.busy && editor.pending && (
                <span className="truncate" title={t("editor.settleBeforeNavigation")}>{t("editor.settleBeforeNavigation")}</span>
              )}
            </div>
            {/* Fullscreen puts this dialog in the browser's top layer, above every z-index
                outside it. A confirmation rendered as its sibling would be painted behind
                the workspace, so it lives inside the same top-layer subtree. */}
            <ConfirmDialog open={draftConfirmOpen} onOpenChange={setDraftConfirmOpen}
              title={t("editor.draftWithAi.confirmTitle")}
              description={t("editor.draftWithAi.confirmBody")}
              confirmText={t("editor.draftWithAi.confirm")}
              cancelText={t("editor.draftWithAi.cancel")}
              onConfirm={() => void startDraft()}
              onCancel={() => setDraftConfirmOpen(false)} />
          </dialog>
          </Tabs>
          </div>
        </div>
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
            <Button type="button" size="sm" disabled={editor.busy || !attached} onClick={() => void editor.confirmStatus()}>
              {t("editor.status.confirm")}
            </Button>
          </div>
        </section>
      )}
    </section>
  );
}
