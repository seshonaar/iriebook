import * as React from "react";
import * as PopoverPrimitive from "@radix-ui/react-popover";
import { Command } from "cmdk";
import { Check, ChevronDown } from "lucide-react";

import { cn } from "../../lib/utils";

/**
 * Searchable select for long option sets. One control filters and selects: the popover
 * portals the list, keeps it within the viewport and scrolls internally while typing narrows
 * the options in place.
 */
export interface ComboboxOption {
  value: string;
  label: React.ReactNode;
  hint?: React.ReactNode;
  keywords?: string[];
  disabled?: boolean;
}

export interface ComboboxProps {
  id?: string;
  value: string;
  onSelect: (value: string) => void;
  options: readonly ComboboxOption[];
  placeholder?: string;
  searchPlaceholder?: string;
  searchLabel?: string;
  emptyMessage?: string;
  disabled?: boolean;
  className?: string;
  title?: string;
  "aria-label"?: string;
  "data-testid"?: string;
}

const Combobox = ({
  id,
  value,
  onSelect,
  options,
  placeholder,
  searchPlaceholder,
  searchLabel,
  emptyMessage,
  disabled,
  className,
  title,
  "aria-label": ariaLabel,
  "data-testid": dataTestId,
}: ComboboxProps) => {
  const [open, setOpen] = React.useState(false);
  const selected = options.find((option) => option.value === value);

  return (
    <PopoverPrimitive.Root open={open} onOpenChange={setOpen}>
      <PopoverPrimitive.Trigger asChild>
        <button
          id={id}
          type="button"
          role="combobox"
          title={title}
          aria-label={ariaLabel}
          aria-expanded={open}
          aria-haspopup="listbox"
          data-testid={dataTestId}
          disabled={disabled}
          className={cn(
            "flex h-9 w-full cursor-pointer items-center justify-between gap-2 rounded-md border border-input bg-background px-3 py-1 text-left text-sm shadow-sm ring-offset-background focus:outline-none focus:ring-1 focus:ring-ring disabled:cursor-not-allowed disabled:opacity-50",
            className
          )}
        >
          <span className={cn("truncate", !selected && !value && "text-muted-foreground")}>
            {selected ? selected.label : value || placeholder}
          </span>
          <ChevronDown aria-hidden="true" className="h-4 w-4 shrink-0 opacity-50" />
        </button>
      </PopoverPrimitive.Trigger>
      <PopoverPrimitive.Portal>
        <PopoverPrimitive.Content
          align="start"
          sideOffset={4}
          collisionPadding={8}
          className="z-50 w-[var(--radix-popover-trigger-width)] min-w-[18rem] max-w-[min(32rem,calc(100vw-2rem))] overflow-hidden rounded-md border bg-popover text-popover-foreground shadow-md outline-none"
        >
          <Command label={searchLabel ?? searchPlaceholder ?? ""} shouldFilter>
            <div className="flex items-center border-b px-2">
              <Command.Input
                placeholder={searchPlaceholder}
                className="h-9 w-full bg-transparent text-sm outline-none placeholder:text-muted-foreground"
              />
            </div>
            <Command.List className="max-h-[min(60vh,18rem)] overflow-y-auto p-1">
              <Command.Empty className="py-4 text-center text-sm text-muted-foreground">
                {emptyMessage}
              </Command.Empty>
              {options.map((option) => (
                <Command.Item
                  key={option.value}
                  value={option.value}
                  keywords={option.keywords}
                  disabled={option.disabled}
                  onSelect={() => {
                    onSelect(option.value);
                    setOpen(false);
                  }}
                  className="relative flex cursor-pointer select-none items-center gap-2 rounded-sm px-2 py-1.5 text-sm outline-none data-[selected=true]:bg-accent data-[selected=true]:text-accent-foreground data-[disabled=true]:pointer-events-none data-[disabled=true]:opacity-50"
                >
                  <span className="min-w-0 flex-1 truncate">{option.label}</span>
                  {option.hint && (
                    <span className="shrink-0 text-xs text-muted-foreground">{option.hint}</span>
                  )}
                  {option.value === value && (
                    <Check aria-hidden="true" className="h-4 w-4 shrink-0" />
                  )}
                </Command.Item>
              ))}
            </Command.List>
          </Command>
        </PopoverPrimitive.Content>
      </PopoverPrimitive.Portal>
    </PopoverPrimitive.Root>
  );
};

export { Combobox };
