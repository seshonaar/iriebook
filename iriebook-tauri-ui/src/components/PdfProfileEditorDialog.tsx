import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Loader2, RotateCcw } from "lucide-react";
import {
  commands,
  type PdfProfileDocument,
  type PdfProfileState,
} from "../bindings";
import { documentsEqual } from "../pdfProfileForm";
import { PdfProfileEditor } from "./PdfProfileEditor";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "./ui/dialog";

interface PdfProfileEditorDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  bookPath: string;
  profile: PdfProfileState | null;
  bookTitle?: string;
  bookAuthor?: string;
  onSaved?: () => void;
}

/**
 * The per-book PDF profile editor. The tab shows a summary; this dialog owns the
 * editable draft, and its Save is the one deliberate write to `profile.json`.
 */
export function PdfProfileEditorDialog({
  open,
  onOpenChange,
  bookPath,
  profile,
  bookTitle,
  bookAuthor,
  onSaved,
}: PdfProfileEditorDialogProps) {
  const { t } = useTranslation();
  const [initial, setInitial] = useState<PdfProfileDocument | null>(null);
  const [draft, setDraft] = useState<PdfProfileDocument | null>(null);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [problems, setProblems] = useState<string[]>([]);

  const activeProfile = profile?.active_profile;

  useEffect(() => {
    if (!open) {
      return;
    }
    let cancelled = false;
    setLoading(true);
    setProblems([]);
    setLoadError(null);

    const load = async () => {
      try {
        const result = await commands.getBookPdfProfileDocument(bookPath);
        if (cancelled) {
          return;
        }
        if (result.status === "ok") {
          setInitial(result.data);
          setDraft(result.data);
        } else {
          setLoadError(result.error);
        }
      } catch (error) {
        if (!cancelled) {
          setLoadError(String(error));
        }
      } finally {
        if (!cancelled) {
          setLoading(false);
        }
      }
    };

    load();

    return () => {
      cancelled = true;
    };
  }, [open, bookPath, activeProfile]);

  const dirty = !documentsEqual(draft, initial);

  const save = useCallback(async () => {
    if (!draft || !dirty || saving) {
      return;
    }
    setSaving(true);
    setProblems([]);
    try {
      const result = await commands.saveBookPdfProfileDocument(bookPath, draft);
      if (result.status === "error") {
        setProblems(result.error.split("\n").filter(Boolean));
        return;
      }
      setInitial(draft);
      toast.success(t("pdfProfile.editor.saved"));
      onSaved?.();
      onOpenChange(false);
    } catch (error) {
      setProblems([String(error)]);
    } finally {
      setSaving(false);
    }
  }, [bookPath, dirty, draft, onOpenChange, onSaved, saving, t]);

  useEffect(() => {
    if (!open || !dirty) {
      return;
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "s") {
        event.preventDefault();
        void save();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [dirty, open, save]);

  const resetToDefaults = async () => {
    setProblems([]);
    try {
      const defaults = await commands.getBookPdfProfileDefaults();
      setDraft(defaults);
    } catch (error) {
      setProblems([String(error)]);
    }
  };

  const handleOpenChange = (next: boolean) => {
    if (next) {
      onOpenChange(true);
      return;
    }
    // A backdrop click or the shell's X must not throw away a draft; the footer
    // offers an explicit Cancel.
    if (!dirty && !saving) {
      onOpenChange(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={handleOpenChange}>
      <DialogContent className="flex max-h-[90vh] max-w-5xl flex-col gap-0 overflow-hidden p-0">
        <DialogHeader className="shrink-0 border-b border-border/70 px-6 pb-4 pt-6">
          <div className="flex flex-wrap items-center gap-2 pr-8">
            <DialogTitle>{t("pdfProfile.editor.title")}</DialogTitle>
            {profile && (
              <Badge variant="secondary" className="font-normal">
                {profile.active_label}
              </Badge>
            )}
            {dirty && (
              <Badge variant="outline" className="font-normal" data-testid="pdf-profile-unsaved">
                {t("pdfProfile.editor.unsaved")}
              </Badge>
            )}
          </div>
          <DialogDescription>
            {t("pdfProfile.editor.description", {
              label: profile?.active_label ?? "",
            })}
          </DialogDescription>
        </DialogHeader>

        <div
          className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-6 py-4"
          data-testid="pdf-profile-editor-body"
        >
          {loading && (
            <div className="flex items-center gap-2 py-10 text-sm text-muted-foreground">
              <Loader2 className="h-4 w-4 animate-spin" />
              {t("pdfProfile.editor.loading")}
            </div>
          )}

          {!loading && loadError && (
            <div
              role="alert"
              className="rounded-lg border border-destructive/50 bg-destructive/10 p-3 text-sm"
            >
              <p className="font-medium">{t("pdfProfile.editor.loadFailed")}</p>
              <p className="mt-1 text-xs text-muted-foreground">{loadError}</p>
            </div>
          )}

          {!loading && !loadError && draft && (
            <PdfProfileEditor
              document={draft}
              onChange={setDraft}
              bookAuthor={bookAuthor}
              bookTitle={bookTitle}
            />
          )}
        </div>

        <div className="shrink-0 space-y-3 border-t border-border/70 px-6 py-4">
          {problems.length > 0 && (
            <div
              role="alert"
              className="max-h-32 overflow-y-auto rounded-lg border border-destructive/50 bg-destructive/10 p-3 text-sm"
              data-testid="pdf-profile-problems"
            >
              <p className="font-medium">{t("pdfProfile.editor.problemsTitle")}</p>
              <ul className="mt-1 list-disc space-y-0.5 pl-5 text-xs text-muted-foreground">
                {problems.map((problem) => (
                  <li key={problem}>{problem}</li>
                ))}
              </ul>
            </div>
          )}

          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap gap-2">
              <Button
                type="button"
                variant="ghost"
                size="sm"
                onClick={resetToDefaults}
                disabled={loading || saving || !draft}
                data-testid="pdf-profile-reset"
              >
                <RotateCcw className="mr-1.5 h-4 w-4" />
                {t("pdfProfile.editor.reset")}
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="sm"
                onClick={() => initial && setDraft(initial)}
                disabled={!dirty || saving}
                data-testid="pdf-profile-discard"
              >
                {t("pdfProfile.editor.discard")}
              </Button>
            </div>
            <div className="flex gap-2">
              <Button
                type="button"
                variant="outline"
                onClick={() => onOpenChange(false)}
                disabled={saving}
                data-testid="pdf-profile-cancel"
              >
                {t("common.actions.cancel")}
              </Button>
              <Button
                type="button"
                onClick={() => void save()}
                disabled={!dirty || saving || loading || !draft}
                data-testid="pdf-profile-save"
              >
                {saving ? t("pdfProfile.editor.saving") : t("pdfProfile.editor.save")}
              </Button>
            </div>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
