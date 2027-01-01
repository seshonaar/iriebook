import { commands, type EditorGitInput, type EditorGitOutcome, type GitRebaseConflict } from "./bindings";
import i18n from "i18next";

export interface EditorialInputCapture {
  input: EditorGitInput;
  acknowledge: (outcome: EditorGitOutcome) => void;
  fail: (error: string) => void;
  release: () => void;
}

const buffers = new Map<symbol, { library: string; reserve: () => Promise<EditorialInputCapture | null> }>();
const inFlight = new Set<string>();

const message = (key: string, fallback: string) => i18n.t(key, { defaultValue: fallback }) || fallback;
const busy = () => message("editor.git.busy", "A Save, Get Latest or library switch is already in progress for this library.");
const missing = () => message("editor.git.missingAcknowledgment", "An editor acknowledgment is missing. Your buffer is preserved; review editor status before continuing.");

/** Widget transport registration, not workflow ownership. Rust receives one batch
 * containing exact buffers after their pre-existing IPC queues have drained. */
export function registerEditorialInput(library: string, reserve: () => Promise<EditorialInputCapture | null>) {
  const key = Symbol();
  buffers.set(key, { library, reserve });
  return () => { buffers.delete(key); };
}

async function withEditorialInputs<T extends { settlements: EditorGitOutcome[]; error?: string | null }>(
  library: string,
  send: (inputs: EditorGitInput[]) => Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>,
): Promise<T> {
  if (inFlight.has(library)) throw new Error(busy());
  inFlight.add(library);
  const captures: EditorialInputCapture[] = [];
  let received = false;
  try {
    const reservations = await Promise.allSettled([...buffers.values()].filter(buffer => buffer.library === library).map(buffer => buffer.reserve()));
    for (const reservation of reservations) {
      if (reservation.status === "fulfilled" && reservation.value) captures.push(reservation.value);
    }
    const failure = reservations.find(reservation => reservation.status === "rejected");
    if (failure?.status === "rejected") throw failure.reason;
    const result = await send(captures.map(capture => capture.input));
    if (result.status === "error") throw new Error(result.error);
    received = true;
    let absent = false;
    for (const capture of captures) {
      const outcome = result.data.settlements.find(outcome => outcome.edition_id === capture.input.edition_id);
      if (outcome) capture.acknowledge(outcome);
      else { absent = true; capture.fail(missing()); }
    }
    if (absent) throw new Error(missing());
    if (result.data.error) throw new Error(result.data.error);
    return result.data;
  } catch (error) {
    if (!received) for (const capture of captures) capture.fail(String(error));
    throw error;
  } finally {
    for (const capture of captures) capture.release();
    inFlight.delete(library);
  }
}

export interface EditorialGitCompletion {
  message: string;
  conflict: GitRebaseConflict | null;
}

export async function saveEditorialGit(library: string, message: string): Promise<EditorialGitCompletion> {
  const result = await withEditorialInputs(library, editors => commands.editorialGitSave({ workspace_path: library, message, editors }));
  return { message: result.message ?? "", conflict: result.conflict ?? null };
}

export async function switchEditorialLibrary(library: string, destination: string) {
  const result = await withEditorialInputs(library, editors => commands.editorialSwitchLibrary({ workspace_path: library, destination, editors }));
  return result.books;
}

export async function getLatestEditorial(library: string): Promise<EditorialGitCompletion> {
  const result = await withEditorialInputs(library, editors => commands.editorialGetLatest({ workspace_path: library, editors }));
  return { message: result.message ?? "", conflict: result.conflict ?? null };
}
