import { useSyncExternalStore } from "react";

function manuscriptPreference<T extends string | number | boolean>(storageKey: string, choices: readonly T[], defaultValue: T) {
  const listeners = new Set<() => void>();
  let unsavedValue: T | undefined;

  function read() {
    if (unsavedValue !== undefined) return unsavedValue;
    try {
      const stored = window.localStorage.getItem(storageKey);
      return choices.find(choice => String(choice) === stored) ?? defaultValue;
    } catch {
      return defaultValue;
    }
  }

  function subscribe(listener: () => void) {
    listeners.add(listener);
    return () => { listeners.delete(listener); };
  }

  function set(value: T | string) {
    const choice = choices.find(option => String(option) === String(value));
    if (choice === undefined) return;
    try {
      window.localStorage.setItem(storageKey, String(choice));
      unsavedValue = undefined;
    } catch {
      // Keep the preference usable when storage is unavailable.
      unsavedValue = choice;
    }
    listeners.forEach(listener => listener());
  }

  return { useValue: () => useSyncExternalStore(subscribe, read), set };
}

export const manuscriptFontSizes = [12, 14, 16, 18, 20, 22, 24, 28];
export const manuscriptThemes = ["default", "old-book"] as const;
export const manuscriptScrollSyncChoices = [true, false] as const;
export const { useValue: useManuscriptFontSize, set: setManuscriptFontSize } =
  manuscriptPreference("iriebook.manuscript-font-size", manuscriptFontSizes, 16);
export const { useValue: useManuscriptTheme, set: setManuscriptTheme } =
  manuscriptPreference("iriebook.manuscript-theme", manuscriptThemes, "default");
export const { useValue: useScrollSync, set: setScrollSync } =
  manuscriptPreference("iriebook.manuscript-scroll-sync", manuscriptScrollSyncChoices, true);
