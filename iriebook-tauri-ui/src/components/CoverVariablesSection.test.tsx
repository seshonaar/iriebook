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

function renderSection(overrides: {
  busy?: boolean;
  variables?: CoverVariableRow[];
} = {}) {
  const props = {
    variables: overrides.variables ?? variables,
    dirty: false,
    busy: overrides.busy ?? false,
    error: null,
    onAdd: vi.fn(),
    onSave: vi.fn(),
    onUpdate: vi.fn(),
    onRemove: vi.fn(),
    onOpenFile: vi.fn(),
    onReload: vi.fn(),
  };

  render(<CoverVariablesSection {...props} />);
  return props;
}

describe("CoverVariablesSection", () => {
  afterEach(cleanup);

  it("floats a trash icon over the value field and removes that row", async () => {
    const user = userEvent.setup();
    const props = renderSection();

    const row = screen.getByTestId("cover-variable-row-1");
    const value = screen.getByTestId("cover-variable-value-1");
    const remove = screen.getByTestId("cover-variable-remove-1");

    expect(within(row).getByLabelText("cover.variables.value")).toBe(value);
    expect(within(row).getByText("cover.variables.name")).toHaveClass(
      "text-sm",
      "font-medium"
    );
    expect(within(row).getByText("cover.variables.value")).toHaveClass(
      "text-sm",
      "font-medium"
    );
    expect(value.parentElement).toContainElement(remove);
    expect(remove).toHaveClass(
      "absolute",
      "pointer-events-none",
      "opacity-0",
      "group-hover:pointer-events-auto",
      "group-hover:opacity-100"
    );
    expect(remove).toHaveAccessibleName("cover.variables.remove");
    expect(remove.querySelector("svg")).not.toBeNull();

    await user.click(remove);
    expect(props.onRemove).toHaveBeenCalledWith(1);
  });

  it("keeps every value field's trash action independent and disabled while busy", () => {
    renderSection({ busy: true });

    const first = screen.getByTestId("cover-variable-remove-1");
    const second = screen.getByTestId("cover-variable-remove-2");

    expect(first).toBeDisabled();
    expect(second).toBeDisabled();
    expect(first.parentElement).toContainElement(
      screen.getByTestId("cover-variable-value-1")
    );
    expect(second.parentElement).toContainElement(
      screen.getByTestId("cover-variable-value-2")
    );
  });
});
