import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../ui/button";
import type {
  KnowledgeEntryDraft,
  KnowledgeEntryView,
  KnowledgeKindInput,
} from "../../bindings";
import { useTranslationKnowledge } from "../../hooks/useTranslationKnowledge";
import { TranslationKnowledgeRevision } from "./TranslationKnowledgeRevision";
import { TranslationKnowledgeImport } from "./TranslationKnowledgeImport";

const CATEGORIES = [
  "authorial_voice",
  "world_fact",
  "edition_guidance",
  "terminology",
] as const;

type Category = (typeof CATEGORIES)[number];

/** Presentation only: durable rules and view shaping live in shared Rust. */
export function TranslationKnowledgePanel({
  bookPath,
  libraryPath,
  chapterId,
  acceptanceId,
  active,
  attached,
  onChanged,
}: {
  bookPath: string;
  libraryPath: string;
  chapterId?: string;
  acceptanceId?: string | null;
  active: boolean;
  attached: boolean;
  onChanged?: () => void;
}) {
  const { t } = useTranslation();
  const knowledge = useTranslationKnowledge(bookPath, libraryPath, active && attached, onChanged);
  const [adding, setAdding] = useState(false);

  return (
    <section aria-label={t("knowledge.title")} data-testid="knowledge-panel" className="flex flex-col gap-4 border-t pt-4">
      <div>
        <h3>{t("knowledge.title")}</h3>
        <p>{t("knowledge.explanation")}</p>
      </div>
      {knowledge.error && <p role="alert" className="text-destructive">{knowledge.error}</p>}

      <section aria-label={t("knowledge.manualInstructions.title")} className="flex flex-col gap-3">
        <h4>{t("knowledge.manualInstructions.title")}</h4>
        <p>{t("knowledge.manualInstructions.explanation")}</p>
        <InstructionCard
          level="book"
          value={knowledge.instructions.book}
          busy={knowledge.busy || !attached}
          save={(expected, text) => knowledge.saveInstructions("book", expected, text)}
        />
        <InstructionCard
          level="edition"
          value={knowledge.instructions.edition}
          busy={knowledge.busy || !attached}
          save={(expected, text) => knowledge.saveInstructions("edition", expected, text)}
        />
      </section>

      <section aria-label={t("knowledge.entries.title")} className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center gap-3">
          <h4>{t("knowledge.entries.title")}</h4>
          <Button type="button" variant={adding ? "outline" : "default"} disabled={knowledge.busy || !attached} onClick={() => setAdding(value => !value)}>
            {adding ? t("knowledge.entries.cancel") : t("knowledge.entries.add")}
          </Button>
        </div>
        <p>{t("knowledge.entries.explanation")}</p>
        {/* A durability token, not a human revision label: it is the only visible proof that
            knowledge changed under the reviewer. Hide it only with an explicit replacement. */}
        <p data-testid="knowledge-revision">
          {t("knowledge.entries.revision")}: {knowledge.knowledge.revision ?? t("knowledge.entries.none")}
        </p>
        {adding && (
          <KnowledgeDraftForm
            key="new"
            submitLabel={t("knowledge.entries.add")}
            busy={knowledge.busy || !attached}
            cancel={() => setAdding(false)}
            submit={async draft => {
              const saved = await knowledge.add(draft);
              if (saved) setAdding(false);
            }}
          />
        )}
        {knowledge.knowledge.entries.length === 0 && <p data-testid="knowledge-empty">{t("knowledge.entries.empty")}</p>}
        <ul className="flex flex-col gap-3">
          {knowledge.knowledge.entries.map(entry => (
            <KnowledgeEntryRow
              key={entry.id}
              entry={entry}
              busy={knowledge.busy || !attached}
              replace={draft => knowledge.replace(entry.id, draft)}
              setStatus={status => knowledge.setStatus(entry.id, status)}
              remove={() => knowledge.remove(entry.id)}
            />
          ))}
        </ul>
      </section>

      {chapterId && (
        <TranslationKnowledgeRevision
          bookPath={bookPath}
          libraryPath={libraryPath}
          chapter={chapterId}
          acceptance={acceptanceId ?? null}
          active={active && attached}
          onChanged={onChanged}
        />
      )}

      <TranslationKnowledgeImport
        bookPath={bookPath}
        libraryPath={libraryPath}
        editionInstructionHash={knowledge.instructions.edition?.hash ?? null}
        active={active && attached}
        onKnowledgeChanged={() => {
          void knowledge.reload();
          onChanged?.();
        }}
        onInstructionsChanged={() => void knowledge.reload()}
      />
    </section>
  );
}

function InstructionCard({
  level,
  value,
  busy,
  save,
}: {
  level: "book" | "edition";
  value: { text: string; hash: string } | null;
  busy: boolean;
  save: (expectedHash: string | null, text: string) => Promise<unknown>;
}) {
  const { t } = useTranslation();
  const [text, setText] = useState(value?.text ?? "");
  useEffect(() => {
    setText(value?.text ?? "");
  }, [value?.hash, value?.text]);

  return (
    <div data-testid={`manual-instructions-${level}`} className="flex flex-col gap-2">
      <label htmlFor={`manual-instructions-${level}`}>{t(`knowledge.manualInstructions.${level}`)}</label>
      <textarea
        id={`manual-instructions-${level}`}
        aria-label={t(`knowledge.manualInstructions.${level}`)}
        value={text}
        onChange={event => setText(event.target.value)}
        rows={5}
        className="rounded border p-2"
      />
      <p>{value ? t("knowledge.manualInstructions.hash", { hash: value.hash }) : t("knowledge.manualInstructions.none")}</p>
      <Button
        type="button"
        disabled={busy}
        aria-label={t(`knowledge.manualInstructions.save.${level}`)}
        onClick={() => void save(value?.hash ?? null, text)}
      >
        {t(`knowledge.manualInstructions.save.${level}`)}
      </Button>
    </div>
  );
}

function KnowledgeEntryRow({
  entry,
  busy,
  replace,
  setStatus,
  remove,
}: {
  entry: KnowledgeEntryView;
  busy: boolean;
  replace: (draft: KnowledgeEntryDraft) => Promise<boolean>;
  setStatus: (status: "active" | "disabled") => Promise<boolean>;
  remove: () => Promise<boolean>;
}) {
  const { t } = useTranslation();
  const [editing, setEditing] = useState(false);

  return (
    <li
      data-testid={`knowledge-entry-${entry.id}`}
      data-status={entry.status}
      data-category={entry.category}
      className="flex flex-col gap-2 rounded border p-3"
    >
      <div className="flex flex-wrap items-center gap-2">
        <strong>{t(`knowledge.category.${entry.category}`)}</strong>
        <span>{t(`knowledge.status.${entry.status}`)}</span>
        <button type="button" disabled={busy} onClick={() => setEditing(value => !value)}>
          {editing ? t("knowledge.entries.cancel") : t("knowledge.entries.edit")}
        </button>
        <button type="button" disabled={busy} onClick={() => void setStatus(entry.status === "active" ? "disabled" : "active")}>
          {entry.status === "active" ? t("knowledge.entries.disable") : t("knowledge.entries.enable")}
        </button>
        <button type="button" disabled={busy} onClick={() => void remove()}>
          {t("knowledge.entries.remove")}
        </button>
      </div>
      {entry.text !== null && <p className="whitespace-pre-wrap">{entry.text}</p>}
      {entry.source_term !== null && <p>{t("knowledge.entries.terminology", { source: entry.source_term, preferred: entry.preferred ?? "" })}</p>}
      <p><span>{t("knowledge.entries.rationale")}: </span>{entry.rationale}</p>
      <div>
        <span>{t("knowledge.entries.evidence")}: </span>
        {entry.evidence.length === 0 && <span>{t("knowledge.entries.noEvidence")}</span>}
        <ul>
          {entry.evidence.map((evidence, index) => (
            <li key={`${evidence.source}:${index}`}>
              {t(`knowledge.evidence.${evidence.source}`)}
              {evidenceDetail(evidence) && <>: <code>{evidenceDetail(evidence)}</code></>}
            </li>
          ))}
        </ul>
      </div>
      {editing && (
        <KnowledgeDraftForm
          key={`${entry.id}:${entry.updated_at}`}
          initial={entry}
          submitLabel={t("knowledge.entries.save")}
          busy={busy}
          cancel={() => setEditing(false)}
          submit={async draft => {
            const saved = await replace(draft);
            if (saved) setEditing(false);
          }}
        />
      )}
    </li>
  );
}

function evidenceDetail(evidence: KnowledgeEntryView["evidence"][number]): string {
  return [
    evidence.chapter,
    evidence.acceptance,
    evidence.donor_edition,
    evidence.donor_entry,
    evidence.donor_revision,
    evidence.donor_target_language ? `target ${evidence.donor_target_language}` : null,
    evidence.at,
  ].filter((value): value is string => Boolean(value)).join(" · ");
}

function KnowledgeDraftForm({
  initial,
  submitLabel,
  busy,
  cancel,
  submit,
}: {
  initial?: KnowledgeEntryView;
  submitLabel: string;
  busy: boolean;
  cancel: () => void;
  submit: (draft: KnowledgeEntryDraft) => Promise<void>;
}) {
  const { t } = useTranslation();
  const [category, setCategory] = useState<Category>((initial?.category as Category | undefined) ?? "authorial_voice");
  const [text, setText] = useState(initial?.text ?? "");
  const [source, setSource] = useState(initial?.source_term ?? "");
  const [preferred, setPreferred] = useState(initial?.preferred ?? "");
  const [rationale, setRationale] = useState(initial?.rationale ?? "");

  const kind = (): KnowledgeKindInput => ({
    category,
    text: category === "terminology" ? null : text,
    source_term: category === "terminology" ? source : null,
    preferred: category === "terminology" ? preferred : null,
  });

  return (
    <form
      className="flex flex-col gap-2"
      onSubmit={event => {
        event.preventDefault();
        void submit({ kind: kind(), rationale });
      }}
    >
      <label>
        {t("knowledge.entries.category")}
        <select value={category} onChange={event => setCategory(event.target.value as Category)}>
          {CATEGORIES.map(value => <option key={value} value={value}>{t(`knowledge.category.${value}`)}</option>)}
        </select>
      </label>
      {category === "terminology" ? <>
        <label>
          {t("knowledge.entries.source")}
          <input value={source} onChange={event => setSource(event.target.value)} />
        </label>
        <label>
          {t("knowledge.entries.preferred")}
          <input value={preferred} onChange={event => setPreferred(event.target.value)} />
        </label>
      </> : (
        <label>
          {t("knowledge.entries.text")}
          <textarea value={text} onChange={event => setText(event.target.value)} rows={3} />
        </label>
      )}
      <label>
        {t("knowledge.entries.rationale")}
        <textarea value={rationale} onChange={event => setRationale(event.target.value)} rows={2} />
      </label>
      <div className="flex gap-2">
        <Button type="submit" disabled={busy}>{submitLabel}</Button>
        <button type="button" disabled={busy} onClick={cancel}>{t("knowledge.entries.cancel")}</button>
      </div>
    </form>
  );
}
