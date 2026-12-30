import { commands } from "../bindings";
import { applyBookCollection, setActiveTab, setError, type AppAction } from "./actions";
import type { AppState } from "./AppContext";

/** Serialize IPC and UI actions; collection policy lives entirely in Rust. */
export function createCollectionDispatch(getState: () => AppState, apply: (action: AppAction) => void) {
  let pending: Promise<void> | null = null;
  let generation = 0;
  return (action: AppAction): Promise<void> => {
    const requestedGeneration = generation;
    const run = async () => {
      if (requestedGeneration !== generation &&
          ["SET_VIEWED_BOOK", "TOGGLE_BOOK", "TOGGLE_BOOK_PIN", "TOGGLE_ALL_BOOKS"].includes(action.type)) return;
      try {
        if (action.type === "SET_BOOKS") {
          const state = getState();
          const result = await commands.reconcileBookCollection(state.books, action.payload, state.viewedBookIndex);
          const openIndex = action.openPath === undefined ? -1 : result.books.findIndex(book => book.path === action.openPath);
          apply(applyBookCollection(openIndex < 0 ? result : { ...result, viewed_book_index: openIndex }));
        } else if (action.type === "RESTORE_BOOKS") {
          const result = await commands.restoreBookCollection(
            action.payload.books,
            action.payload.selectedPaths,
            action.payload.pinnedPaths,
          );
          const editionIndex = result.books.findIndex(book =>
            book.path === action.payload.translationPath && book.identity?.type === "translation");
          apply(applyBookCollection(editionIndex < 0 ? result : { ...result, viewed_book_index: editionIndex }));
          if (editionIndex >= 0) apply(setActiveTab("translations"));
        } else if (action.type === "TOGGLE_BOOK_PIN") {
          const state = getState();
          const result = await commands.toggleBookPin(state.books, state.viewedBookIndex, action.payload);
          if (result.status === "error") throw new Error(result.error);
          apply(applyBookCollection(result.data));
        } else {
          apply(action);
        }
      } catch (error) {
        // Dependent queued row actions must not run against the old collection.
        generation++;
        apply(setError(String(error)));
      }
    };
    const task = pending ? pending.then(run) : run();
    pending = task;
    void task.finally(() => { if (pending === task) pending = null; });
    return task;
  };
}
