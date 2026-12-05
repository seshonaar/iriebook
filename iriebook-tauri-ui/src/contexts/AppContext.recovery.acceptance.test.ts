//! Acceptance for closing the recovery panel across workspace changes.
//!
//! `SET_SESSION`, `SET_FOLDER`, and `SET_LIBRARY_VIEW` must clear
//! `libraryRecoveryOpen`, so an inspected panel cannot pop back after the
//! workspace changes. Opening it again remains an explicit Help action.

import { describe, expect, it } from "vitest";
import type { SessionData } from "../bindings";
import { appReducer, initialState } from "./AppContext";
import {
  setFolder,
  setLibraryRecoveryOpen,
  setLibraryView,
  setSession,
} from "./actions";

function opened() {
  return appReducer(initialState, setLibraryRecoveryOpen(true));
}

describe("libraryRecoveryOpen workspace reset acceptance", () => {
  it("starts closed", () => {
    expect(initialState.libraryRecoveryOpen).toBe(false);
  });

  it("opens on demand and closes on a new session", () => {
    const open = opened();
    expect(open.libraryRecoveryOpen).toBe(true);

    const next = appReducer(
      open,
      setSession({ folder_path: "/next" } as unknown as SessionData)
    );

    expect(next.libraryRecoveryOpen).toBe(false);
    expect(next.selectedFolder).toBe("/next");
  });

  it("closes on folder change and stays closed when a folder is chosen again", () => {
    const cleared = appReducer(opened(), setFolder(null));
    expect(cleared.libraryRecoveryOpen).toBe(false);

    const returned = appReducer(cleared, setFolder("/back"));
    expect(returned.libraryRecoveryOpen).toBe(false);
    expect(returned.selectedFolder).toBe("/back");
  });

  it("closes on an atomic library-view replacement", () => {
    const next = appReducer(opened(), setLibraryView("/next", [], null));

    expect(next.libraryRecoveryOpen).toBe(false);
    expect(next.selectedFolder).toBe("/next");
  });

  it("can still be opened explicitly after a workspace change", () => {
    const changed = appReducer(opened(), setFolder("/next"));
    expect(changed.libraryRecoveryOpen).toBe(false);

    const reopened = appReducer(changed, setLibraryRecoveryOpen(true));
    expect(reopened.libraryRecoveryOpen).toBe(true);
  });
});
