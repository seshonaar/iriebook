import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../ui/button";
import { useTranslationInstructions } from "../../hooks/useTranslationInstructions";

/** Presentation only: durable rules and view shaping live in shared Rust. */
export function TranslationInstructionsPanel({
  bookPath,
  libraryPath,
  active,
  attached,
  onChanged,
}: {
  bookPath: string;
  libraryPath: string;
  active: boolean;
  attached: boolean;
  onChanged?: () => void;
}) {
  const { t } = useTranslation();
  const instructions = useTranslationInstructions(bookPath, libraryPath, active && attached, onChanged);

  return (
    <section aria-label={t("instructions.title")} data-testid="instructions-panel" className="flex flex-col gap-4 border-t pt-4">
      <div>
        <h3>{t("instructions.title")}</h3>
        <p>{t("instructions.explanation")}</p>
      </div>
      {instructions.error && <p role="alert" className="text-destructive">{instructions.error}</p>}

      <section aria-label={t("instructions.manualInstructions.title")} className="flex flex-col gap-3">
        <h4>{t("instructions.manualInstructions.title")}</h4>
        <p>{t("instructions.manualInstructions.explanation")}</p>
        <InstructionCard
          level="book"
          value={instructions.instructions.book}
          busy={instructions.busy || !attached}
          save={(expected, text) => instructions.saveInstructions("book", expected, text)}
        />
        <InstructionCard
          level="edition"
          value={instructions.instructions.edition}
          busy={instructions.busy || !attached}
          save={(expected, text) => instructions.saveInstructions("edition", expected, text)}
        />
      </section>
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
      <label htmlFor={`manual-instructions-${level}`}>{t(`instructions.manualInstructions.${level}`)}</label>
      <textarea
        id={`manual-instructions-${level}`}
        aria-label={t(`instructions.manualInstructions.${level}`)}
        value={text}
        onChange={event => setText(event.target.value)}
        rows={8}
        className="rounded border p-2"
      />
      <p>{value ? t("instructions.manualInstructions.hash", { hash: value.hash }) : t("instructions.manualInstructions.none")}</p>
      <Button
        type="button"
        disabled={busy}
        aria-label={t(`instructions.manualInstructions.save.${level}`)}
        onClick={() => void save(value?.hash ?? null, text)}
      >
        {t(`instructions.manualInstructions.save.${level}`)}
      </Button>
    </div>
  );
}
