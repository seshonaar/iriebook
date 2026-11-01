import { useTranslation } from "react-i18next";
import type { EditorOpening } from "../../bindings";

interface Props {
  opening: EditorOpening | null;
  busy: boolean;
  recover: () => Promise<void>;
  resume: (checkpointId: string) => Promise<void>;
  inspect: () => Promise<void>;
  ownedCheckpointId?: string;
}

/** Render typed Rust choices; never infer recovery or pick a latest branch. */
export function EditorialOpeningPrompt({ opening, busy, recover, resume, inspect, ownedCheckpointId }: Props) {
  const { t } = useTranslation();
  if (opening?.type === "recovery_required") return (
    <section data-testid="editor-recovery-prompt" aria-label={t("editor.recoveryTitle")} className="rounded border p-4">
      <h3>{t("editor.recoveryTitle")}</h3>
      <p>{t("editor.recoveryExplanation")}</p>
      <button type="button" disabled={busy} onClick={() => void recover()}>{t("editor.recoverPublication")}</button>
    </section>
  );
  if (opening?.type === "resume_required") return (
    <section data-testid="editor-checkpoint-prompt" aria-label={t("editor.resumeTitle")} className="rounded border p-4">
      <h3>{t("editor.resumeTitle")}</h3>
      <p>{t(opening.after_recovery ? "editor.afterRecovery" : "editor.resumeExplanation")}</p>
      {ownedCheckpointId && <p>{t("editor.live.ownedCheckpoint")}</p>}
      <ul>
        {opening.checkpoints.map(checkpoint => <li key={checkpoint.id} className="my-2 flex flex-wrap items-center gap-3">
          <code>{checkpoint.id}</code>
          <span>{t(checkpoint.dirty ? "editor.dirtyCheckpoint" : "editor.cleanCheckpoint")}</span>
          <code>{checkpoint.revision}</code>
          <button type="button" disabled={busy || (!!ownedCheckpointId && checkpoint.id !== ownedCheckpointId)} aria-label={t("editor.resumeBranch", { id: checkpoint.id })}
            onClick={() => void resume(checkpoint.id)}>{t("editor.resume")}</button>
        </li>)}
      </ul>
      {opening.after_recovery && opening.checkpoints.length === 0 && <>
        <p>{t("editor.noCheckpointAfterRecovery")}</p>
        <button type="button" disabled={busy} onClick={() => void inspect()}>{t("editor.openRecovered")}</button>
      </>}
    </section>
  );
  return null;
}
