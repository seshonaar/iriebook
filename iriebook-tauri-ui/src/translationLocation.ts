type LocationKind = "edition" | "chapter";

function storageKey(kind: LocationKind, path: string): string {
  return `iriebook.translation-${kind}:${path}`;
}

export function readTranslationLocation(kind: LocationKind, path: string): string | null {
  try {
    return window.localStorage.getItem(storageKey(kind, path));
  } catch {
    return null;
  }
}

export function saveTranslationLocation(kind: LocationKind, path: string, value: string | null): void {
  try {
    const key = storageKey(kind, path);
    if (value === null) window.localStorage.removeItem(key);
    else window.localStorage.setItem(key, value);
  } catch {
    // This preference is optional; the workspace still opens when storage is unavailable.
  }
}
