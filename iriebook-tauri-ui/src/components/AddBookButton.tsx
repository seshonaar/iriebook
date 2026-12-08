import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  commands,
  type AddBookError,
  type AddBookResult,
  type GoogleDocInfo,
} from "../bindings";
import { Button } from "./ui/button";
import { ConfirmDialog } from "./ConfirmDialog";
import { GoogleAuthDialog } from "./GoogleAuthDialog";
import { GoogleDocPickerDialog } from "./GoogleDocPickerDialog";
import { useGoogleAuthGate } from "../hooks/useGoogleAuthGate";
import { useBuildReport } from "../contexts/BuildReportContext";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "./ui/dropdown-menu";
import { ChevronDown, Cloud, FilePlus } from "lucide-react";
import { toast } from "sonner";

interface AddBookButtonProps {
  workspaceRoot: string | null;
  onBookAdded: (result: AddBookResult) => void;
}

function isEpubFile(filename: string): boolean {
  return filename.toLowerCase().endsWith(".epub");
}

export function AddBookButton({
  workspaceRoot,
  onBookAdded,
}: AddBookButtonProps) {
  const { t } = useTranslation();
  const [isAdding, setIsAdding] = useState(false);
  const [showDuplicateDialog, setShowDuplicateDialog] = useState(false);
  const [showGoogleDocDialog, setShowGoogleDocDialog] = useState(false);
  const [pendingFile, setPendingFile] = useState<string | null>(null);
  const [duplicateName, setDuplicateName] = useState<string>("");
  const auth = useGoogleAuthGate();
  const { showBuildReport } = useBuildReport();

  const importErrorMessage = (error: AddBookError) =>
    t(`books.import.errors.${error.code}`, {
      defaultValue: error.message,
    });

  const handleAddLocalBook = async () => {
    if (!workspaceRoot) {
      console.error("No workspace root selected");
      return;
    }

    setIsAdding(true);

    try {
      const selectResult = await commands.selectFile(
        t("books.list.selectSourceFile"),
        [[t("books.list.sourceFileFilter"), ["md", "MD", "epub", "EPUB"]]]
      );
      if (selectResult.status === "error") {
        throw new Error(selectResult.error);
      }
      const selectedFile = selectResult.data;

      if (!selectedFile) {
        setIsAdding(false);
        return; // User cancelled
      }

      const filename = selectedFile.split(/[/\\]/).pop() || "";

      // EPUB duplicate protection is authoritative in the core importer. The
      // Markdown replace dialog does not apply to EPUB sources.
      if (isEpubFile(filename)) {
        await addBookImpl(selectedFile);
        return;
      }

      const duplicateResult = await commands.checkDuplicate(
        workspaceRoot,
        filename
      );
      if (duplicateResult.status === "error") {
        throw new Error(duplicateResult.error);
      }
      const duplicate = duplicateResult.data;

      if (duplicate) {
        setDuplicateName(duplicate);
        setPendingFile(selectedFile);
        setShowDuplicateDialog(true);
        setIsAdding(false);
      } else {
        await addBookImpl(selectedFile);
      }
    } catch (error) {
      toast.error(t("books.import.failed"), {
        description: String(error),
      });
      setIsAdding(false);
    }
  };

  const handleAddGoogleDoc = async (doc: GoogleDocInfo) => {
    if (!workspaceRoot) return;

    setIsAdding(true);
    try {
      const result = await commands.googleAddBookFromDoc(
        workspaceRoot,
        doc.id,
        doc.name
      );
      if (result.status === "error") {
        throw new Error(result.error);
      }

      onBookAdded(result.data);
      const buildReport = result.data.build_report;
      if (buildReport && buildReport.outcome.status !== "built") {
        showBuildReport(buildReport);
      }
      setShowGoogleDocDialog(false);
    } catch (error) {
      console.error("Failed to add book from Google Docs:", error);
      throw error;
    } finally {
      setIsAdding(false);
    }
  };

  const addBookImpl = async (sourcePath: string) => {
    if (!workspaceRoot) return;

    setIsAdding(true);

    try {
      const result = await commands.addBook(workspaceRoot, sourcePath);
      if (result.status === "error") {
        toast.error(t("books.import.failed"), {
          description: importErrorMessage(result.error),
        });
        return;
      }

      onBookAdded(result.data);

      const summary = result.data.import_summary;
      if (summary) {
        const warningHint =
          summary.warnings.length > 0 || summary.dropped_pages.length > 0;
        toast.success(
          t("books.import.success", {
            chapters: summary.chapter_count,
            images: summary.image_count,
          }),
          warningHint
            ? { description: t("books.import.completedWithWarnings") }
            : undefined
        );
      }
    } catch (error) {
      toast.error(t("books.import.failed"), {
        description: String(error),
      });
    } finally {
      setIsAdding(false);
    }
  };

  const handleConfirmDuplicate = async () => {
    if (pendingFile) {
      await addBookImpl(pendingFile);
      setPendingFile(null);
      setDuplicateName("");
    }
  };

  const handleCancelDuplicate = () => {
    setPendingFile(null);
    setDuplicateName("");
  };

  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button disabled={!workspaceRoot || isAdding}>
            {isAdding ? t('common.status.saving') : t('books.list.addBookFrom')}
            <ChevronDown className="ml-2 h-4 w-4" />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuItem
            onClick={() => auth.ensureAuthenticated(() => setShowGoogleDocDialog(true))}
          >
            <Cloud className="mr-2 h-4 w-4 text-blue-500" />
            <span>{t('books.list.addFromGoogleDocs')}</span>
          </DropdownMenuItem>
          <DropdownMenuItem onClick={handleAddLocalBook}>
            <FilePlus className="mr-2 h-4 w-4 text-emerald-500" />
            <span>{t('books.list.addFromLocalFile')}</span>
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>

      {showGoogleDocDialog && (
        <GoogleDocPickerDialog
          title={t("google.dialog.addTitle")}
          description={t("google.dialog.addDescription")}
          actionLabel={t("google.dialog.actions.add")}
          loadingActionLabel={t("google.sync.actions.syncing")}
          onClose={() => setShowGoogleDocDialog(false)}
          onSelect={handleAddGoogleDoc}
        />
      )}

      <GoogleAuthDialog
        open={auth.showAuthFlow}
        isAuthenticating={auth.isAuthenticating}
        authError={auth.authError}
        onCancel={auth.cancelAuthFlow}
      />

      <ConfirmDialog
        open={showDuplicateDialog}
        onOpenChange={setShowDuplicateDialog}
        title={t('books.duplicate.title')}
        description={t('books.duplicate.description', { bookName: duplicateName })}
        onConfirm={handleConfirmDuplicate}
        onCancel={handleCancelDuplicate}
        confirmText={t('books.duplicate.replace')}
        cancelText={t('common.actions.cancel')}
        variant="default"
      />
    </>
  );
}
