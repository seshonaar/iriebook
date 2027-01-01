import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../ui/button";
import { Select } from "../ui/select";
import type { EditorChapter, EditorChapterInput, EditorReviewChapter, EditorWorkspace } from "../../bindings";
import { MarkdownEditor } from "./MarkdownEditor";

interface Props {
  workspace: EditorWorkspace;
  disabled: boolean;
  resolve: (revision: string, reviewId: string, chapters: EditorChapterInput[]) => void;
}

/** Form state only: the Rust resolution engine validates completeness, order,
 * review freshness and publication. External text has no guessed chapter split. */
export function EditorialResolution({ workspace, disabled, resolve }: Props) {
  const { t } = useTranslation();
  const [choices, setChoices] = useState<Record<string, EditorChapterInput>>({});
  const review = workspace.review;
  if (!review) return null;
  return <section data-testid="editor-review-pending" aria-label={t("editor.review")} className="rounded border p-3">
    <h3>{t("editor.review")}</h3>
    <p>{t("editor.reviewPreserved")}</p>
    <p>{t("editor.resolution.explanation")}</p>
    <h4>{t("editor.externalTranslation")}</h4>
    <pre className="whitespace-pre-wrap">{review.external_translation}</pre>
    <h4>{t("editor.observedSource")}</h4>
    <pre className="whitespace-pre-wrap">{review.external_source}</pre>
    {workspace.chapters.filter(chapter => !review.observed_chapters.some(observed => observed.id === chapter.id)).map(chapter => (
      <aside key={chapter.id} className="my-3 rounded border p-3">
        <h4>{t("editor.resolution.notInObservedOrder")} — {chapter.heading ?? chapter.id}</h4>
        <h5>{t("editor.resolution.local")}</h5><pre className="whitespace-pre-wrap">{chapter.text}</pre>
        <h5>{t("editor.resolution.captured")}</h5><pre className="whitespace-pre-wrap">{chapter.saved_text}</pre>
      </aside>
    ))}
    <form onSubmit={event => {
      event.preventDefault();
      resolve(workspace.revision, review.id, review.observed_chapters.flatMap(chapter => choices[chapter.id] ? [choices[chapter.id]] : []));
    }}>
      <ol>
        {review.observed_chapters.map((chapter, index) => <li key={chapter.id}>
          <ResolutionChapter observed={chapter} local={workspace.chapters.find(item => item.id === chapter.id)}
            index={index} onChoice={text => setChoices(previous => {
              const next = { ...previous };
              if (text === undefined) delete next[chapter.id];
              else next[chapter.id] = { id: chapter.id, text };
              return next;
            })} />
        </li>)}
      </ol>
      <Button type="submit" disabled={disabled}>{t("editor.resolution.publish")}</Button>
    </form>
  </section>;
}

function ResolutionChapter({ observed, local, index, onChoice }: {
  observed: EditorReviewChapter; local?: EditorChapter; index: number; onChoice: (text: string | undefined) => void;
}) {
  const { t } = useTranslation();
  const [choice, setChoice] = useState("");
  const [manual, setManual] = useState("");
  return <fieldset className="my-3 rounded border p-3">
    <legend>{index + 1}. {observed.heading ?? t(`editor.kind.${observed.kind}`, { number: index + 1 })} — {observed.id}</legend>
    {local && <>
      <h5>{t("editor.resolution.local")}</h5><pre className="whitespace-pre-wrap">{local.text}</pre>
      <h5>{t("editor.resolution.captured")}</h5><pre className="whitespace-pre-wrap">{local.saved_text}</pre>
    </>}
    <h5>{t("editor.resolution.observed")}</h5><pre className="whitespace-pre-wrap">{observed.saved_text}</pre>
    <label>{t("editor.resolution.choice")}
      <Select
        aria-label={t("editor.resolution.choice")}
        value={choice}
        options={[
          { value: "", label: t("editor.resolution.choose") },
          ...(local ? [
            { value: "local", label: t("editor.resolution.local") },
            { value: "captured", label: t("editor.resolution.captured") },
          ] : []),
          { value: "observed", label: t("editor.resolution.observed") },
          { value: "manual", label: t("editor.resolution.manual") },
        ]}
        onChange={value => {
          setChoice(value);
          onChoice(value === "local" ? local?.text : value === "captured" ? local?.saved_text : value === "observed" ? observed.saved_text : value === "manual" ? manual : undefined);
        }}
      />
    </label>
    {choice === "manual" && <MarkdownEditor documentKey={`resolution:${observed.id}`} initialText={manual}
      label={t("editor.resolution.manualText")} onChange={text => { setManual(text); onChoice(text); }} />}
  </fieldset>;
}
