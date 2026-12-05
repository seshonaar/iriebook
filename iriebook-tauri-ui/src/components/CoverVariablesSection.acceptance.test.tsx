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

  it("disables the trash while busy", () => {
    renderSection(true);

    expect(screen.getByTestId("cover-variable-remove-1")).toBeDisabled();
    expect(screen.getByTestId("cover-variable-remove-2")).toBeDisabled();
  });
});
