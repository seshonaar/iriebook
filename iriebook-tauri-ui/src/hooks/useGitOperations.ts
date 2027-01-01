import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands, type GitRebaseConflict, type GitWorkspaceMode } from "../bindings";
import { getLatestEditorial, saveEditorialGit } from "../editorialGitTransport";
import { emitCatSignal } from "../cat/catEvents";
import { useAppContext } from "../contexts/AppContext";
import {
  setGitSyncStatus,
  gitOperationStarted,
  gitOperationCompleted,
} from "../contexts/actions";

export function useGitOperations() {
  const { t } = useTranslation();
  const { state, dispatch } = useAppContext();

  const [commitMessage, setCommitMessage] = useState("");
  const [showCommitDialog, setShowCommitDialog] = useState(false);
  const [syncStatusMessage, setSyncStatusMessage] = useState<string | null>(null);
  const [conflict, setConflict] = useState<GitRebaseConflict | null>(null);
  const [workspaceMode, setWorkspaceMode] = useState<GitWorkspaceMode>("LocalRevision");

  const refreshWorkspaceMode = async () => {
    if (!state.selectedFolder) return;

    try {
      const result = await commands.gitGetWorkspaceMode(state.selectedFolder);
      if (result.status === "ok") {
        setWorkspaceMode(result.data);
      }
    } catch (err) {
      console.error("Failed to load workspace mode:", err);
    }
  };

  useEffect(() => {
    refreshWorkspaceMode();
  }, [state.selectedFolder, state.gitAuthStatus]);

  const refreshStatus = async () => {
    if (!state.selectedFolder) return;

    try {
      const initResult = await commands.gitCheckInitialized(state.selectedFolder);
      if (initResult.status === "error") throw new Error(initResult.error);

      if (!initResult.data) {
        dispatch(setGitSyncStatus({ status: "Uninitialized" }));
        return;
      }

      const statusResult = await commands.gitGetStatus(state.selectedFolder);
      if (statusResult.status === "ok") {
        dispatch(setGitSyncStatus(statusResult.data));
      }
    } catch (err) {
      console.error("Failed to check repository status:", err);
    }
  };

  const presentConflict = async (nextConflict: GitRebaseConflict) => {
    setSyncStatusMessage(null);
    setConflict(nextConflict);
    dispatch(gitOperationCompleted({ success: false, message: t("git.conflict.title") }));
    await refreshStatus();
    await refreshWorkspaceMode();
    emitCatSignal({ type: "concern" });
  };

  const handleSave = async () => {
    if (!state.selectedFolder || !commitMessage.trim()) return;

    dispatch(gitOperationStarted());
    setSyncStatusMessage(null);
    setConflict(null);

    try {
      const outcome = await saveEditorialGit(state.selectedFolder, commitMessage);
      setCommitMessage("");
      setShowCommitDialog(false);
      if (outcome.conflict) {
        await presentConflict(outcome.conflict);
        return;
      }
      setSyncStatusMessage(outcome.message);

      dispatch(gitOperationCompleted({ success: true, message: t('git.sync.messages.saveSuccess') }));
      await refreshStatus();
      await refreshWorkspaceMode();
      emitCatSignal({ type: "happy" });
    } catch (err) {
      const msg = String(err);
      setSyncStatusMessage(msg);
      dispatch(gitOperationCompleted({ success: false, message: msg }));
      emitCatSignal({ type: "concern" });
    }
  };

  const handleGetLatest = async () => {
    if (!state.selectedFolder) return;

    dispatch(gitOperationStarted());
    setSyncStatusMessage(null);
    setConflict(null);

    try {
      const outcome = await getLatestEditorial(state.selectedFolder);
      if (outcome.conflict) {
        await presentConflict(outcome.conflict);
        return;
      }
      setSyncStatusMessage(outcome.message);
      dispatch(gitOperationCompleted({ success: true, message: t('git.sync.messages.syncSuccess') }));
      await refreshStatus();
      await refreshWorkspaceMode();
      emitCatSignal({ type: "happy" });
    } catch (err) {
      const msg = String(err);
      setSyncStatusMessage(msg);
      dispatch(gitOperationCompleted({ success: false, message: msg }));
      emitCatSignal({ type: "concern" });
    }
  };

  const handleSyncOrClone = async () => {
    if (!state.selectedFolder) return;

    dispatch(gitOperationStarted());
    setSyncStatusMessage(null);
    setConflict(null);

    try {
      const initResult = await commands.gitCheckInitialized(state.selectedFolder);
      if (initResult.status === "error") throw new Error(initResult.error);

      if (!initResult.data) {
        const githubUrl = prompt("Enter GitHub repository URL (e.g., https://github.com/user/repo.git):");
        if (!githubUrl) {
          dispatch(gitOperationCompleted({ success: false, message: t('git.sync.messages.cloneCancelled') }));
          return;
        }

        const cloneResult = await commands.gitCloneRepository(githubUrl, state.selectedFolder);
        if (cloneResult.status === "error") throw new Error(cloneResult.error);

        setSyncStatusMessage(t('git.sync.messages.cloneSuccess'));
      } else {
        const outcome = await getLatestEditorial(state.selectedFolder);
        if (outcome.conflict) {
          await presentConflict(outcome.conflict);
          return;
        }
        setSyncStatusMessage(outcome.message);
      }

      dispatch(gitOperationCompleted({ success: true, message: t('git.sync.messages.syncSuccess') }));
      await refreshStatus();
      await refreshWorkspaceMode();
      emitCatSignal({ type: "happy" });
    } catch (err) {
      const msg = String(err);
      setSyncStatusMessage(msg);
      dispatch(gitOperationCompleted({ success: false, message: msg }));
      emitCatSignal({ type: "concern" });
    }
  };

  const handleResetLocalChanges = async () => {
    if (!state.selectedFolder) return;

    const confirmed = window.confirm(t("git.sync.actions.resetConfirm"));
    if (!confirmed) return;

    dispatch(gitOperationStarted());
    setSyncStatusMessage(null);

    try {
      const result = await (commands as any).gitResetLocalChanges(state.selectedFolder);
      if (result.status === "error") throw new Error(result.error);

      setSyncStatusMessage(String(result.data));
      dispatch(gitOperationCompleted({ success: true, message: t("git.sync.messages.resetSuccess") }));
      await refreshStatus();
      await refreshWorkspaceMode();
      emitCatSignal({ type: "happy" });
    } catch (err) {
      const msg = String(err);
      setSyncStatusMessage(msg);
      dispatch(gitOperationCompleted({ success: false, message: msg }));
      emitCatSignal({ type: "concern" });
    }
  };

  const openCommitDialog = () => setShowCommitDialog(true);

  const closeCommitDialog = () => {
    setShowCommitDialog(false);
    setCommitMessage("");
  };

  return {
    // State
    commitMessage,
    setCommitMessage,
    showCommitDialog,
    syncStatusMessage,
    conflict,
    workspaceMode,
    isLocalRevision: workspaceMode === "LocalRevision",
    isOperationInProgress: state.gitOperationInProgress,
    canSave: !!state.selectedFolder && !state.gitOperationInProgress,

    // Actions
    handleSave,
    handleGetLatest,
    handleSyncOrClone,
    handleResetLocalChanges,
    dismissConflict: () => setConflict(null),
    openCommitDialog,
    closeCommitDialog,
    refreshStatus,
    refreshWorkspaceMode,
  };
}
