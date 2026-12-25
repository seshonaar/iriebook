//! Scoped acceptance for the popup ribbon-above-value fine touch:
//! borderless button-styled toolbar above the value textarea, tightened popup
//! padding, no popup description or visible Value label, non-visual textarea
//! aria-label, icon-only switch buttons with aria-checked, active-primary vs
//! inactive-outline treatment, hover tooltips, and retained sr-only names and
//! hint text.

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
    id: "standard-Blurb",
    name: "Blurb",
    kind: "standard",
    value: "",
    defaultValue: "Derived blurb.\nSecond line.",
    formatting: formatting("markdown"),
  },
  {
    id: "custom-1",
    name: "Tagline",
    kind: "custom",
    value: "A quiet harbour",
    defaultValue: "",
    formatting: formatting("uppercase"),
  },
];

function renderSection(overrides: Partial<{ busy: boolean }> = {}) {
  const props = {
    fields,
    dirty: false,
    busy: overrides.busy ?? false,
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

describe("Cover field popup formatting ribbon acceptance", () => {
  afterEach(cleanup);

  it("renders one compact ribbon toolbar above the value textarea with no visible Value label or description", async () => {
    const user = userEvent.setup();
    const { props, view } = renderSection();

    await user.click(screen.getByTestId("cover-field-pencil-custom-1"));
    const popup = screen.getByTestId("cover-field-popup");
    const textarea = screen.getByTestId("cover-field-popup-value");
    const toolbar = screen.getByTestId("cover-field-formatting");
    const done = screen.getByTestId("cover-field-popup-done");

    expect(popup).toHaveClass("gap-2", "p-4");
    expect(textarea.tagName).toBe("TEXTAREA");
    expect(textarea).toHaveAttribute("id", "cover-field-popup-value");
    expect(textarea).toHaveValue("A quiet harbour");
    expect(textarea).toHaveAttribute(
      "placeholder",
      "cover.variables.valuePlaceholder"
    );
    expect(textarea).toHaveAccessibleName("cover.variables.value");
    expect(textarea.parentElement).toBe(popup);
    expect(
      within(popup).queryByText("cover.variables.value")
    ).not.toBeInTheDocument();
    expect(
      popup.querySelector('label[for="cover-field-popup-value"]')
    ).not.toBeInTheDocument();
    expect(
      within(popup).queryByText("cover.variables.editDefaultHint")
    ).not.toBeInTheDocument();
    expect(
      within(popup).queryByText("cover.variables.editHint")
    ).not.toBeInTheDocument();

    const title = within(popup).getByRole("heading");
    expect(
      title.compareDocumentPosition(toolbar) & Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
    expect(
      toolbar.compareDocumentPosition(textarea) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
    expect(
      textarea.compareDocumentPosition(done) & Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();

    expect(toolbar).toHaveAttribute("role", "toolbar");
    expect(toolbar).toHaveAccessibleName("cover.variables.formatting");
    expect(toolbar).toHaveClass("flex", "items-center", "gap-1");
    expect(toolbar).not.toHaveClass(
      "space-y-3",
      "rounded-md",
      "border",
      "bg-background/40",
      "p-3",
      "p-0.5"
    );

    const switches = within(toolbar).getAllByRole("switch");
    expect(switches).toHaveLength(2);
    const markdown = screen.getByTestId("cover-field-popup-markdown");
    const uppercase = screen.getByTestId("cover-field-popup-uppercase");
    expect(markdown.tagName).toBe("BUTTON");
    expect(uppercase.tagName).toBe("BUTTON");
    expect(markdown).toHaveAttribute("aria-checked", "true");
    expect(uppercase).toHaveAttribute("aria-checked", "true");
    expect(markdown).toHaveAccessibleName("cover.variables.markdown");
    expect(uppercase).toHaveAccessibleName("cover.variables.uppercase");
    expect(markdown).toHaveClass("h-7", "w-7", "bg-primary");
    expect(uppercase).toHaveClass("h-7", "w-7", "bg-primary");
    expect(markdown).not.toHaveClass("border");
    expect(uppercase).not.toHaveClass("border");
    expect(markdown).toHaveTextContent("");
    expect(uppercase).toHaveTextContent("");
    const markdownIcon = markdown.querySelector("svg");
    const uppercaseIcon = uppercase.querySelector("svg");
    expect(markdownIcon).toBeInTheDocument();
    expect(uppercaseIcon).toBeInTheDocument();
    expect(markdownIcon).toHaveClass("lucide-asterisk");
    expect(uppercaseIcon).toHaveClass("lucide-case-upper");

    await user.click(markdown);
    expect(props.onToggleFormatting).toHaveBeenCalledWith("custom-1", "markdown");
    await user.click(uppercase);
    expect(props.onToggleFormatting).toHaveBeenCalledWith("custom-1", "uppercase");

    view.rerender(<CoverVariablesSection {...props} busy={true} />);
    expect(screen.getByTestId("cover-field-popup-value")).toBeDisabled();
    expect(screen.getByTestId("cover-field-popup-markdown")).toBeDisabled();
    expect(screen.getByTestId("cover-field-popup-uppercase")).toBeDisabled();
  });

  it("keeps the standard default placeholder and literal switches without popup description text", async () => {
    const user = userEvent.setup();
    renderSection();

    await user.click(screen.getByTestId("cover-field-pencil-standard-Title"));
    const popup = screen.getByTestId("cover-field-popup");
    const textarea = screen.getByTestId("cover-field-popup-value");
    const toolbar = screen.getByTestId("cover-field-formatting");
    expect(textarea).toHaveValue("");
    expect(textarea).toHaveAttribute("placeholder", "Synthetic Title");
    expect(textarea).toHaveAccessibleName("cover.variables.value");
    expect(
      toolbar.compareDocumentPosition(textarea) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
    expect(
      within(popup).queryByText("cover.variables.value")
    ).not.toBeInTheDocument();
    expect(
      within(popup).queryByText("cover.variables.editDefaultHint")
    ).not.toBeInTheDocument();
    expect(
      within(popup).queryByText("cover.variables.editHint")
    ).not.toBeInTheDocument();

    const markdown = screen.getByTestId("cover-field-popup-markdown");
    const uppercase = screen.getByTestId("cover-field-popup-uppercase");
    expect(markdown).toHaveAttribute("aria-checked", "false");
    expect(uppercase).toHaveAttribute("aria-checked", "false");
    expect(markdown).toHaveClass("border", "bg-background");
    expect(uppercase).toHaveClass("border", "bg-background");
    expect(markdown).not.toHaveClass("bg-primary");
    expect(uppercase).not.toHaveClass("bg-primary");
    await user.click(screen.getByTestId("cover-field-popup-done"));

    await user.click(screen.getByTestId("cover-field-pencil-standard-Blurb"));
    expect(
      screen.getByTestId("cover-field-popup-value")
    ).toHaveAttribute("placeholder", "Derived blurb.\nSecond line.");
    expect(
      screen.getByTestId("cover-field-popup-markdown")
    ).toHaveAttribute("aria-checked", "true");
    expect(
      screen.getByTestId("cover-field-popup-uppercase")
    ).toHaveAttribute("aria-checked", "false");
    expect(screen.getByTestId("cover-field-popup-markdown")).toHaveClass(
      "bg-primary"
    );
    expect(screen.getByTestId("cover-field-popup-uppercase")).toHaveClass(
      "border",
      "bg-background"
    );
    expect(screen.getByTestId("cover-field-popup-uppercase")).not.toHaveClass(
      "bg-primary"
    );
  });

  it("keeps toggle names, formatting, and hints as sr-only toolbar text and shows hover tooltips", async () => {
    const user = userEvent.setup();
    renderSection();

    await user.click(screen.getByTestId("cover-field-pencil-standard-Blurb"));
    const toolbar = screen.getByTestId("cover-field-formatting");
    for (const key of [
      "cover.variables.formatting",
      "cover.variables.markdown",
      "cover.variables.uppercase",
      "cover.variables.markdownHint",
      "cover.variables.uppercaseHint",
    ]) {
      expect(within(toolbar).getByText(key)).toHaveClass("sr-only");
    }

    const markdown = screen.getByTestId("cover-field-popup-markdown");
    await user.hover(markdown);
    const markdownTooltip = await screen.findByRole("tooltip");
    expect(markdownTooltip).toHaveTextContent("cover.variables.markdown");
    expect(markdownTooltip).toHaveTextContent("cover.variables.markdownHint");
  });

  it("shows the uppercase tooltip with its name and hint", async () => {
    const user = userEvent.setup();
    renderSection();

    await user.click(screen.getByTestId("cover-field-pencil-standard-Blurb"));
    await user.hover(screen.getByTestId("cover-field-popup-uppercase"));
    const tooltip = await screen.findByRole("tooltip");
    expect(tooltip).toHaveTextContent("cover.variables.uppercase");
    expect(tooltip).toHaveTextContent("cover.variables.uppercaseHint");
  });
});
