//! Acceptance for the floating variable remove action over the value field.

import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  CoverVariablesSection,
  type CoverVariableRow,
} from "./CoverVariablesSection";

const variables: CoverVariableRow[] = [
  { id: 1, name: "Tagline", value: "A quiet harbour" },
  { id: 2, name: "VolumeDisplay", value: "Cartea I" },
];

function renderSection(busy = false) {
  const props = {
    variables,
    dirty: false,
    busy,
    error: null,
    onAdd: vi.fn(),
    onSave: vi.fn(),
    onUpdate: vi.fn(),
    onRemove: vi.fn(),
    onOpenFile: vi.fn(),
    onReload: vi.fn(),
  };
  render(
    <CoverVariablesSection
      variables={variables}
      dirty={false}
      busy={busy}
      error={null}
      onAdd={props.onAdd}
      onSave={props.onSave}
      onUpdate={props.onUpdate}
      onRemove={props.onRemove}
      onOpenFile={props.onOpenFile}
      onReload={props.onReload}
    />
  );
  return props;
}

describe("CoverVariablesSection floating action acceptance", () => {
  afterEach(cleanup);

  it("keeps the trash as the row's only button, floating over the value field", () => {
    renderSection();

    const row = screen.getByTestId("cover-variable-row-1");
    const buttons = within(row).getAllByRole("button");
    expect(buttons).toHaveLength(1);

    const remove = buttons[0];
    const value = screen.getByTestId("cover-variable-value-1");

    expect(remove).toHaveAccessibleName("cover.variables.remove");
    expect(remove).toHaveClass(
      "absolute",
      "right-1",
      "top-1",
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
  });

  it("becomes clickable when the value field is hovered or the trash is focused", async () => {
    const user = userEvent.setup();
    const props = renderSection();

    const value = screen.getByTestId("cover-variable-value-1");
    const remove = screen.getByTestId("cover-variable-remove-1");

    await user.hover(value.parentElement!);
    await user.click(remove);
    expect(props.onRemove).toHaveBeenCalledWith(1);

    remove.focus();
    expect(remove).toHaveFocus();
    await user.click(remove);
    expect(props.onRemove).toHaveBeenCalledTimes(2);
  });

  it("uses the shared label style and keeps each field labelled", () => {
    renderSection();

    const row = screen.getByTestId("cover-variable-row-1");
    const name = screen.getByTestId("cover-variable-name-1");
    const value = screen.getByTestId("cover-variable-value-1");

    const nameLabel = within(row).getByText("cover.variables.name");
    expect(nameLabel).toHaveClass("text-sm", "font-medium");
    expect(nameLabel).not.toHaveClass("text-xs");
    expect(nameLabel).toHaveAttribute("for", "cover-variable-name-1");
    expect(within(row).getByLabelText("cover.variables.name")).toBe(name);

    const valueLabel = within(row).getByText("cover.variables.value");
    expect(valueLabel).toHaveClass("text-sm", "font-medium");
    expect(valueLabel).not.toHaveClass("text-xs");
    expect(valueLabel).toHaveAttribute("for", "cover-variable-value-1");
    expect(within(row).getByLabelText("cover.variables.value")).toBe(value);
  });

  it("disables the trash while busy", () => {
    renderSection(true);

    expect(screen.getByTestId("cover-variable-remove-1")).toBeDisabled();
    expect(screen.getByTestId("cover-variable-remove-2")).toBeDisabled();
  });
});
