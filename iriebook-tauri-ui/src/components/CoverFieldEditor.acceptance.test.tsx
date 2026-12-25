//! Acceptance for the Cover fields editor presentation contract: standard
//! binding rows with read-only names and watermark defaults, read-only
//! single-line ellipsis previews, the pencil's multiline popup with core-owned
//! Markdown/Uppercase switches, custom row editing/removal, and locked or
//! repairable states.

import { afterEach, describe, expect, it, vi } from "vitest";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/react";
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
    id: "standard-Series",
    name: "Series",
    kind: "standard",
    value: "Override Series",
    defaultValue: "Synthetic Series",
    formatting: formatting("uppercase"),
  },
  {
    id: "standard-Volume",
    name: "Volume",
    kind: "standard",
    value: "",
    defaultValue: "7",
    formatting: formatting("lowercase"),
  },
  {
    id: "standard-SideVolume",
    name: "SideVolume",
    kind: "standard",
    value: "",
    defaultValue: "VII",
    formatting: formatting("capitalize"),
  },
  {
    id: "standard-Author",
    name: "Author",
    kind: "standard",
    value: "",
    defaultValue: "Synthetic Author",
    formatting: formatting("literal"),
  },
  {
    id: "standard-Blurb",
    name: "Blurb",
    kind: "standard",
    value: "Line one\nLine two",
    defaultValue: "Derived blurb.\nSecond line.",
    formatting: formatting("markdown"),
  },
  {
    id: "custom-1",
    name: "Tagline",
    kind: "custom",
    value: "A quiet harbour\nat dusk",
    defaultValue: "",
    formatting: formatting("uppercase"),
  },
  {
    id: "custom-2",
    name: "Imprint",
    kind: "custom",
    value: "",
    defaultValue: "",
    formatting: formatting("literal"),
  },
];

function setup(
  overrides: Partial<{
    fields: CoverFieldRow[];
    dirty: boolean;
    busy: boolean;
    error: string | null;
  }> = {}
) {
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
  const view = render(<CoverVariablesSection {...props} />);
  return { props, view };
}

describe("Cover fields editor acceptance", () => {
  afterEach(cleanup);

  it("renders standard rows read-only with ellipsis previews and watermark defaults and no trash or reset", () => {
    setup();

    const section = screen.getByTestId("cover-fields");
    expect(section).toHaveAttribute("data-dirty", "false");
    expect(
      within(section)
        .getAllByTestId(/cover-field-row-/)
        .map((row) => row.getAttribute("data-testid"))
    ).toEqual([
      "cover-field-row-standard-Title",
      "cover-field-row-standard-Series",
      "cover-field-row-standard-Volume",
      "cover-field-row-standard-SideVolume",
      "cover-field-row-standard-Author",
      "cover-field-row-standard-Blurb",
      "cover-field-row-custom-1",
      "cover-field-row-custom-2",
    ]);

    const expectedDefaults: Array<[string, string, string, string]> = [
      ["Title", "", "Synthetic Title", "Synthetic Title"],
      ["Series", "Override Series", "Synthetic Series", "Override Series"],
      ["Volume", "", "7", "7"],
      ["SideVolume", "", "VII", "VII"],
      ["Author", "", "Synthetic Author", "Synthetic Author"],
      [
        "Blurb",
        "Line one Line two",
        "Derived blurb. Second line.",
        "Line one\nLine two",
      ],
    ];
    for (const [name, value, placeholder, title] of expectedDefaults) {
      const row = screen.getByTestId(`cover-field-row-standard-${name}`);
      expect(row).toHaveAttribute("data-field-kind", "standard");
      expect(row).toHaveAttribute("data-field-name", name);

      const nameInput = screen.getByTestId(`cover-field-name-standard-${name}`);
      expect(nameInput.tagName).toBe("INPUT");
      expect(nameInput).toHaveValue(name);
      expect(nameInput).toHaveAttribute("readonly");

      const valueInput = screen.getByTestId(`cover-field-value-standard-${name}`);
      expect(valueInput.tagName).toBe("INPUT");
      expect(valueInput).toHaveValue(value);
      expect(valueInput).toHaveAttribute("readonly");
      expect(valueInput).toHaveAttribute("placeholder", placeholder);
      expect(valueInput).toHaveAttribute("title", title);
      expect(valueInput).toHaveClass("truncate", "text-ellipsis");

      expect(
        within(row).queryByTestId(/cover-field-remove/)
      ).not.toBeInTheDocument();
      expect(
        within(row).queryByRole("button", { name: /reset/i })
      ).not.toBeInTheDocument();
      const buttons = within(row).getAllByRole("button");
      expect(buttons).toHaveLength(1);
      expect(buttons[0]).toBe(
        screen.getByTestId(`cover-field-pencil-standard-${name}`)
      );
      expect(buttons[0]).toHaveAccessibleName(
        `cover.variables.edit ${name}`
      );
    }

    const taglineRow = screen.getByTestId("cover-field-row-custom-1");
    expect(taglineRow).toHaveAttribute("data-field-kind", "custom");
    const taglineName = screen.getByTestId("cover-field-name-custom-1");
    expect(taglineName).not.toHaveAttribute("readonly");
    expect(taglineName).toHaveValue("Tagline");
    const taglineValue = screen.getByTestId("cover-field-value-custom-1");
    expect(taglineValue.tagName).toBe("INPUT");
    expect(taglineValue).toHaveAttribute("readonly");
    expect(taglineValue).toHaveValue("A quiet harbour at dusk");
    expect(taglineValue).toHaveAttribute(
      "placeholder",
      "cover.variables.valuePlaceholder"
    );
    expect(taglineValue).toHaveClass("truncate", "text-ellipsis", "pr-10");
    expect(within(taglineRow).getAllByRole("button")).toHaveLength(2);

    const imprintRow = screen.getByTestId("cover-field-row-custom-2");
    expect(
      screen.getByTestId("cover-field-name-custom-2")
    ).toHaveValue("Imprint");
    const imprintValue = screen.getByTestId("cover-field-value-custom-2");
    expect(imprintValue).toHaveValue("");
    expect(imprintValue).toHaveAttribute(
      "placeholder",
      "cover.variables.valuePlaceholder"
    );
    expect(within(imprintRow).getAllByRole("button")).toHaveLength(2);

    expect(screen.getByTestId("cover-add-variable")).toBeEnabled();
    expect(screen.getByTestId("cover-save-variables")).toBeDisabled();
    expect(screen.queryByTestId("cover-variables-dirty")).not.toBeInTheDocument();
  });

  it("opens a multiline popup from the pencil and passes raw newlines while previews stay single-line", async () => {
    const user = userEvent.setup();
    const { props } = setup();

    await user.click(screen.getByTestId("cover-field-pencil-standard-Blurb"));
    expect(screen.getByTestId("cover-field-popup")).toBeInTheDocument();
    const textarea = screen.getByTestId("cover-field-popup-value");
    expect(textarea.tagName).toBe("TEXTAREA");
    expect(textarea).toHaveValue("Line one\nLine two");
    expect(textarea).toHaveAttribute(
      "placeholder",
      "Derived blurb.\nSecond line."
    );
    const popup = screen.getByTestId("cover-field-popup");
    expect(
      within(popup).queryByText("cover.variables.editDefaultHint")
    ).not.toBeInTheDocument();
    expect(
      within(popup).queryByText("cover.variables.editHint")
    ).not.toBeInTheDocument();
    expect(
      within(popup).queryByText("cover.variables.value")
    ).not.toBeInTheDocument();
    expect(textarea).toHaveAccessibleName("cover.variables.value");

    fireEvent.change(textarea, {
      target: { value: "Override line one\nOverride line two" },
    });
    expect(props.onUpdateValue).toHaveBeenCalledWith(
      "standard-Blurb",
      "Override line one\nOverride line two"
    );
    expect(props.onSave).not.toHaveBeenCalled();
    expect(props.onAdd).not.toHaveBeenCalled();

    await user.click(screen.getByTestId("cover-field-popup-done"));
    expect(screen.queryByTestId("cover-field-popup")).not.toBeInTheDocument();

    await user.click(screen.getByTestId("cover-field-pencil-standard-Title"));
    expect(screen.getByTestId("cover-field-popup-value")).toHaveValue("");
    expect(screen.getByTestId("cover-field-popup-value")).toHaveAttribute(
      "placeholder",
      "Synthetic Title"
    );
    await user.click(screen.getByTestId("cover-field-popup-done"));

    await user.click(screen.getByTestId("cover-field-pencil-custom-1"));
    const customTextarea = screen.getByTestId("cover-field-popup-value");
    expect(customTextarea).toHaveValue("A quiet harbour\nat dusk");
    expect(customTextarea).toHaveAttribute(
      "placeholder",
      "cover.variables.valuePlaceholder"
    );
    const customPopup = screen.getByTestId("cover-field-popup");
    expect(
      within(customPopup).queryByText("cover.variables.editHint")
    ).not.toBeInTheDocument();
    expect(
      within(customPopup).queryByText("cover.variables.editDefaultHint")
    ).not.toBeInTheDocument();
    expect(customTextarea).toHaveAccessibleName("cover.variables.value");
    fireEvent.change(customTextarea, {
      target: { value: "Tagline one\nTagline two" },
    });
    expect(props.onUpdateValue).toHaveBeenCalledWith(
      "custom-1",
      "Tagline one\nTagline two"
    );
    await user.click(screen.getByTestId("cover-field-popup-done"));
    expect(screen.queryByTestId("cover-field-popup")).not.toBeInTheDocument();
  });

  it("shows core-owned Markdown and Uppercase switches and reports toggle intents", async () => {
    const user = userEvent.setup();
    const { props, view } = setup();

    await user.click(screen.getByTestId("cover-field-pencil-standard-Title"));
    const panel = screen.getByTestId("cover-field-formatting");
    expect(panel).toHaveTextContent("cover.variables.formatting");
    expect(panel).toHaveTextContent("cover.variables.markdownHint");
    expect(panel).toHaveTextContent("cover.variables.uppercaseHint");
    const markdown = screen.getByTestId("cover-field-popup-markdown");
    const uppercase = screen.getByTestId("cover-field-popup-uppercase");
    expect(markdown).toHaveAttribute("role", "switch");
    expect(uppercase).toHaveAttribute("role", "switch");
    expect(markdown).toHaveAccessibleName("cover.variables.markdown");
    expect(uppercase).toHaveAccessibleName("cover.variables.uppercase");
    expect(markdown).not.toBeChecked();
    expect(uppercase).not.toBeChecked();

    await user.click(markdown);
    expect(props.onToggleFormatting).toHaveBeenCalledWith(
      "standard-Title",
      "markdown"
    );
    await user.click(uppercase);
    expect(props.onToggleFormatting).toHaveBeenCalledWith(
      "standard-Title",
      "uppercase"
    );

    // Presentation reflects the core-returned view, including the coupled
    // Markdown+Uppercase state; it never derives it locally.
    view.rerender(
      <CoverVariablesSection
        {...props}
        fields={fields.map((field) =>
          field.id === "standard-Title"
            ? { ...field, formatting: formatting("uppercase") }
            : field
        )}
      />
    );
    expect(screen.getByTestId("cover-field-popup-markdown")).toBeChecked();
    expect(screen.getByTestId("cover-field-popup-uppercase")).toBeChecked();

    // Lowercase/capitalize views keep Uppercase off while Markdown is on.
    await user.click(screen.getByTestId("cover-field-popup-done"));
    await user.click(screen.getByTestId("cover-field-pencil-standard-Volume"));
    expect(screen.getByTestId("cover-field-popup-markdown")).toBeChecked();
    expect(screen.getByTestId("cover-field-popup-uppercase")).not.toBeChecked();
    await user.click(screen.getByTestId("cover-field-popup-done"));

    await user.click(screen.getByTestId("cover-field-pencil-custom-1"));
    expect(screen.getByTestId("cover-field-popup-markdown")).toBeChecked();
    expect(screen.getByTestId("cover-field-popup-uppercase")).toBeChecked();
    await user.click(screen.getByTestId("cover-field-popup-uppercase"));
    expect(props.onToggleFormatting).toHaveBeenCalledWith(
      "custom-1",
      "uppercase"
    );
    await user.click(screen.getByTestId("cover-field-popup-markdown"));
    expect(props.onToggleFormatting).toHaveBeenCalledWith(
      "custom-1",
      "markdown"
    );
  });

  it("edits custom names, removes custom rows, adds rows, and reflects dirty save state", async () => {
    const user = userEvent.setup();
    const { props, view } = setup();

    await user.click(screen.getByTestId("cover-add-variable"));
    expect(props.onAdd).toHaveBeenCalledTimes(1);

    const customName = screen.getByTestId("cover-field-name-custom-1");
    fireEvent.change(customName, { target: { value: "Subtitle" } });
    expect(props.onUpdateName).toHaveBeenCalledWith("custom-1", "Subtitle");
    expect(props.onUpdateName).not.toHaveBeenCalledWith(
      expect.stringMatching(/standard-/),
      expect.anything()
    );

    await user.click(screen.getByTestId("cover-field-remove-custom-1"));
    expect(props.onRemove).toHaveBeenCalledWith("custom-1");

    const fieldsWithBlankRow: CoverFieldRow[] = [
      ...fields,
      {
        id: "custom-9",
        name: "",
        kind: "custom",
        value: "",
        defaultValue: "",
        formatting: formatting("literal"),
      },
    ];
    view.rerender(
      <CoverVariablesSection
        {...props}
        fields={fieldsWithBlankRow}
        dirty={true}
      />
    );
    expect(screen.getByTestId("cover-variables-dirty")).toHaveTextContent(
      "cover.variables.dirty"
    );
    expect(screen.getByTestId("cover-fields")).toHaveAttribute(
      "data-dirty",
      "true"
    );
    expect(screen.getByTestId("cover-field-name-custom-9")).toHaveAttribute(
      "placeholder",
      "cover.variables.namePlaceholder"
    );
    expect(screen.getByTestId("cover-save-variables")).toBeEnabled();
    await user.click(screen.getByTestId("cover-save-variables"));
    expect(props.onSave).toHaveBeenCalledTimes(1);
  });

  it("locks editing controls and switches while busy or invalid and keeps the repair escape hatch", async () => {
    const user = userEvent.setup();
    const busy = setup({ busy: true, dirty: true });
    expect(screen.getByTestId("cover-variables-dirty")).toBeInTheDocument();
    expect(screen.getByTestId("cover-add-variable")).toBeDisabled();
    expect(screen.getByTestId("cover-save-variables")).toBeDisabled();
    for (const pencil of screen.getAllByTestId(/cover-field-pencil-/)) {
      expect(pencil).toBeDisabled();
    }
    for (const value of screen.getAllByTestId(/cover-field-value-/)) {
      expect(value).toBeDisabled();
    }
    expect(screen.getByTestId("cover-field-name-standard-Title")).toHaveAttribute(
      "readonly"
    );
    expect(screen.getByTestId("cover-field-name-standard-Title")).toBeDisabled();
    expect(screen.getByTestId("cover-field-name-custom-1")).toBeDisabled();
    expect(screen.getByTestId("cover-field-remove-custom-1")).toBeDisabled();
    expect(busy.props.onSave).not.toHaveBeenCalled();
    cleanup();

    const active = setup();
    await user.click(screen.getByTestId("cover-field-pencil-standard-Title"));
    active.view.rerender(
      <CoverVariablesSection
        {...active.props}
        dirty={true}
        busy={true}
      />
    );
    expect(screen.getByTestId("cover-field-popup-value")).toBeDisabled();
    expect(screen.getByTestId("cover-field-popup-markdown")).toBeDisabled();
    expect(screen.getByTestId("cover-field-popup-uppercase")).toBeDisabled();
    await user.click(screen.getByTestId("cover-field-popup-done"));

    active.view.rerender(
      <CoverVariablesSection
        {...active.props}
        dirty={true}
        error="cover.yaml is invalid"
      />
    );
    expect(screen.getByTestId("cover-variables-error")).toHaveTextContent(
      "cover.yaml is invalid"
    );
    expect(screen.getByTestId("cover-variables-error")).toHaveAttribute(
      "role",
      "alert"
    );
    expect(screen.getByTestId("cover-add-variable")).toBeDisabled();
    expect(screen.getByTestId("cover-save-variables")).toBeDisabled();
    for (const pencil of screen.getAllByTestId(/cover-field-pencil-/)) {
      expect(pencil).toBeDisabled();
    }
    expect(screen.getByTestId("cover-field-value-standard-Title")).toBeDisabled();
    expect(screen.getByTestId("cover-field-name-custom-1")).toBeDisabled();
    expect(screen.getByTestId("cover-field-remove-custom-1")).toBeDisabled();

    await user.click(screen.getByTestId("cover-variables-open"));
    expect(active.props.onOpenFile).toHaveBeenCalledTimes(1);
    await user.click(screen.getByTestId("cover-variables-reload"));
    expect(active.props.onReload).toHaveBeenCalledTimes(1);
  });
});
