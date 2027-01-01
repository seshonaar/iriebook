import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../ui/button";
import { Select } from "../ui/select";
import type { EditorAssignment, EditorWorkspace } from "../../bindings";
import { useEditorialSourceReview } from "../../hooks/useEditorialSourceReview";

interface Props {
  libraryPath?: string;
  workspace: EditorWorkspace;
  disabled: boolean;
  adopt: (revision: string, reviewId: string, assignments: EditorAssignment[]) => void;
}

/** Explicit form choices and server-rendered publication plan only. Rust owns
 * correspondence legality, retention order, fresh identities and publication. */
export function EditorialSourceAdoption({ workspace, disabled, adopt, libraryPath }: Props) {
  const { t } = useTranslation();
  const [choices, setChoices] = useState<Record<number, string>>({});
  const [confirmed, setConfirmed] = useState(false);
  const review = workspace.review!;
  const source = useEditorialSourceReview({ edition_id: workspace.edition_id, expected_revision: workspace.revision, review_id: review.id }, libraryPath);
  const locked = disabled || source.busy;
  return <section data-testid="editor-source-adoption" aria-label={t("editor.structure.title")} className="rounded border p-3">
    <h3>{t("editor.structure.title")}</h3>
    <p>{t("editor.structure.explanation")}</p>
    {source.error && <p role="alert" className="text-destructive">{source.error}</p>}
    {source.busy && <p role="status">{t("editor.structure.loading")}</p>}
    <Button type="button" disabled={locked} onClick={() => {
      setChoices({}); setConfirmed(false); void source.inspect();
    }}>{t("editor.structure.preview")}</Button>
    {source.preview && <>
      <details>
        <summary>{t("editor.structure.previousEvidence")}</summary>
        {source.preview.previous.map(previous => <section key={previous.id} className="my-2 rounded border p-2">
          <h4>{previous.id} {workspace.chapters.find(chapter => chapter.id === previous.id)?.retained && t("editor.retained")}</h4>
          <h5>{t("editor.source")}</h5><pre className="whitespace-pre-wrap">{previous.source}</pre>
          <h5>{t("editor.resolution.captured")}</h5><pre className="whitespace-pre-wrap">{previous.saved}</pre>
          <h5>{t("editor.resolution.local")}</h5><pre className="whitespace-pre-wrap">{previous.pending}</pre>
        </section>)}
      </details>
      <form onSubmit={event => {
        event.preventDefault(); setConfirmed(false);
        void source.validate(source.preview!.sections.flatMap(section => choices[section.index] ? [{
          section_index: section.index, previous: choices[section.index] === "new" ? null : choices[section.index],
        }] : []));
      }}>
        <ol>{source.preview.sections.map(section => <li key={section.index} className="my-3 rounded border p-3">
          <h4>{section.index + 1}. {section.heading ?? t(`editor.kind.${section.kind}`, { number: section.index + 1 })}</h4>
          <pre className="whitespace-pre-wrap">{section.text}</pre>
          {section.matched_previous && <p>{t("editor.structure.matchHint")} <code>{section.matched_previous}</code></p>}
          {section.uncertain && <p>{t("editor.structure.uncertain")}</p>}
          {section.new_section && <p>{t("editor.structure.newHint")}</p>}
          <label>{t("editor.structure.assignment")}
            <Select
              aria-label={t("editor.structure.assignment")}
              data-testid={`editor-source-assignment-${section.index}`}
              value={choices[section.index] ?? ""}
              disabled={locked}
              options={[
                { value: "", label: t("editor.resolution.choose") },
                { value: "new", label: t("editor.structure.createEmpty") },
                ...source.preview!.previous.map(previous => ({
                  value: previous.id,
                  label: `${t(workspace.chapters.find(chapter => chapter.id === previous.id)?.retained ? "editor.structure.restore" : "editor.structure.reuse")} — ${previous.id}`,
                })),
              ]}
              onChange={value => {
                setChoices(previous => ({ ...previous, [section.index]: value }));
                setConfirmed(false); source.invalidate();
              }}
            />
          </label>
        </li>)}</ol>
        <Button type="submit" disabled={locked}>{t("editor.structure.plan")}</Button>
      </form>
    </>}
    {source.plan && <section data-testid="editor-source-publication-order" aria-label={t("editor.structure.publicationOrder")}>
      <h4>{t("editor.structure.publicationOrder")}</h4>
      <h5>{t("editor.structure.activeOrder")}</h5>
      <ol data-testid="editor-source-active-order">{source.plan.active.map(assignment => <li key={assignment.section_index}>
        {assignment.section_index + 1}. {source.preview?.sections.find(section => section.index === assignment.section_index)?.heading}
        {" — "}{assignment.previous ?? t("editor.structure.emptyNew")}
      </li>)}</ol>
      <h5>{t("editor.structure.retainedOrder")}</h5>
      <ol data-testid="editor-source-retained-order">{source.plan.retained.map(id => <li key={id}>{id}</li>)}</ol>
      {source.plan.retained.length === 0 && <p>{t("editor.structure.noRetained")}</p>}
      <p>{t("editor.structure.preservation")}</p>
      <label><input type="checkbox" checked={confirmed} disabled={locked} onChange={event => setConfirmed(event.target.checked)} />{t("editor.structure.confirmOrder")}</label>
      <Button type="button" disabled={locked || !confirmed} onClick={() => adopt(source.plan!.checkpoint_revision, source.plan!.review_id, source.plan!.active)}>
        {t("editor.structure.adopt")}
      </Button>
    </section>}
  </section>;
}
