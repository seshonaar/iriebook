import { useEffect, useImperativeHandle, useState, type Ref } from "react";
import { X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { commands, type EditorWorkspace, type StructureValidationIssueView } from "../../bindings";
import { Button } from "../ui/button";
import type { MarkdownTarget } from "./markdownNavigation";

export interface StructureValidationChapter {
  id: string;
  label: string;
  /** The saved text only. Pending editor input must never be validated here. */
  savedText: string;
}

export interface StructureValidationActions {
  validate: () => void;
}

/**
 * Book-level validation over saved chapters. The command owns the rules and ranges; this
 * component only starts the check, renders its issues, and asks the editor to navigate.
 */
export function StructureValidationPanel({
  ref,
  open,
  onClose,
  bookPath,
  editionId,
  chapters,
  targetLanguage,
  revision,
  pending,
  disabled,
  onNavigate,
  onWorkspace,
}: {
  ref?: Ref<StructureValidationActions>;
  open: boolean;
  onClose: () => void;
  bookPath: string;
  editionId: string;
  chapters: StructureValidationChapter[];
  targetLanguage: string | null;
  revision: string;
  pending: boolean;
  disabled: boolean;
  onNavigate: (chapterId: string, target: MarkdownTarget) => void;
  onWorkspace: (workspace: EditorWorkspace, chapterId: string, refused: boolean) => void;
}) {
  const { t } = useTranslation();
  const [issues, setIssues] = useState<StructureValidationIssueView[] | null>(null);
  const [current, setCurrent] = useState(0);
  const [checkedRevision, setCheckedRevision] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [applyBusy, setApplyBusy] = useState(false);
  const [applyState, setApplyState] = useState<string | null>(null);
  const [applyError, setApplyError] = useState<string | null>(null);

  // The result describes one saved revision. A later save invalidates the ranges rather than
  // silently moving them to different text.
  useEffect(() => {
    if (checkedRevision === null || checkedRevision === revision) return;
    setIssues(null);
    setCurrent(0);
    setCheckedRevision(null);
    setError(null);
    setApplyState(null);
    setApplyError(null);
  }, [revision, checkedRevision]);

  useEffect(() => {
    if (!pending || issues === null) return;
    setIssues(null);
    setCurrent(0);
    setCheckedRevision(null);
    setApplyState(null);
    setApplyError(null);
  }, [pending, issues]);

  const chapterLabel = (id: string) =>
    chapters.find(chapter => chapter.id === id)?.label ?? id;

  const goTo = (issue: StructureValidationIssueView) => {
    setApplyState(null);
    setApplyError(null);
    onNavigate(issue.chapter, {
      from: issue.start,
      to: issue.end,
      label: `${t(`translation.structureValidation.kind.${issue.kind}`)} · ${t("translation.structureValidation.line", { line: issue.line })}`,
    });
  };

  const validate = async () => {
    setBusy(true);
    setError(null);
    setApplyState(null);
    setApplyError(null);
    const result = await commands.translationStructureValidation(
      chapters.map(chapter => ({ id: chapter.id, text: chapter.savedText })),
      targetLanguage,
    );
    setBusy(false);
    if (result.status === "error") {
      setError(result.error);
      setIssues(null);
      return;
    }
    const next = result.data.issues;
    setIssues(next);
    setCurrent(0);
    setCheckedRevision(revision);
    if (next.length > 0) goTo(next[0]);
  };

  useImperativeHandle(ref, () => ({
    validate: () => {
      if (!disabled && !busy && !pending) void validate();
    },
  }), [busy, disabled, pending, validate]);

  const step = (delta: number) => {
    if (!issues || issues.length === 0) return;
    const next = (current + delta + issues.length) % issues.length;
    setCurrent(next);
    goTo(issues[next]);
  };

  const issue = issues && issues.length > 0 ? issues[current] : null;

  const applyCorrection = async () => {
    const correction = issue?.correction;
    const chapter = issue && chapters.find(item => item.id === issue.chapter);
    if (!issue || !correction || !chapter) return;
    setApplyBusy(true);
    setApplyError(null);
    setApplyState(null);
    const result = await commands.translationStructureCorrectionApply(bookPath, {
      edition_id: editionId,
      expected_revision: revision,
      chapter: issue.chapter,
      expected_text: chapter.savedText,
      start: correction.start,
      end: correction.end,
      text: correction.text,
    });
    setApplyBusy(false);
    if (result.status === "error") {
      setApplyError(result.error);
      return;
    }
    setApplyState(result.data.state);
    if (result.data.workspace) {
      onWorkspace(result.data.workspace, issue.chapter, result.data.state === "refused");
    }
  };

  return (
    <section role="dialog" aria-modal="false" aria-hidden={!open}
      aria-label={t("translation.structureValidation.title")} data-testid="structure-validation"
      style={{ display: open ? "flex" : "none" }}
      className="fixed right-3 top-20 z-50 w-[min(34rem,calc(100vw-1.5rem))] max-h-[70dvh] flex-col gap-2 overflow-auto rounded-lg border bg-card p-3 shadow-xl">
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div className="min-w-0">
          <h2 className="text-sm font-semibold">{t("translation.structureValidation.title")}</h2>
          <p className="text-xs text-muted-foreground">{t("translation.structureValidation.description")}</p>
        </div>
        <div className="flex items-center gap-1">
          <Button type="button" size="sm" disabled={disabled || busy || pending} onClick={() => void validate()}>
            {t(busy
              ? "translation.structureValidation.running"
              : issues !== null
                ? "translation.structureValidation.rerun"
                : "translation.structureValidation.run")}
          </Button>
          <Button type="button" variant="ghost" size="icon" className="h-8 w-8"
            aria-label={t("translation.structureValidation.close")} title={t("translation.structureValidation.close")}
            onClick={onClose}>
            <X aria-hidden="true" />
          </Button>
        </div>
      </div>

      {pending && (
        <p role="status" className="mt-2 text-sm text-muted-foreground">
          {t("translation.structureValidation.pending")}
        </p>
      )}
      {error && <p role="alert" className="mt-2 text-sm text-destructive">{error}</p>}

      {issues !== null && (
        <div className="mt-2 border-t pt-2" aria-live="polite">
          {issues.length === 0 ? (
            <p role="status" className="text-sm text-muted-foreground">
              {t("translation.structureValidation.clean")}
            </p>
          ) : issue && (
            <div className="flex flex-col gap-2">
              <div role="status" className="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm">
                <span className="font-medium">
                  {t("translation.structureValidation.count", { count: issues.length })}
                </span>
                <span>{t("translation.structureValidation.position", {
                  current: current + 1,
                  total: issues.length,
                })}</span>
                <span className="text-muted-foreground">{chapterLabel(issue.chapter)}</span>
                <span className="text-muted-foreground">
                  {t("translation.structureValidation.line", { line: issue.line })}
                </span>
              </div>
              <p className="text-sm"><strong>{t(`translation.structureValidation.kind.${issue.kind}`)}</strong></p>
              <p className="break-words text-sm text-muted-foreground">
                <code>{issue.mark}</code> {issue.context}
              </p>
              {issue.correction && (
                <div data-testid="structure-correction" className="rounded border p-2">
                  <p className="text-sm font-medium">{t("translation.structureValidation.suggested")}</p>
                  <p className="text-sm text-muted-foreground">
                    {t(`translation.structureValidation.correction.${issue.correction.kind}`, {
                      mark: issue.correction.text,
                    })}
                  </p>
                  <Button type="button" size="sm" className="mt-2"
                    disabled={disabled || busy || applyBusy || pending}
                    onClick={() => void applyCorrection()}>
                    {t(applyBusy
                      ? "translation.structureValidation.applying"
                      : "translation.structureValidation.apply")}
                  </Button>
                  {applyState && (
                    <p role="status" data-testid="structure-apply-state" data-apply-state={applyState} className="mt-2 text-sm">
                      {t(`translation.structureValidation.applyState.${applyState}`)}
                    </p>
                  )}
                  {applyError && <p role="alert" className="mt-2 text-sm text-destructive">{applyError}</p>}
                </div>
              )}
              <div className="flex flex-wrap gap-2">
                <Button type="button" size="sm" variant="outline" disabled={busy}
                  onClick={() => step(-1)}>
                  {t("translation.structureValidation.previous")}
                </Button>
                <Button type="button" size="sm" variant="outline" disabled={busy}
                  onClick={() => step(1)}>
                  {t("translation.structureValidation.next")}
                </Button>
              </div>
            </div>
          )}
        </div>
      )}
    </section>
  );
}
