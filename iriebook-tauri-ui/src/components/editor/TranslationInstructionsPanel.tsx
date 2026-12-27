import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Save } from "lucide-react";
import { Button } from "../ui/button";
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from "../ui/tooltip";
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
    <section aria-label={t("instructions.ariaLabel")} data-testid="instructions-panel" className="flex flex-col gap-3">
      {instructions.error && <p role="alert" className="text-destructive">{instructions.error}</p>}
      <InstructionCard
        level="edition"
        value={instructions.instructions.edition}
        busy={instructions.busy || !attached}
        save={(expected, text) => instructions.saveInstructions("edition", expected, text)}
      />
      <InstructionCard
        level="book"
        value={instructions.instructions.book}
        busy={instructions.busy || !attached}
        save={(expected, text) => instructions.saveInstructions("book", expected, text)}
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
  const dirty = text !== (value?.text ?? "");

  return (
    <div data-testid={`manual-instructions-${level}`} className="flex flex-col gap-2">
      <div className="flex items-center gap-2">
        <label htmlFor={`manual-instructions-${level}`}>{t(`instructions.manualInstructions.${level}`)}</label>
        <TooltipProvider delayDuration={200}>
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                type="button"
                variant={dirty ? "default" : "outline"}
                disabled={busy || !dirty}
                aria-label={t(`instructions.manualInstructions.save.${level}`)}
                onClick={() => void save(value?.hash ?? null, text)}
              >
                <span className="inline-flex items-center gap-2 leading-none">
                  <Save aria-hidden="true" />
                  <span className="translate-y-[2.5px]">{t("instructions.manualInstructions.save.action")}</span>
                </span>
              </Button>
            </TooltipTrigger>
            <TooltipContent>{t(`instructions.manualInstructions.save.${level}`)}</TooltipContent>
          </Tooltip>
        </TooltipProvider>
      </div>
      <textarea
        id={`manual-instructions-${level}`}
        aria-label={t(`instructions.manualInstructions.${level}`)}
        value={text}
        onChange={event => setText(event.target.value)}
        rows={8}
        className="rounded border p-2"
      />
    </div>
  );
}
