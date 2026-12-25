//! Acceptance for the Cover fields editor's custom-row floating remove action,
//! shared labels, and busy lockout under the fielded row shape.

import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { CoverFieldFormattingChoice } from "../bindings";
import {
  CoverVariablesSection,
  type CoverFieldRow,
} from "./CoverVariablesSection";

function formatting(choice: CoverFieldFormattingChoice) {
  return {
    choice,
    markdown: choice !== "literal",
    uppercase: choice === "uppercase",
  };
}

const fields: CoverFieldRow[] = [
  {
    id: "standard-Title",
    name: "Title",
    kind: "standard",
    value: "",
    defaultValue: "Synthetic Title",
    formatting: formatting("literal"),
  },
  {
    id: "custom-1",
    name: "Tagline",
    kind: "custom",
    value: "A quiet harbour",
    defaultValue: "",
    formatting: formatting("uppercase"),
  },
  {
    id: "custom-2",
    name: "Imprint",
    kind: "custom",
    value: "Cartea I",
    defaultValue: "",
    formatting: formatting("literal"),
  },
];

function renderSection(busy = false) {
  const props = {
    fields,
    dirty: false,
    busy,
    error: null,
    onAdd: vi.fn(),
    onSave: vi.fn(),
    onUpdateName: vi.fn(),
    onUpdateValue: vi.fn(),
    onToggleFormatting: vi.fn(),
    onRemove: vi.fn(),
    onOpenFile: vi.fn(),
    onReload: vi.fn(),
  };
  render(<CoverVariablesSection {...props} />);
  return props;
}

describe("CoverVariablesSection floating action acceptance", () => {
  afterEach(cleanup);

  it("keeps the custom trash floating over the value field while standard rows have none", () => {
    renderSection();

    const customRow = screen.getByTestId("cover-field-row-custom-1");
    const remove = screen.getByTestId("cover-field-remove-custom-1");
    const value = screen.getByTestId("cover-field-value-custom-1");

    expect(remove).toHaveAttribute(
      "aria-label",
      "cover.variables.remove Tagline"
    );
    expect(remove).toHaveClass(
      "absolute",
      "right-1",
      "top-1/2",
      "-translate-y-1/2",
      "opacity-0",
      "pointer-events-none",
      "group-hover:opacity-100",
      "group-hover:pointer-events-auto",
      "focus-visible:opacity-100",
      "focus-visible:pointer-events-auto",
      "max-sm:opacity-100",
      "max-sm:pointer-events-auto"
    );
    expect(remove.parentElement).toBe(value.parentElement);
    expect(value).toHaveClass("pr-10");
    expect(within(customRow).getAllByRole("button")).toHaveLength(2);

    const standardRow = screen.getByTestId("cover-field-row-standard-Title");
    expect(
      within(standardRow).queryByTestId(/cover-field-remove/)
    ).not.toBeInTheDocument();
    expect(within(standardRow).getAllByRole("button")).toHaveLength(1);
  });

  it("becomes clickable when the value field is hovered or the trash is focused", async () => {
    const user = userEvent.setup();
    const props = renderSection();

    const value = screen.getByTestId("cover-field-value-custom-1");
    const remove = screen.getByTestId("cover-field-remove-custom-1");

    await user.hover(value.parentElement!);
    await user.click(remove);
    expect(props.onRemove).toHaveBeenCalledWith("custom-1");

    remove.focus();
    expect(remove).toHaveFocus();
    await user.click(remove);
    expect(props.onRemove).toHaveBeenCalledTimes(2);
  });

  it("uses the shared label style and keeps each field labelled", () => {
    renderSection();

    const row = screen.getByTestId("cover-field-row-custom-1");
    const name = screen.getByTestId("cover-field-name-custom-1");
    const value = screen.getByTestId("cover-field-value-custom-1");

    const nameLabel = within(row).getByText("cover.variables.name");
    expect(nameLabel).toHaveClass("text-sm", "font-medium");
    expect(nameLabel).not.toHaveClass("text-xs");
    expect(nameLabel).toHaveAttribute("for", "cover-field-name-custom-1");
    expect(within(row).getByLabelText("cover.variables.name")).toBe(name);

    const valueLabel = within(row).getByText("cover.variables.value");
    expect(valueLabel).toHaveClass("text-sm", "font-medium");
    expect(valueLabel).not.toHaveClass("text-xs");
    expect(valueLabel).toHaveAttribute("for", "cover-field-value-custom-1");
    expect(within(row).getByLabelText("cover.variables.value")).toBe(value);
  });

  it("disables the trash and editing controls while busy", () => {
    renderSection(true);

    expect(screen.getByTestId("cover-field-remove-custom-1")).toBeDisabled();
    expect(screen.getByTestId("cover-field-remove-custom-2")).toBeDisabled();
    expect(screen.getByTestId("cover-field-pencil-standard-Title")).toBeDisabled();
    expect(screen.getByTestId("cover-field-pencil-custom-1")).toBeDisabled();
    expect(screen.getByTestId("cover-field-value-standard-Title")).toBeDisabled();
    expect(screen.getByTestId("cover-field-name-custom-1")).toBeDisabled();
    expect(screen.getByTestId("cover-add-variable")).toBeDisabled();
    expect(screen.getByTestId("cover-save-variables")).toBeDisabled();
  });
});
