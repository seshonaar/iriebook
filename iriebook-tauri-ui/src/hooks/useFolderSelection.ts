import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { commands } from "../bindings";
import { useAppContext } from "../contexts/AppContext";
import { setBooks, setError, setFolder, setLoading, setViewedBook } from "../contexts/actions";

/** Folder-dialog presentation only. Rust owns library replacement permission. */
export function useFolderSelection() {
  const { t } = useTranslation();
  const { dispatch } = useAppContext();
  return useCallback(async () => {
    try {
      dispatch(setLoading(true));
      dispatch(setError(null));
      const folderResult = await commands.selectFolder();
      if (folderResult.status === "error") throw new Error(folderResult.error);
      const folder = folderResult.data;
      if (folder) {
        const booksResult = await commands.scanBooks(folder);
        if (booksResult.status === "error") throw new Error(booksResult.error);
        dispatch(setFolder(folder));
        dispatch(setBooks(booksResult.data));
        if (booksResult.data.length > 0) dispatch(setViewedBook(0));
      }
    } catch (error) {
      toast.error(t("errors.operations.selectFolder"), { description: String(error) });
      dispatch(setError(String(error)));
    } finally {
      dispatch(setLoading(false));
    }
  }, [dispatch, t]);
}
