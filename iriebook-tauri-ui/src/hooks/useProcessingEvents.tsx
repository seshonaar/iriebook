import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { events, commands } from "../bindings";
import { useAppContext } from "../contexts/AppContext";
import { useBuildReport } from "../contexts/BuildReportContext";
import { useCoverImage } from "./useCoverImage";
import {
  addLogEntry,
  setProcessingProgress,
  setProcessing,
  setProcessingMode,
  clearProcessingProgress,
  setBooks,
  setCoverStatus,
  clearCoverStatus,
} from "../contexts/actions";

/**
 * Hook to listen for processing events from the Tauri backend
 * Updates state in real-time as books are processed
 */
export function useProcessingEvents() {
  const { t } = useTranslation();
  const { state, dispatch } = useAppContext();
  const { showBuildReport } = useBuildReport();
  const { clearCache } = useCoverImage();

  // Use refs to access latest state inside event listeners without re-subscribing
  const folderRef = useRef(state.selectedFolder);

  useEffect(() => {
    folderRef.current = state.selectedFolder;
  }, [state.selectedFolder]);

  useEffect(() => {
    // Set up git progress listener
    const unlistenGitPromise = events.gitOperationProgressEvent.listen((event) => {
      dispatch(addLogEntry({
        message: event.payload,
        type: "info",
      }));
    });

    // Set up Google Docs progress listener
    const unlistenGoogleDocsPromise = events.googleDocsProgressEvent.listen((event) => {
      dispatch(addLogEntry({
        message: event.payload,
        type: "info",
      }));
    });

    // Set up processing event listener
    const unlistenPromise = events.processingUpdateEvent.listen((event) => {
      const payload = event.payload;

      if (payload.type === "started") {
        // Add log entry for started
        dispatch(addLogEntry({
          message: t('log.processing.bookStarted', { bookName: payload.book_name }),
          type: "info",
        }));
        dispatch(setProcessingProgress({
          currentBookIndex: payload.book_index,
          currentBookName: payload.book_name,
        }));
      } else if (payload.type === "completed") {
        const report = payload.report;
        const built = report.outcome.status === "built";
        // Add log entry for completed
        dispatch(addLogEntry({
          message: built ? `✓ ${report.message}` : `✗ ${report.message}`,
          type: built ? "success" : "error",
          outputPath: report.output_path || undefined,
        }));
        // A blocked or failed build opens the honest result instead of only the log.
        if (!built) showBuildReport(report);
      } else if (payload.type === "all_done") {
        dispatch(setProcessing(false));
        dispatch(setProcessingMode(null));
        dispatch(clearProcessingProgress());
        const failed = payload.failed_books ?? 0;
        dispatch(addLogEntry({
          message: failed > 0
            ? "\n" + t('log.processing.allDoneWithFailures', {
                failed,
                total: payload.total_books ?? 0,
              })
            : "\n" + t('log.processing.allDone'),
          type: failed > 0 ? "error" : "success",
        }));
      }
    });

    // Set up update progress listener
    const unlistenUpdatePromise = events.updateProgressEvent.listen((event) => {
      const payload = event.payload;
      let message = "";
      let type: "info" | "success" | "error" = "info";

      switch (payload.type) {
        case "Checking":
          message = t('log.update.checking');
          break;
        case "NoUpdate":
          message = t('log.update.noUpdate');
          type = "success";
          break;
        case "UpdateAvailable":
          message = t('log.update.available', { version: payload.version });
          break;
        case "Downloading":
          message = t('log.update.downloading', { percent: payload.percent });
          break;
        case "Installing":
          message = t('log.update.installing');
          break;
        case "Done":
          message = t('log.update.done');
          type = "success";
          break;
        case "Error":
          message = t('log.update.error', { message: payload.message });
          type = "error";
          break;
      }

      dispatch(addLogEntry({ message, type }));
    });

    // Set up book list changed listener
    const unlistenBookListPromise = events.bookListChangedEvent.listen(async () => {
      // Clear cover cache to force reload with updated images
      clearCache();
      dispatch(clearCoverStatus());

      const currentFolder = folderRef.current;

      if (currentFolder) {
        try {
          const result = await commands.scanBooks(currentFolder);
          if (result.status === "ok") {
            dispatch(setBooks(result.data));
          }
        } catch (err) {
          console.error("Failed to rescan books:", err);
        }
      }
    });

    // Set up cover reload event listener
    const unlistenCoverReloadPromise = events.coverReloadEvent.listen(async (event) => {
      const { book_path: bookPath } = event.payload;

      // Load the cover and dispatch the result to context
      const result = await commands.loadCoverImage(bookPath);
      if (result.status === "ok") {
        dispatch(setCoverStatus(bookPath, result.data));
      } else {
        // Dispatch error status
        dispatch(setCoverStatus(bookPath, { type: "error", message: result.error }));
      }
    });

    // Cleanup on unmount
    return () => {
      unlistenGitPromise.then((unlisten) => unlisten());
      unlistenGoogleDocsPromise.then((unlisten) => unlisten());
      unlistenPromise.then((unlisten) => unlisten());
      unlistenBookListPromise.then((unlisten) => unlisten());
      unlistenUpdatePromise.then((unlisten) => unlisten());
      unlistenCoverReloadPromise.then((unlisten) => unlisten());
    };
  }, [dispatch, t, clearCache, showBuildReport]);
}
