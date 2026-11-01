import { useCallback, useRef } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { commands } from "../bindings";
import { switchEditorialLibrary } from "../editorialGitTransport";
import { useAppContext } from "../contexts/AppContext";
import { setBooks, setError, setFolder, setLoading, setViewedBook } from "../contexts/actions";

/** Folder-dialog presentation only. Rust owns settlement and library replacement. */
export function useFolderSelection() {
  const { t } = useTranslation();
  const { state, dispatch } = useAppContext();
  const selecting = useRef(false);
  return useCallback(async () => {
    if (selecting.current) return;
    selecting.current = true;
    try {
      dispatch(setLoading(true));
      dispatch(setError(null));
      const folderResult = await commands.selectFolder();
      if (folderResult.status === "error") throw new Error(folderResult.error);
      const folder = folderResult.data;
      if (folder) {
        const books = state.selectedFolder && folder !== state.selectedFolder
          ? await switchEditorialLibrary(state.selectedFolder, folder)
          : await commands.scanBooks(folder).then(result => {
            if (result.status === "error") throw new Error(result.error);
            return result.data;
          });
        dispatch(setFolder(folder));
        dispatch(setBooks(books));
        if (books.length > 0) dispatch(setViewedBook(0));
      }
    } catch (error) {
      toast.error(t("errors.operations.selectFolder"), { description: String(error) });
      dispatch(setError(String(error)));
    } finally {
      selecting.current = false;
      dispatch(setLoading(false));
    }
  }, [dispatch, state.selectedFolder, t]);
}
