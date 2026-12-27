import { useSyncExternalStore } from "react";

function booleanPreference(storageKey: string, defaultValue: boolean) {
  const listeners = new Set<() => void>();
  let unsavedValue: boolean | undefined;

  function read() {
    if (unsavedValue !== undefined) return unsavedValue;
    try {
      const stored = window.localStorage.getItem(storageKey);
      if (stored === "true") return true;
      if (stored === "false") return false;
      return defaultValue;
    } catch {
      return defaultValue;
    }
  }

  function subscribe(listener: () => void) {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  }

  function set(value: boolean) {
    try {
      window.localStorage.setItem(storageKey, String(value));
      unsavedValue = undefined;
    } catch {
      unsavedValue = value;
    }
    listeners.forEach((listener) => listener());
  }

  return {
    useValue: () => useSyncExternalStore(subscribe, read),
    set,
  };
}

export const { useValue: useCatEnabled, set: setCatEnabled } = booleanPreference(
  "iriebook.ducesa-enabled",
  true,
);

export interface CatStoredPosition {
  x: number;
  y: number;
}

const CAT_POSITION_KEY = "iriebook.ducesa-position";
const positionListeners = new Set<() => void>();
let cachedRaw: string | null | undefined = undefined;
let cachedValue: CatStoredPosition | null = null;

function readStoredPosition(): CatStoredPosition | null {
  let raw: string | null;
  try {
    raw = window.localStorage.getItem(CAT_POSITION_KEY);
  } catch {
    raw = cachedRaw ?? null;
  }
  if (raw === cachedRaw) return cachedValue;
  cachedRaw = raw;
  if (!raw) {
    cachedValue = null;
    return null;
  }
  try {
    const parsed = JSON.parse(raw) as { x?: unknown; y?: unknown };
    if (
      typeof parsed?.x === "number" &&
      Number.isFinite(parsed.x) &&
      typeof parsed?.y === "number" &&
      Number.isFinite(parsed.y)
    ) {
      cachedValue = { x: parsed.x, y: parsed.y };
    } else {
      cachedValue = null;
    }
  } catch {
    cachedValue = null;
  }
  return cachedValue;
}

function subscribePosition(listener: () => void) {
  positionListeners.add(listener);
  return () => {
    positionListeners.delete(listener);
  };
}

export function useCatPosition(): CatStoredPosition | null {
  return useSyncExternalStore(subscribePosition, readStoredPosition);
}

export function setCatPosition(position: CatStoredPosition) {
  if (!Number.isFinite(position.x) || !Number.isFinite(position.y)) return;
  const value = { x: Math.round(position.x), y: Math.round(position.y) };
  const raw = JSON.stringify(value);
  cachedRaw = raw;
  cachedValue = value;
  try {
    window.localStorage.setItem(CAT_POSITION_KEY, raw);
  } catch {
    // Keep the dragged position usable when storage is unavailable.
  }
  positionListeners.forEach((listener) => listener());
}

export function clearCatPosition() {
  cachedRaw = null;
  cachedValue = null;
  try {
    window.localStorage.removeItem(CAT_POSITION_KEY);
  } catch {
    // Nothing else to clear when storage is unavailable.
  }
  positionListeners.forEach((listener) => listener());
}
