import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { MarkdownEditor } from "./MarkdownEditor";
import { useEditorialWorkspace } from "../../hooks/useEditorialWorkspace";
import { EditorialOpeningPrompt } from "./EditorialOpeningPrompt";
import { EditorialResolution } from "./EditorialResolution";
import { EditorialSourceAdoption } from "./EditorialSourceAdoption";
import { TranslationGenerationPanel } from "./TranslationGenerationPanel";
import { TranslationSourceUpdatePanel } from "./TranslationSourceUpdatePanel";
import { TranslationKnowledgePanel } from "./TranslationKnowledgePanel";
import { TranslationAssessmentPanel, type AssessmentNavigationTarget } from "./TranslationAssessmentPanel";
import { CompanionTextPanel } from "./CompanionTextPanel";
import { PublicationPanel } from "./PublicationPanel";
import { useTranslationOverlays } from "../../hooks/useTranslationOverlays";
import { overlayLabel } from "./overlayText";
import type { OverlaySpan } from "../../bindings";

/** Thin bilingual presentation; every durable operation is one shared-Rust call. */
export function EditionEditor({ bookPath, active, libraryPath, attached = true }: { bookPath: string; active: boolean; libraryPath?: string; attached?: boolean }) {
  const { t } = useTranslation();
  const editor = useEditorialWorkspace(bookPath, active, libraryPath, attached);
  const [selected, setSelected] = useState<string | null>(null);
  const [assessmentText, setAssessmentText] = useState<{ chapterId: string; text: string } | null>(null);
  const [assessmentTarget, setAssessmentTarget] = useState<{ chapterId: string; target: AssessmentNavigationTarget } | null>(null);
  const [activeOverlay, setActiveOverlay] = useState<OverlaySpan | null>(null);
  const chapter = editor.view?.chapters.find(chapter => chapter.id === selected) ?? editor.view?.chapters[0];
  const pendingHere = chapter !== undefined && editor.input?.id === chapter.id;
  const currentText = pendingHere && editor.input ? editor.input.text : chapter?.text ?? "";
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
  const durablePaused = editor.recoveryPaused || editor.statusPaused;
  const sourceOverlays = overlays.view?.spans.filter(span => span.side === "source") ?? [];
  const translationOverlays = overlays.view?.spans.filter(span => span.side === "translation") ?? [];

  return (
    <section aria-label={t("editor.workspace")} className="flex min-h-0 flex-col gap-3">
      {editor.error && <p role="alert" className="text-destructive">{editor.error}</p>}
      {editor.busy && <p role="status">{t("editor.saving")}</p>}
      {editor.view && libraryPath && <div>
        <button type="button" disabled={editor.busy || !attached} onClick={() => void editor.inspectStatus()}>{t("editor.status.inspect")}</button>
        {editor.statusPaused && <p role="status">{t("editor.status.paused")}</p>}
        {editor.observedStatus && <section aria-label={t("editor.status.title")}>
          <p>{t("editor.status.explanation")}</p>
          <p>{t("editor.status.acknowledged")}: <code>{editor.view.revision}</code></p>
          <p>{t("editor.status.observed")}: <code>{editor.observedStatus.workspace.revision}</code></p>
          <code>{editor.observedStatus.workspace.checkpoint_id}</code>
          {editor.observedStatus.workspace.chapters.map(chapter => <pre key={chapter.id} className="whitespace-pre-wrap">{chapter.text}</pre>)}
          {(editor.observedStatus.recovery_required || editor.observedStatus.requires_resume) && <p>{t("editor.status.recoveryRequired")}</p>}
          <button type="button" disabled={editor.busy || !attached} onClick={() => void editor.confirmStatus()}>{t("editor.status.confirm")}</button>
        </section>}
      </div>}
      {editor.needsReconnect && <div role="status">
        <p>{t("editor.connection.required")}</p>
        <button type="button" disabled={editor.busy || editor.statusPaused || !attached} onClick={() => void editor.reconnect()}>{t("editor.connection.reconnect")}</button>
      </div>}
      {editor.view && libraryPath && <div>
        <button type="button" disabled={editor.busy || editor.needsReconnect || editor.statusPaused || !attached} onClick={() => void editor.inspectLive()}>{t("editor.live.inspect")}</button>
        {editor.recoveryPaused && <p role="status">{t("editor.live.paused")}</p>}
      </div>}
      <EditorialOpeningPrompt opening={editor.opening} busy={editor.busy || editor.needsReconnect || editor.statusPaused || !attached}
        ownedCheckpointId={editor.view?.checkpoint_id}
        recover={editor.view ? editor.recoverLive : editor.recover}
        resume={editor.view ? editor.resumeLive : editor.resume}
        inspect={editor.view ? editor.inspectLive : editor.inspect} />
      {libraryPath && <CompanionTextPanel bookPath={bookPath} libraryPath={libraryPath}
        active={active && attached}
        disabled={editor.busy || editor.needsReconnect || durablePaused || !attached} />}
      {libraryPath && <PublicationPanel bookPath={bookPath} libraryPath={libraryPath}
        active={active && attached}
        disabled={editor.busy || editor.needsReconnect || durablePaused || !attached}
        dirty={(editor.view?.dirty ?? false) || editor.pending}
        revision={editor.view?.revision ?? ""} />}
      {!editor.view && !editor.opening && editor.error && <button type="button" disabled={editor.busy} onClick={() => void editor.inspect()}>{t("editor.retryOpen")}</button>}
      {!editor.view && !editor.opening && !editor.busy && !editor.error && <p>{t("editor.chooseEdition")}</p>}
      {editor.view && chapter && <>
        <nav aria-label={t("editor.chapters")} className="flex flex-wrap gap-2">
          {editor.view.chapters.map((item, index) => (
            <button type="button" key={item.id} data-testid={`chapter-${item.id}`} aria-current={item.id === chapter.id ? "page" : undefined}
              disabled={editor.pending || editor.busy} onClick={() => setSelected(item.id)} className="rounded border px-3 py-1">
              {item.heading ?? t(`editor.kind.${item.kind}`, { number: index + 1 })}
            </button>
          ))}
        </nav>
        <div className="flex flex-wrap gap-3" role="status" aria-live="polite">
          <span data-testid="editor-saved">{t(chapter.saved && !pendingHere ? "editor.saved" : "editor.pending")}</span>
          <span data-testid="editor-accepted">{t(chapter.accepted && !pendingHere ? "editor.accepted" : "editor.notAccepted")}</span>
          {(chapter.edited_since_acceptance || (pendingHere && chapter.acceptances.length > 0)) && <span data-testid="editor-edited">{t("editor.edited")}</span>}
          {chapter.retained && <span data-testid="editor-retained">{t("editor.retained")}</span>}
          {chapter.retired && <span data-testid="editor-retired">{t("editor.retired")}</span>}
          {chapter.observed_source_differs && <span data-testid="editor-source-differs">{t("editor.sourceDiffers")}</span>}
          {editor.view.source_matches_at_last_refresh === false && <span data-testid="editor-source-stale">{t("editor.sourceStale")}</span>}
        </div>
        {overlays.error && <p role="alert" className="text-destructive">{overlays.error}</p>}
        {activeOverlay && (
          <div role="status" data-testid="overlay-activation" data-overlay-id={activeOverlay.id}
            data-overlay-kind={activeOverlay.kind} data-overlay-side={activeOverlay.side}
            data-snapshot-id={activeOverlay.snapshot_id}
            data-overlay-start={activeOverlay.start} data-overlay-end={activeOverlay.end}
            data-overlay-offset-unit="utf16"
            data-finding-id={activeOverlay.finding_id ?? undefined}
            data-knowledge-id={activeOverlay.knowledge_id ?? undefined}
            className="rounded border p-2">
            <p>{overlayLabel(activeOverlay, t)}</p>
            {activeOverlay.detail && <p>{activeOverlay.detail}</p>}
            {activeOverlay.suggested_text && <p>{t("editor.overlay.suggestion", { suggestion: activeOverlay.suggested_text })}</p>}
          </div>
        )}
        <div className="flex gap-3">
          <button type="button" disabled={editor.busy || editor.needsReconnect || durablePaused || !attached} onClick={() => void editor.write({ type: "save" })}>{t("editor.save")}</button>
          <button type="button" disabled={editor.busy || editor.needsReconnect || durablePaused || !attached} onClick={() => void editor.write({ type: "accept", chapter_id: chapter.id })}>{t("editor.accept")}</button>
          <button type="button" disabled={editor.busy || editor.needsReconnect || durablePaused || !attached} onClick={() => void editor.write({ type: "refresh" })}>{t("editor.refresh")}</button>
        </div>
        {editor.pending && <p>{t("editor.settleBeforeNavigation")}</p>}
        {editor.view.chapters.map(item => (
          <div key={item.id} hidden={item.id !== chapter.id} className={item.id === chapter.id ? "grid min-h-0 grid-cols-1 gap-4 lg:grid-cols-2" : "hidden"}>
            <MarkdownEditor documentKey={`${item.id}:${item.source}`} initialText={item.source} label={t("editor.source")} readOnly
              overlays={item.id === chapter.id ? sourceOverlays : []} overlaySide="source" onOverlayActivate={setActiveOverlay} />
            <MarkdownEditor documentKey={`${editor.view!.checkpoint_id}:${item.id}:${editor.loadedDocuments[item.id] ?? ""}`} initialText={editor.input?.id === item.id ? editor.input.text : item.text}
              label={t("editor.translation")} onChange={text => editor.change(item.id, text)}
              externalText={assessmentText?.chapterId === item.id ? assessmentText.text : undefined}
              target={assessmentTarget?.chapterId === item.id ? assessmentTarget.target : undefined}
              overlays={item.id === chapter.id ? translationOverlays : []} overlaySide="translation" onOverlayActivate={setActiveOverlay} />
          </div>
        ))}
        {editor.view.review && <EditorialResolution key={`${editor.view.review.id}:${editor.view.revision}`} workspace={editor.view}
          disabled={editor.busy || editor.pending || editor.needsReconnect || durablePaused || !attached} resolve={(revision, reviewId, chapters) => void editor.resolve(revision, reviewId, chapters)} />}
        {editor.view.review && <EditorialSourceAdoption key={`structure:${editor.view.review.id}:${editor.view.revision}`} workspace={editor.view}
          libraryPath={libraryPath}
          disabled={editor.busy || editor.pending || editor.needsReconnect || durablePaused || !attached} adopt={(revision, reviewId, assignments) => void editor.adopt(revision, reviewId, assignments)} />}
        {libraryPath && <TranslationSourceUpdatePanel bookPath={bookPath} libraryPath={libraryPath}
          workspace={editor.view} active={active}
          disabled={editor.busy || editor.pending || editor.needsReconnect || durablePaused || !attached}
          stopDisabled={editor.needsReconnect || durablePaused || !attached}
          onWorkspace={workspace => { editor.acceptAssessmentWrite(workspace, false); }}
          onNavigate={target => setAssessmentTarget({ chapterId: chapter.id, target })} />}
        <TranslationGenerationPanel bookPath={bookPath} libraryPath={libraryPath ?? ""} chapterId={chapter.id}
          heading={chapter.heading ?? t(`editor.kind.${chapter.kind}`)}
          disabled={editor.busy || editor.pending || editor.needsReconnect || durablePaused || !attached}
          stopDisabled={editor.needsReconnect || durablePaused || !attached} />
        {libraryPath && <TranslationAssessmentPanel bookPath={bookPath} libraryPath={libraryPath}
          chapterId={chapter.id} currentText={currentText} revision={editor.view.revision}
          disabled={editor.busy || editor.pending || editor.needsReconnect || durablePaused || !attached}
          onNavigate={target => setAssessmentTarget({ chapterId: chapter.id, target })}
          onWorkspace={(workspace, refused) => {
            const adoptText = editor.acceptAssessmentWrite(workspace, refused);
            const saved = workspace.chapters.find(item => item.id === chapter.id);
            if (adoptText && saved) setAssessmentText({ chapterId: chapter.id, text: saved.text });
          }} />}
        {libraryPath && <TranslationKnowledgePanel bookPath={bookPath} libraryPath={libraryPath}
          chapterId={chapter.id}
          acceptanceId={chapter.acceptances[chapter.acceptances.length - 1]?.id ?? null}
          active={active} attached={attached && !editor.needsReconnect && !durablePaused}
          onChanged={() => void overlays.reload()} />}
      </>}
    </section>
  );
}
