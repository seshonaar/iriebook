import { useCallback, useEffect, useRef, useState } from "react";
import {
  commands,
  type ConnectionDraft,
  type ConnectionModelView,
  type ConnectionSettingsView,
} from "../bindings";

type Outcome<T> = { status: "ok"; data: T } | { status: "error"; error: string };

/**
 * The connection editor's only memory is the view last returned by the backend. Every write
 * sends that view's revision, and the backend reloads, checks, applies and saves against it.
 * Nothing here patches the view optimistically: a rejected write leaves the rendered state
 * exactly as the backend last described it.
 *
 * `enabled` lets a tool panel wait until it is visible, and `refreshToken` re-reads the roles
 * after the settings dialog closes so a Configure hint disappears as soon as it is satisfied.
 */
export function useTranslationConnections(enabled = true, refreshToken: unknown = 0) {
  const [view, setView] = useState<ConnectionSettingsView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const reloadSequence = useRef(0);

  const apply = useCallback((outcome: Outcome<ConnectionSettingsView>) => {
    if (outcome.status === "error") {
      setError(outcome.error);
      return false;
    }
    setError(null);
    setView(outcome.data);
    return true;
  }, []);

  const reload = useCallback(async () => {
    const sequence = ++reloadSequence.current;
    setBusy(true);
    const outcome = await commands.translationConnectionsView();
    if (sequence !== reloadSequence.current) return;
    apply(outcome);
    setBusy(false);
  }, [apply]);

  useEffect(() => {
    if (enabled) void reload();
  }, [enabled, refreshToken, reload]);

  const write = useCallback(
    async (action: (expectedRevision: string) => Promise<Outcome<ConnectionSettingsView>>) => {
      // The revision rendered right now: the backend refuses it if another window moved on.
      if (!view) return false;
      setBusy(true);
      const applied = apply(await action(view.revision));
      setBusy(false);
      return applied;
    },
    [apply, view],
  );

  const upsert = useCallback((draft: ConnectionDraft) => write(revision => commands.translationConnectionsUpsert(draft, revision)), [write]);

  const remove = useCallback((id: string) => write(revision => commands.translationConnectionsRemove(id, revision)), [write]);

  const duplicate = useCallback((id: string) => write(revision => commands.translationConnectionsDuplicate(id, revision)), [write]);

  const setRole = useCallback(
    (role: string, connection: string | null) => write(revision => commands.translationConnectionsSetRole(role, connection, revision)),
    [write],
  );

  const storeSecret = useCallback(async (id: string, secret: string) => {
    setBusy(true);
    const applied = apply(await commands.translationConnectionsStoreSecret(id, secret));
    setBusy(false);
    return applied;
  }, [apply]);

  const clearSecret = useCallback(async (id: string) => {
    setBusy(true);
    const applied = apply(await commands.translationConnectionsClearSecret(id));
    setBusy(false);
    return applied;
  }, [apply]);

  const discoverModels = useCallback(async (draft: ConnectionDraft) => {
    setBusy(true);
    const outcome = await commands.translationConnectionsDiscoverModels(draft);
    setBusy(false);
    if (outcome.status === "error") {
      setError(outcome.error);
      return null;
    }
    setError(null);
    return outcome.data;
  }, []);

  return {
    view,
    error,
    busy,
    reload,
    upsert,
    remove,
    duplicate,
    setRole,
    storeSecret,
    clearSecret,
    discoverModels,
  };
}
