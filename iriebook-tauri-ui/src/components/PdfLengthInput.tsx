import { useId } from "react";
import { useTranslation } from "react-i18next";
import { cn } from "../lib/utils";
import { Input } from "./ui/input";
import { Label } from "./ui/label";
import { LENGTH_UNITS, joinLength, splitLength } from "../pdfProfileForm";

interface PdfLengthInputProps {
  label?: string;
  value: string;
  onChange: (value: string) => void;
  defaultUnit: string;
  hint?: string;
  testId?: string;
  disabled?: boolean;
}

/**
 * A measurement field that speaks in numbers and units instead of raw LaTeX.
 * Unreadable input stays visible so it can be repaired; the backend remains the
 * authority on whether the document may be saved.
 */
export function PdfLengthInput({
  label,
  value,
  onChange,
  defaultUnit,
  hint,
  testId,
  disabled,
}: PdfLengthInputProps) {
  const { t } = useTranslation();
  const inputId = useId();
  const { amount, unit, valid } = splitLength(value, defaultUnit);
  const units = LENGTH_UNITS.includes(unit as (typeof LENGTH_UNITS)[number])
    ? [...LENGTH_UNITS]
    : [...LENGTH_UNITS, unit];

  return (
    <div className="space-y-1.5">
      {label && <Label htmlFor={inputId}>{label}</Label>}
      <div className="flex gap-2">
        <Input
          id={inputId}
          value={amount}
          onChange={(event) => onChange(joinLength(event.target.value, unit))}
          inputMode="decimal"
          aria-invalid={!valid}
          aria-describedby={!valid ? `${inputId}-error` : undefined}
          className={cn(!valid && "border-destructive focus-visible:ring-destructive")}
          disabled={disabled}
          data-testid={testId}
        />
        <SelectUnit
          value={unit}
          units={units}
          disabled={disabled}
          onChange={(nextUnit) => onChange(joinLength(amount, nextUnit))}
        />
      </div>
      {!valid ? (
        <p id={`${inputId}-error`} className="text-xs text-destructive">
          {t("pdfProfile.editor.lengthError")}
        </p>
      ) : (
        hint && <p className="text-xs text-muted-foreground">{hint}</p>
      )}
    </div>
  );
}

function SelectUnit({
  value,
  units,
  onChange,
  disabled,
}: {
  value: string;
  units: string[];
  onChange: (unit: string) => void;
  disabled?: boolean;
}) {
  return (
    <div className="relative w-24 shrink-0">
      <select
        aria-label="unit"
        value={value}
        onChange={(event) => onChange(event.target.value)}
        disabled={disabled}
        className="flex h-9 w-full appearance-none rounded-md border border-input bg-transparent px-2 pr-7 text-sm shadow-sm focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-50"
      >
        {units.map((unit) => (
          <option key={unit} value={unit}>
            {unit}
          </option>
        ))}
      </select>
      <span className="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 text-xs text-muted-foreground">
        ▾
      </span>
    </div>
  );
}
