import { commands } from "../bindings";
import { applyBookCollection, setError, type AppAction } from "./actions";
import type { AppState } from "./AppContext";

/** Serialize IPC and UI actions; collection policy lives entirely in Rust. */
export function createCollectionDispatch(getState: () => AppState, apply: (action: AppAction) => void) {
  let pending: Promise<void> | null = null;
  let generation = 0;
  return (action: AppAction): Promise<void> => {
    const requestedGeneration = generation;
    const run = async () => {
      if (requestedGeneration !== generation &&
          ["SET_VIEWED_BOOK", "TOGGLE_BOOK", "TOGGLE_ALL_BOOKS"].includes(action.type)) return;
      try {
        if (action.type === "SET_BOOKS") {
          const state = getState();
          const result = await commands.reconcileBookCollection(state.books, action.payload, state.viewedBookIndex);
          apply(applyBookCollection(result));
        } else if (action.type === "RESTORE_BOOKS") {
          const result = await commands.restoreBookCollection(action.payload.books, action.payload.selectedPaths);
          apply(applyBookCollection(result));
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
