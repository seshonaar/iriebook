import { useId } from "react";
import { useTranslation } from "react-i18next";
import { cn } from "../lib/utils";
import { Input } from "./ui/input";
import { Label } from "./ui/label";
import { Select } from "./ui/select";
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
    <Select
      aria-label="unit"
      value={value}
      onChange={onChange}
      disabled={disabled}
      className="h-9 w-24 shrink-0 px-2"
      options={units.map((unit) => ({ value: unit, label: unit }))}
    />
  );
}
