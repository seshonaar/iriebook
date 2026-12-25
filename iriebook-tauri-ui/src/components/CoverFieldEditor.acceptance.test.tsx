//! Acceptance for the Cover fields editor presentation contract: standard
//! binding rows with read-only names and watermark defaults, read-only
//! single-line ellipsis previews, the pencil's multiline popup, custom row
//! editing/removal, and locked/repairable states.

import { afterEach, describe, expect, it, vi } from "vitest";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/react";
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
  },
  {
    id: "standard-Series",
    name: "Series",
    kind: "standard",
    value: "Override Series",
    defaultValue: "Synthetic Series",
  },
  {
    id: "standard-Volume",
    name: "Volume",
    kind: "standard",
    value: "",
    defaultValue: "7",
  },
  {
    id: "standard-SideVolume",
    name: "SideVolume",
    kind: "standard",
    value: "",
    defaultValue: "VII",
  },
  {
    id: "standard-Author",
    name: "Author",
    kind: "standard",
    value: "",
    defaultValue: "Synthetic Author",
  },
  {
    id: "standard-Blurb",
    name: "Blurb",
    kind: "standard",
    value: "Line one\nLine two",
    defaultValue: "Derived blurb.\nSecond line.",
  },
  {
    id: "custom-1",
    name: "Tagline",
    kind: "custom",
    value: "A quiet harbour\nat dusk",
    defaultValue: "",
  },
  {
    id: "custom-2",
    name: "Imprint",
    kind: "custom",
    value: "",
    defaultValue: "",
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
    expect(
      screen.getByText("cover.variables.editDefaultHint")
    ).toBeInTheDocument();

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
    expect(screen.getByText("cover.variables.editHint")).toBeInTheDocument();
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

  it("locks editing controls while busy and keeps the repair escape hatch on error", async () => {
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

    const errored = setup({
      error: "cover.yaml is invalid",
      dirty: true,
    });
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
    expect(errored.props.onOpenFile).toHaveBeenCalledTimes(1);
    await user.click(screen.getByTestId("cover-variables-reload"));
    expect(errored.props.onReload).toHaveBeenCalledTimes(1);
  });
});
