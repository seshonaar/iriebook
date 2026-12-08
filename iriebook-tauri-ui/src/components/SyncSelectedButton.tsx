import { useState, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { commands, events, type BookInfo, type GoogleDocsBatchSyncEvent } from "../bindings";
import { Button } from "./ui/button";
import { RefreshCw, Loader2 } from "lucide-react";
import { toast } from "sonner";
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "./ui/tooltip";
import { useActionTarget } from "../hooks/useActionTarget";
import { useGoogleAuthGate } from "../hooks/useGoogleAuthGate";
import { useBuildReport } from "../contexts/BuildReportContext";
import { LinkGoogleDocDialog } from "./LinkGoogleDocDialog";
import { GoogleAuthDialog } from "./GoogleAuthDialog";

interface SyncSelectedButtonProps {
  books: BookInfo[];
  onBookUpdated: () => void;
}

export function SyncSelectedButton({ onBookUpdated }: SyncSelectedButtonProps) {
  const { t } = useTranslation();
  const [isSyncing, setIsSyncing] = useState(false);
  const [showLinkDialog, setShowLinkDialog] = useState(false);
  const [linkTarget, setLinkTarget] = useState<BookInfo | null>(null);
  const auth = useGoogleAuthGate();
  const { showBuildReport } = useBuildReport();

  // Filter to books that have Google Docs linked
  const {
    targetBooks: linkedBooks,
    isCurrentBookMode,
    viewedBook,
  } = useActionTarget((book) => book.google_docs_sync_info != null);

  const syncSingleBook = async (book: BookInfo) => {
    setIsSyncing(true);
    try {
      const result = await commands.googleSyncDoc(book.path);
      if (result.status === "error") {
        toast.error(t("google.sync.messages.downloadFailed"), {
          description: result.error,
        });
        return;
      }
      const report = result.data;
      if (report.outcome.status === "built") {
        toast.success(
          t("google.sync.messages.syncSuccessDesc", { name: report.book_name })
        );
      } else {
        showBuildReport({ ...report, book_name: book.display_name });
      }
      onBookUpdated();
    } catch (err) {
      toast.error(t("google.sync.messages.downloadFailed"), {
        description: String(err),
      });
    } finally {
      setIsSyncing(false);
    }
  };

  const performBatchSync = async () => {
    setIsSyncing(true);

    try {
      const result = await commands.googleSyncSelected(linkedBooks);
      if (result.status === "error") {
        toast.error(t("google.sync.messages.syncStartFailed"), {
          description: result.error,
        });
        setIsSyncing(false);
      }
      // UI updates will come from events
    } catch (err) {
      toast.error(t("google.sync.messages.syncStartFailed"), {
        description: String(err),
      });
      setIsSyncing(false);
    }
  };

  const handleSyncSelected = () => {
    // Current-book mode: if the viewed book isn't linked, treat this as a
    // link action (authenticate, then open the link dialog).
    if (isCurrentBookMode) {
      if (!viewedBook) {
        return;
      }

      const isLinked = viewedBook.google_docs_sync_info != null;
      if (!isLinked) {
        setLinkTarget(viewedBook);
        auth.ensureAuthenticated(() => setShowLinkDialog(true));
        return;
      }
    }

    if (linkedBooks.length === 0) return;

    // Auth gate: an expired token (e.g. after a system change) surfaces the
    // re-auth wizard instead of failing the batch sync silently.
    auth.ensureAuthenticated(performBatchSync);
  };

  // The subscription must outlive a parent re-render. Build reports update a context
  // that re-renders this tree, so callbacks are kept in a ref and the listener is
  // registered once; otherwise the next completed event can land in the resubscribe gap.
  const batchHandler = useRef<(payload: GoogleDocsBatchSyncEvent) => void>(() => {});

  useEffect(() => {
    batchHandler.current = (payload) => {
      switch (payload.type) {
        case "started":
          // Track that sync started (no toast needed)
          break;

        case "progress":
          // Optional: could show progress updates
          break;

        case "completed":
          if (payload.outcome.status === "download_failed") {
            toast.error(t("google.sync.messages.downloadFailed"), {
              description: `${payload.book_name}: ${payload.outcome.message}`,
            });
          } else if (payload.outcome.report.outcome.status === "built") {
            toast.success(
              t("google.sync.messages.syncSuccessDesc", {
                name: payload.book_name,
              })
            );
          } else {
            // The manuscript arrived; the build needs attention. Show the findings.
            showBuildReport(payload.outcome.report);
          }
          break;

        case "all_done":
          setIsSyncing(false);

          if (payload.built_count > 0) {
            toast.success(
              t("google.sync.messages.bulkSyncSuccess", {
                count: payload.built_count,
              })
            );
          }

          if (payload.built_count + payload.not_built_count > 0) {
            onBookUpdated(); // Refresh book list
          }

          if (payload.not_built_count > 0) {
            toast.warning(
              t("google.sync.messages.bulkSyncNotBuilt", {
                count: payload.not_built_count,
              })
            );
          }

          if (payload.download_failed_count > 0) {
            toast.error(
              t("google.sync.messages.bulkSyncDownloadFailed", {
                count: payload.download_failed_count,
              })
            );
          }
          break;
      }
    };
  }, [t, onBookUpdated, showBuildReport]);

  useEffect(() => {
    const unlisten = events.googleDocsBatchSyncUpdateEvent.listen((event) => {
      batchHandler.current(event.payload);
    });

    return () => {
      unlisten.then((f) => f());
    };
  }, []);

  const isDisabled =
    isSyncing ||
    (!isCurrentBookMode && linkedBooks.length === 0) ||
    (isCurrentBookMode && !viewedBook);

  return (
    <>
      <TooltipProvider>
        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="outline"
              size="lg"
              onClick={handleSyncSelected}
              disabled={isDisabled}
              className="min-w-max"
              data-testid="sync-selected-button"
            >
              {isSyncing ? (
                <Loader2 className="animate-spin" />
              ) : (
                <RefreshCw />
              )}
              <span className="translate-y-px">{t("google.sync.button.syncSelected")}</span>
            </Button>
          </TooltipTrigger>
          <TooltipContent>
            <p>{t("google.sync.tooltips.syncSelected", { count: linkedBooks.length })}</p>
          </TooltipContent>
        </Tooltip>
      </TooltipProvider>

      {showLinkDialog && linkTarget && (
        <LinkGoogleDocDialog
          book={linkTarget}
          onClose={() => {
            setShowLinkDialog(false);
            setLinkTarget(null);
          }}
          onLinked={async () => {
            setShowLinkDialog(false);
            if (linkTarget) {
              await syncSingleBook(linkTarget);
            }
            setLinkTarget(null);
          }}
        />
      )}

      <GoogleAuthDialog
        open={auth.showAuthFlow}
        isAuthenticating={auth.isAuthenticating}
        authError={auth.authError}
        onCancel={auth.cancelAuthFlow}
      />
    </>
  );
}
