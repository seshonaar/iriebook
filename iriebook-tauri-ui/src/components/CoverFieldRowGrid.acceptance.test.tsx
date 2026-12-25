//! Scoped acceptance for the Cover fields property-grid fine touch: one
//! shared two-column header above compact divided rows, screen-reader-only
//! per-row labels that keep input associations, and the empty-state behavior.

import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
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
    id: "standard-Blurb",
    name: "Blurb",
    kind: "standard",
    value: "",
    defaultValue: "Derived blurb.",
    formatting: formatting("markdown"),
  },
  {
    id: "custom-1",
    name: "Tagline",
    kind: "custom",
    value: "A quiet harbour",
    defaultValue: "",
    formatting: formatting("literal"),
  },
];

function renderSection(fieldsToRender: CoverFieldRow[] = fields) {
  const props = {
    fields: fieldsToRender,
    dirty: false,
    busy: false,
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
  const view = render(<CoverVariablesSection {...props} />);
  return { props, view };
}

describe("Cover field property-grid acceptance", () => {
  afterEach(cleanup);

  it("renders one shared header above all compact divided rows in one container", () => {
    renderSection();

    const headers = screen.getAllByTestId("cover-fields-header");
    expect(headers).toHaveLength(1);
    const header = headers[0];
    const headerName = within(header).getByText("cover.variables.name");
    const headerValue = within(header).getByText("cover.variables.value");
    expect(headerName.tagName).toBe("SPAN");
    expect(headerValue.tagName).toBe("SPAN");
    expect(header).toHaveClass(
      "grid",
      "grid-cols-[minmax(0,1fr)_minmax(0,2fr)]",
      "px-2",
      "py-1.5",
      "text-xs",
      "font-medium"
    );

    const rowTestIds = [
      "cover-field-row-standard-Title",
      "cover-field-row-standard-Blurb",
      "cover-field-row-custom-1",
    ];
    const pattern = new RegExp(
      `^(${rowTestIds.join("|")})$`
    );
    const rows = screen.getAllByTestId(pattern);
    expect(rows.map((row) => row.getAttribute("data-testid"))).toEqual(
      rowTestIds
    );
    const grid = header.parentElement!;
    expect(grid).toHaveClass(
      "divide-y",
      "overflow-hidden",
      "rounded-md",
      "border"
    );
    for (const row of rows) {
      expect(row.parentElement).toBe(grid);
      expect(row).toHaveClass(
        "grid",
        "grid-cols-[minmax(0,1fr)_minmax(0,2fr)]",
        "px-2",
        "py-1.5"
      );
      expect(row).not.toHaveClass("rounded", "border");
      expect(
        header.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING
      ).toBeTruthy();
    }
    const titleRow = screen.getByTestId("cover-field-row-standard-Title");
    expect(titleRow).toHaveAttribute("data-field-name", "Title");
    expect(titleRow).toHaveAttribute("data-field-kind", "standard");
    const customRow = screen.getByTestId("cover-field-row-custom-1");
    expect(customRow).toHaveAttribute("data-field-name", "Tagline");
    expect(customRow).toHaveAttribute("data-field-kind", "custom");
  });

  it("keeps every row's labels screen-reader-only while preserving input associations", () => {
    renderSection();

    const rowIds = ["standard-Title", "standard-Blurb", "custom-1"];
    for (const id of rowIds) {
      const row = screen.getByTestId(`cover-field-row-${id}`);
      const nameLabel = within(row).getByText("cover.variables.name");
      const valueLabel = within(row).getByText("cover.variables.value");
      expect(nameLabel.tagName).toBe("LABEL");
      expect(valueLabel.tagName).toBe("LABEL");
      expect(nameLabel).toHaveClass("sr-only");
      expect(valueLabel).toHaveClass("sr-only");
      expect(nameLabel).toHaveAttribute("for", `cover-field-name-${id}`);
      expect(valueLabel).toHaveAttribute("for", `cover-field-value-${id}`);

      const nameInput = screen.getByTestId(`cover-field-name-${id}`);
      const valueInput = screen.getByTestId(`cover-field-value-${id}`);
      expect(within(row).getByLabelText("cover.variables.name")).toBe(
        nameInput
      );
      expect(within(row).getByLabelText("cover.variables.value")).toBe(
        valueInput
      );
    }
  });

  it("shows no shared header or grid while the field list is empty", () => {
    const { props, view } = renderSection([]);

    expect(screen.queryByTestId("cover-fields-header")).not.toBeInTheDocument();
    expect(screen.getByTestId("cover-variables-empty")).toHaveTextContent(
      "cover.variables.empty"
    );
    expect(
      screen.queryAllByTestId(/cover-field-row-/)
    ).toHaveLength(0);

    view.rerender(<CoverVariablesSection {...props} fields={fields} />);
    expect(screen.getByTestId("cover-fields-header")).toBeInTheDocument();
    expect(screen.getAllByTestId(/cover-field-row-/)).toHaveLength(3);

    view.rerender(<CoverVariablesSection {...props} fields={[]} />);
    expect(screen.queryByTestId("cover-fields-header")).not.toBeInTheDocument();
    expect(screen.getByTestId("cover-variables-empty")).toBeInTheDocument();
  });
});
