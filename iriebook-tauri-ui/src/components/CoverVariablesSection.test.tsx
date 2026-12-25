import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  CoverVariablesSection,
  type CoverFieldRow,
} from "./CoverVariablesSection";

const fields: CoverFieldRow[] = [
  {
    id: "standard-Title",
    name: "Title",
    kind: "standard",
    value: "",
    defaultValue: "Synthetic Title",
    formatting: { choice: "literal", markdown: false, uppercase: false },
  },
  {
    id: "standard-Author",
    name: "Author",
    kind: "standard",
    value: "",
    defaultValue: "Synthetic Author",
    formatting: { choice: "literal", markdown: false, uppercase: false },
  },
  {
    id: "custom-1",
    name: "Tagline",
    kind: "custom",
    value: "A quiet harbour",
    defaultValue: "",
    formatting: { choice: "markdown", markdown: true, uppercase: false },
  },
];

function renderSection(overrides: {
  busy?: boolean;
  error?: string | null;
  dirty?: boolean;
  fields?: CoverFieldRow[];
} = {}) {
  const props = {
    fields: overrides.fields ?? fields,
    dirty: overrides.dirty ?? false,
    busy: overrides.busy ?? false,
    error: overrides.error ?? null,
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

describe("CoverVariablesSection", () => {
  afterEach(cleanup);

  it("shows one shared column header and keeps per-row labels screen-reader only", () => {
    renderSection();

    const header = screen.getByTestId("cover-fields-header");
    expect(within(header).getByText("cover.variables.name")).toBeInTheDocument();
    expect(within(header).getByText("cover.variables.value")).toBeInTheDocument();
    expect(screen.getAllByTestId("cover-fields-header")).toHaveLength(1);

    const row = screen.getByTestId("cover-field-row-standard-Title");
    expect(within(row).getByText("cover.variables.name")).toHaveClass("sr-only");
    expect(within(row).getByText("cover.variables.value")).toHaveClass("sr-only");
  });

  it("shows standard rows with read-only names, default watermarks and no trash", () => {
    renderSection();

    const row = screen.getByTestId("cover-field-row-standard-Title");
    expect(row).toHaveAttribute("data-field-kind", "standard");
    expect(row).toHaveAttribute("data-field-name", "Title");
    const name = screen.getByTestId("cover-field-name-standard-Title");
    const value = screen.getByTestId("cover-field-value-standard-Title");
    expect(name.tagName).toBe("INPUT");
    expect(name).toHaveValue("Title");
    expect(name).toHaveAttribute("readonly");
    expect(value.tagName).toBe("INPUT");
    expect(value).toHaveAttribute("readonly");
    expect(value).toHaveValue("");
    expect(value).toHaveAttribute("placeholder", "Synthetic Title");
    expect(value).toHaveClass("truncate", "text-ellipsis");
    expect(within(row).queryByTestId(/cover-field-remove/)).not.toBeInTheDocument();
    const buttons = within(row).getAllByRole("button");
    expect(buttons).toHaveLength(1);
    expect(buttons[0]).toHaveAccessibleName("cover.variables.edit Title");
  });

  it("opens a multiline popup from the pencil and edits the value", async () => {
    const user = userEvent.setup();
    const props = renderSection();

    await user.click(screen.getByTestId("cover-field-pencil-standard-Title"));
    expect(screen.getByTestId("cover-field-popup")).toBeInTheDocument();
    const textarea = screen.getByTestId("cover-field-popup-value");
    expect(textarea.tagName).toBe("TEXTAREA");
    expect(textarea).toHaveValue("");
    expect(textarea).toHaveAttribute("placeholder", "Synthetic Title");
    expect(screen.getByTestId("cover-field-popup-markdown")).not.toBeChecked();
    expect(screen.getByTestId("cover-field-popup-uppercase")).not.toBeChecked();
    const popup = screen.getByTestId("cover-field-popup");
    expect(popup).toHaveClass("gap-2", "p-4");
    expect(within(popup).queryByText("cover.variables.value")).not.toBeInTheDocument();
    expect(
      within(popup).queryByText("cover.variables.editDefaultHint")
    ).not.toBeInTheDocument();
    expect(
      within(popup).queryByText("cover.variables.editHint")
    ).not.toBeInTheDocument();
    expect(textarea).toHaveAccessibleName("cover.variables.value");
    const toolbar = screen.getByTestId("cover-field-formatting");
    expect(
      toolbar.compareDocumentPosition(textarea) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
    expect(toolbar).toHaveClass("gap-1");
    expect(toolbar).not.toHaveClass("border", "bg-background/40");

    fireEvent.change(textarea, {
      target: { value: "Override line one\nOverride line two" },
    });
    expect(props.onUpdateValue).toHaveBeenCalledWith(
      "standard-Title",
      "Override line one\nOverride line two"
    );

    await user.click(screen.getByTestId("cover-field-popup-done"));
    expect(screen.queryByTestId("cover-field-popup")).not.toBeInTheDocument();
  });

  it("keeps custom names editable and custom rows removable and pencil-editable", async () => {
    const user = userEvent.setup();
    const props = renderSection();

    const row = screen.getByTestId("cover-field-row-custom-1");
    const name = screen.getByTestId("cover-field-name-custom-1");
    const value = screen.getByTestId("cover-field-value-custom-1");
    const remove = screen.getByTestId("cover-field-remove-custom-1");
    const pencil = screen.getByTestId("cover-field-pencil-custom-1");

    expect(name).not.toHaveAttribute("readonly");
    expect(name).toHaveValue("Tagline");
    expect(value).toHaveAttribute("readonly");
    expect(value).toHaveValue("A quiet harbour");
    expect(value).toHaveAttribute("placeholder", "cover.variables.valuePlaceholder");
    expect(within(row).getAllByRole("button")).toHaveLength(2);
    expect(remove.parentElement).toBe(value.parentElement);
    expect(remove).toHaveClass(
      "absolute",
      "pointer-events-none",
      "opacity-0",
      "group-hover:pointer-events-auto",
      "group-hover:opacity-100",
      "focus-visible:pointer-events-auto",
      "max-sm:pointer-events-auto"
    );
    expect(value).toHaveClass("pr-10");

    fireEvent.change(name, { target: { value: "Imprint" } });
    expect(props.onUpdateName).toHaveBeenCalledWith("custom-1", "Imprint");

    await user.click(remove);
    expect(props.onRemove).toHaveBeenCalledWith("custom-1");

    await user.click(pencil);
    expect(screen.getByTestId("cover-field-popup-value")).toHaveValue(
      "A quiet harbour"
    );
  });

  it("shows Markdown and Uppercase switches in the popup and reports toggle intents", async () => {
    const user = userEvent.setup();
    const props = renderSection();

    await user.click(screen.getByTestId("cover-field-pencil-custom-1"));
    const toolbar = screen.getByTestId("cover-field-formatting");
    const markdown = screen.getByTestId("cover-field-popup-markdown");
    const uppercase = screen.getByTestId("cover-field-popup-uppercase");
    expect(toolbar).toHaveAttribute("role", "toolbar");
    expect(toolbar).toHaveAccessibleName("cover.variables.formatting");
    expect(within(toolbar).getAllByRole("switch")).toHaveLength(2);
    expect(within(toolbar).getByText("cover.variables.markdown")).toHaveClass(
      "sr-only"
    );
    expect(within(toolbar).getByText("cover.variables.uppercase")).toHaveClass(
      "sr-only"
    );
    expect(markdown).toHaveAttribute("role", "switch");
    expect(uppercase).toHaveAttribute("role", "switch");
    expect(markdown).toHaveClass("h-7", "w-7", "bg-primary");
    expect(uppercase).toHaveClass("h-7", "w-7", "border", "bg-background");
    expect(uppercase).not.toHaveClass("bg-primary");
    expect(markdown.querySelector("svg")).toBeInTheDocument();
    expect(markdown).toHaveTextContent("");
    expect(markdown).toBeChecked();
    expect(uppercase).not.toBeChecked();

    await user.hover(markdown);
    const tooltip = await screen.findByRole("tooltip");
    expect(tooltip).toHaveTextContent("cover.variables.markdown");
    expect(tooltip).toHaveTextContent("cover.variables.markdownHint");
    await user.unhover(markdown);

    await user.click(markdown);
    expect(props.onToggleFormatting).toHaveBeenCalledWith("custom-1", "markdown");
    await user.click(uppercase);
    expect(props.onToggleFormatting).toHaveBeenCalledWith("custom-1", "uppercase");
  });

  it("disables editing controls while busy and offers the repair escape hatch on error", async () => {
    const user = userEvent.setup();
    const props = renderSection({ error: "cover.yaml is invalid", dirty: true });

    expect(screen.getByTestId("cover-variables-error")).toHaveTextContent(
      "cover.yaml is invalid"
    );
    expect(screen.getByTestId("cover-add-variable")).toBeDisabled();
    expect(screen.getByTestId("cover-save-variables")).toBeDisabled();
    expect(screen.getByTestId("cover-field-pencil-standard-Title")).toBeDisabled();
    expect(screen.getByTestId("cover-field-value-standard-Title")).toBeDisabled();
    expect(screen.getByTestId("cover-field-name-custom-1")).toBeDisabled();
    expect(screen.getByTestId("cover-field-remove-custom-1")).toBeDisabled();

    await user.click(screen.getByTestId("cover-variables-open"));
    expect(props.onOpenFile).toHaveBeenCalled();
  });
});
