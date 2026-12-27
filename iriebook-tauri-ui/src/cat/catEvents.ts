import type { CatSignal } from "./behavior";

type CatListener = (signal: CatSignal) => void;
const listeners = new Set<CatListener>();

export function emitCatSignal(signal: CatSignal) {
  listeners.forEach((listener) => {
    try {
      listener(signal);
    } catch {
      // A decorative cat must never disturb the app.
    }
  });
}

export function subscribeCatSignals(listener: CatListener): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
