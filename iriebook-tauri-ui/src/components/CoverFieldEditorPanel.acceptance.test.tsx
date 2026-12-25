//! Acceptance for the Cover tab field editor integrated into `CoverPanel`:
//! core rows, defaults, and formatting views reach the panel; the pencil popup
//! edits multiline values and core-owned Markdown/Uppercase switches whose
//! returned views drive the switches and save payload; custom rows add/remove;
//! blank standards revert; invalid files repair and reload; and saves lock the
//! editor while in flight.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CoverPanel } from "./CoverPanel";
import {
  commands,
  type CoverFieldFormattingChoice,
  type CoverFieldRowView,
  type CoverPanelState,
} from "../bindings";

const mockedCommands = vi.mocked(commands);

function formatting(choice: CoverFieldFormattingChoice) {
  return {
    choice,
    markdown: choice !== "literal",
    uppercase: choice === "uppercase",
  };
}

function standardFields(
  overrides: Record<string, string> = {},
  choices: Partial<Record<string, CoverFieldFormattingChoice>> = {}
): CoverFieldRowView[] {
  const defaults: Array<[string, string, CoverFieldFormattingChoice]> = [
    ["Title", "Synthetic Title", "literal"],
    ["Series", "Synthetic Series", "literal"],
    ["Volume", "7", "literal"],
    ["SideVolume", "VII", "literal"],
    ["Author", "Synthetic Author", "literal"],
    ["Blurb", "Derived blurb.\nSecond line.", "markdown"],
  ];
  return defaults.map(([name, defaultValue, defaultChoice]) => ({
    name,
    kind: "standard" as const,
    value: overrides[name] ?? "",
    default_value: defaultValue,
    formatting: formatting(choices[name] ?? defaultChoice),
  }));
}

function customRows(
  rows: Array<[string, string, CoverFieldFormattingChoice?]>
): CoverFieldRowView[] {
  return rows.map(([name, value, choice]) => ({
    name,
    kind: "custom" as const,
    value,
    default_value: "",
    formatting: formatting(choice ?? "literal"),
  }));
}

function panelState(
  fields: CoverFieldRowView[],
  overrides: Partial<CoverPanelState> = {}
): CoverPanelState {
  return {
    design: {
      name: "canonical",
      sha256: "a".repeat(64),
      current_sha256: "a".repeat(64),
      stale: false,
      present: true,
      problem: null,
    },
    setup: {
      binding: "perfect_bound",
      printer: "Synthetic Printer",
      interior_paper: "Cream 80gsm",
      cover_stock: "Matte 300gsm",
      cover_finish: "Matte",
      trim_width_mm: 152.4,
      trim_height_mm: 228.6,
      bleed_mm: 3.175,
      bleed_uniform: true,
      fold_safety_mm: 5,
      minimum_spine_lettering_mm: 6.35,
      spine_mode: "given",
      spine_width_mm: 19.05,
      thickness_per_page_mm: null,
      leaf_caliper_mm: null,
      allowance_mm: null,
      page_count: 320,
      use_front_artwork_on_wrap: false,
    },
    artwork: {
      front: null,
      wrap: null,
      edge_top: null,
      edge_side: null,
      edge_bottom: null,
    },
    export_state: "never_exported",
    last_export: null,
    fields,
    new_custom_formatting: formatting("literal"),
    custom_variables: fields
      .filter((field) => field.kind === "custom")
      .map((field) => ({ name: field.name, value: field.value })),
    custom_variables_error: null,
    custom_variables_path: "/tmp/book/cover.yaml",
    detected_page_count: 320,
    effective_cover: "book_root",
    effective_cover_path: "/tmp/book/cover.jpg",
    preview_path: null,
    preview_revision: null,
    preview_content_sha256: null,
    preview_stale: false,
    wrap_preview_path: null,
    wrap_preview_revision: null,
    wrap_edges_preview_path: null,
    printed_edges_state: "never_exported",
    printed_edges_path: null,
    ...overrides,
  };
}

function arrangePanel(state: CoverPanelState) {
  mockedCommands.coverPanelState.mockResolvedValue({
    status: "ok",
    data: state,
  });
}

beforeEach(() => {
  vi.resetAllMocks();
  mockedCommands.coverProfilePageCount.mockResolvedValue({
    status: "ok",
    data: 320,
  });
  mockedCommands.coverDesignsState.mockResolvedValue({
    status: "ok",
    data: {
      designs: [
        {
          name: "canonical",
          sha256: "a".repeat(64),
          thumbnail_path: "/tmp/work/.iriebook/design-thumbnails/canonical.png",
          used_by: ["book"],
          problem: null,
        },
      ],
    },
  });
  mockedCommands.getPdfPageProfiles.mockResolvedValue({
    status: "ok",
    data: [
      {
        profile: "draft_2_digital",
        label: "Draft2Digital",
        width: "5.5in",
        height: "8.5in",
        identifier_display: "simple",
      },
    ],
  });
  mockedCommands.openFile.mockResolvedValue({ status: "ok", data: null });
});

afterEach(cleanup);

describe("CoverPanel field editor acceptance", () => {
  it("edits multiline values in the pencil popup and saves raw drafts with formatting choices", async () => {
    const user = userEvent.setup();
    const initial = panelState([
      ...standardFields({ Volume: "Cartea I" }),
      ...customRows([
        ["Tagline", "First\nSecond"],
        ["Imprint", "Editura"],
      ]),
    ]);
    arrangePanel(initial);

    render(<CoverPanel bookPath="/tmp/book.md" />);

    const titleValue = await screen.findByTestId(
      "cover-field-value-standard-Title"
    );
    expect(titleValue).toHaveValue("");
    expect(titleValue).toHaveAttribute("placeholder", "Synthetic Title");
    expect(titleValue).toHaveAttribute("readonly");
    expect(
      screen.getByTestId("cover-field-value-standard-SideVolume")
    ).toHaveAttribute("placeholder", "VII");
    expect(
      screen.getByTestId("cover-field-value-standard-Blurb")
    ).toHaveAttribute("placeholder", "Derived blurb. Second line.");
    expect(screen.getByTestId("cover-field-value-standard-Volume")).toHaveValue(
      "Cartea I"
    );
    expect(screen.getByTestId("cover-field-value-custom-1")).toHaveValue(
      "First Second"
    );
    expect(screen.getByTestId("cover-field-name-custom-1")).toHaveValue(
      "Tagline"
    );
    expect(screen.getByTestId("cover-field-name-custom-1")).not.toHaveAttribute(
      "readonly"
    );
    expect(
      screen.queryByTestId("cover-field-remove-standard-Title")
    ).not.toBeInTheDocument();
    expect(
      screen.getByTestId("cover-field-remove-custom-1")
    ).toBeInTheDocument();
    expect(screen.getByTestId("cover-save-variables")).toBeDisabled();
    expect(
      screen.queryByTestId("cover-variables-dirty")
    ).not.toBeInTheDocument();

    await user.click(screen.getByTestId("cover-field-pencil-standard-Title"));
    let textarea = screen.getByTestId("cover-field-popup-value");
    expect(textarea.tagName).toBe("TEXTAREA");
    expect(textarea).toHaveValue("");
    expect(textarea).toHaveAttribute("placeholder", "Synthetic Title");
    expect(screen.getByTestId("cover-field-popup-markdown")).not.toBeChecked();
    expect(screen.getByTestId("cover-field-popup-uppercase")).not.toBeChecked();
    fireEvent.change(textarea, {
      target: { value: "Override line one\nOverride line two" },
    });
    await user.click(screen.getByTestId("cover-field-popup-done"));
    expect(screen.getByTestId("cover-field-value-standard-Title")).toHaveValue(
      "Override line one Override line two"
    );
    expect(screen.getByTestId("cover-variables-dirty")).toBeInTheDocument();
    expect(screen.getByTestId("cover-save-variables")).toBeEnabled();
    expect(screen.getByTestId("cover-ebook-preview")).toBeDisabled();

    // The popup keeps the raw multiline draft; only the row preview flattens.
    await user.click(screen.getByTestId("cover-field-pencil-standard-Title"));
    textarea = screen.getByTestId("cover-field-popup-value");
    expect(textarea).toHaveValue("Override line one\nOverride line two");
    await user.click(screen.getByTestId("cover-field-popup-done"));

    await user.click(screen.getByTestId("cover-field-pencil-custom-1"));
    textarea = screen.getByTestId("cover-field-popup-value");
    expect(textarea).toHaveValue("First\nSecond");
    fireEvent.change(textarea, {
      target: { value: "Edited line one\nEdited line two" },
    });
    await user.click(screen.getByTestId("cover-field-popup-done"));
    expect(screen.getByTestId("cover-field-value-custom-1")).toHaveValue(
      "Edited line one Edited line two"
    );

    const saved = panelState([
      ...standardFields({
        Title: "Override line one\nOverride line two",
        Volume: "Cartea I",
      }),
      ...customRows([
        ["Tagline", "Edited line one\nEdited line two"],
        ["Imprint", "Editura"],
      ]),
    ]);
    mockedCommands.coverSaveFields.mockResolvedValue({
      status: "ok",
      data: saved,
    });

    await user.click(screen.getByTestId("cover-save-variables"));
    await waitFor(() =>
      expect(mockedCommands.coverSaveFields).toHaveBeenCalledWith(
        "/tmp/book.md",
        [
          {
            name: "Title",
            value: "Override line one\nOverride line two",
            formatting: "literal",
          },
          { name: "Series", value: "", formatting: "literal" },
          { name: "Volume", value: "Cartea I", formatting: "literal" },
          { name: "SideVolume", value: "", formatting: "literal" },
          { name: "Author", value: "", formatting: "literal" },
          { name: "Blurb", value: "", formatting: "markdown" },
          {
            name: "Tagline",
            value: "Edited line one\nEdited line two",
            formatting: "literal",
          },
          { name: "Imprint", value: "Editura", formatting: "literal" },
        ]
      )
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("cover-variables-dirty")
      ).not.toBeInTheDocument()
    );
    expect(screen.getByTestId("cover-save-variables")).toBeDisabled();
    expect(screen.getByTestId("cover-ebook-preview")).toBeEnabled();
    expect(screen.getByTestId("cover-field-value-standard-Title")).toHaveValue(
      "Override line one Override line two"
    );
    expect(screen.getByTestId("cover-field-value-custom-1")).toHaveValue(
      "Edited line one Edited line two"
    );
  });

  it("adds and removes custom rows using core new-row formatting and sends a blank standard value as a revert", async () => {
    const user = userEvent.setup();
    arrangePanel(
      panelState(
        [
          ...standardFields({ Series: "Existing Series" }),
          ...customRows([["Tagline", "Old Tagline"]]),
        ],
        { new_custom_formatting: formatting("markdown") }
      )
    );

    render(<CoverPanel bookPath="/tmp/book.md" />);
    await screen.findByTestId("cover-field-row-custom-1");

    await user.click(screen.getByTestId("cover-field-remove-custom-1"));
    expect(
      screen.queryByTestId("cover-field-row-custom-1")
    ).not.toBeInTheDocument();
    expect(
      screen.getByTestId("cover-field-row-standard-Series")
    ).toBeInTheDocument();

    await user.click(screen.getByTestId("cover-add-variable"));
    expect(screen.getByTestId("cover-field-row-custom-2")).toBeInTheDocument();
    fireEvent.change(screen.getByTestId("cover-field-name-custom-2"), {
      target: { value: "Epigraph" },
    });
    await user.click(screen.getByTestId("cover-field-pencil-custom-2"));
    let textarea = screen.getByTestId("cover-field-popup-value");
    expect(textarea).toHaveAttribute(
      "placeholder",
      "cover.variables.valuePlaceholder"
    );
    expect(screen.getByTestId("cover-field-popup-markdown")).toBeChecked();
    expect(screen.getByTestId("cover-field-popup-uppercase")).not.toBeChecked();
    fireEvent.change(textarea, {
      target: { value: "A short\nmotto" },
    });
    await user.click(screen.getByTestId("cover-field-popup-done"));
    expect(screen.getByTestId("cover-field-value-custom-2")).toHaveValue(
      "A short motto"
    );

    await user.click(screen.getByTestId("cover-field-pencil-standard-Series"));
    textarea = screen.getByTestId("cover-field-popup-value");
    expect(textarea).toHaveValue("Existing Series");
    fireEvent.change(textarea, { target: { value: "" } });
    await user.click(screen.getByTestId("cover-field-popup-done"));
    expect(screen.getByTestId("cover-field-value-standard-Series")).toHaveValue(
      ""
    );
    expect(
      screen.getByTestId("cover-field-value-standard-Series")
    ).toHaveAttribute("placeholder", "Synthetic Series");

    const saved = panelState([
      ...standardFields(),
      ...customRows([["Epigraph", "A short\nmotto", "markdown"]]),
    ]);
    mockedCommands.coverSaveFields.mockResolvedValue({
      status: "ok",
      data: saved,
    });
    await user.click(screen.getByTestId("cover-save-variables"));
    await waitFor(() =>
      expect(mockedCommands.coverSaveFields).toHaveBeenCalledWith(
        "/tmp/book.md",
        [
          { name: "Title", value: "", formatting: "literal" },
          { name: "Series", value: "", formatting: "literal" },
          { name: "Volume", value: "", formatting: "literal" },
          { name: "SideVolume", value: "", formatting: "literal" },
          { name: "Author", value: "", formatting: "literal" },
          { name: "Blurb", value: "", formatting: "markdown" },
          {
            name: "Epigraph",
            value: "A short\nmotto",
            formatting: "markdown",
          },
        ]
      )
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("cover-variables-dirty")
      ).not.toBeInTheDocument()
    );
    expect(
      screen.queryByTestId("cover-field-row-custom-2")
    ).not.toBeInTheDocument();
    expect(screen.getByTestId("cover-field-name-custom-1")).toHaveValue(
      "Epigraph"
    );
    expect(screen.getByTestId("cover-field-value-standard-Series")).toHaveValue(
      ""
    );
    expect(
      screen.getByTestId("cover-field-value-standard-Series")
    ).toHaveAttribute("placeholder", "Synthetic Series");
  });

  it("updates popup switches from core toggle responses and saves each returned formatting choice", async () => {
    const user = userEvent.setup();
    arrangePanel(panelState(standardFields()));
    mockedCommands.coverToggleFieldFormatting
      .mockResolvedValueOnce(formatting("uppercase"))
      .mockResolvedValueOnce(formatting("markdown"))
      .mockResolvedValueOnce(formatting("literal"));
    const savedUppercase = panelState(
      standardFields({}, { Title: "uppercase" })
    );
    const savedLiteral = panelState(standardFields());
    mockedCommands.coverSaveFields
      .mockResolvedValueOnce({ status: "ok", data: savedUppercase })
      .mockResolvedValueOnce({ status: "ok", data: savedLiteral });

    render(<CoverPanel bookPath="/tmp/book.md" />);
    await screen.findByTestId("cover-field-row-standard-Title");
    await user.click(screen.getByTestId("cover-field-pencil-standard-Title"));
    expect(screen.getByTestId("cover-field-popup-markdown")).not.toBeChecked();
    expect(screen.getByTestId("cover-field-popup-uppercase")).not.toBeChecked();

    await user.click(screen.getByTestId("cover-field-popup-uppercase"));
    await waitFor(() =>
      expect(mockedCommands.coverToggleFieldFormatting).toHaveBeenNthCalledWith(
        1,
        "literal",
        "uppercase"
      )
    );
    expect(screen.getByTestId("cover-field-popup-markdown")).toBeChecked();
    expect(screen.getByTestId("cover-field-popup-uppercase")).toBeChecked();
    expect(screen.getByTestId("cover-variables-dirty")).toBeInTheDocument();
    await user.click(screen.getByTestId("cover-field-popup-done"));
    await user.click(screen.getByTestId("cover-save-variables"));
    await waitFor(() =>
      expect(mockedCommands.coverSaveFields).toHaveBeenNthCalledWith(
        1,
        "/tmp/book.md",
        [
          { name: "Title", value: "", formatting: "uppercase" },
          { name: "Series", value: "", formatting: "literal" },
          { name: "Volume", value: "", formatting: "literal" },
          { name: "SideVolume", value: "", formatting: "literal" },
          { name: "Author", value: "", formatting: "literal" },
          { name: "Blurb", value: "", formatting: "markdown" },
        ]
      )
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("cover-variables-dirty")
      ).not.toBeInTheDocument()
    );

    // The returned core view reopens with both switches on.
    await user.click(screen.getByTestId("cover-field-pencil-standard-Title"));
    expect(screen.getByTestId("cover-field-popup-markdown")).toBeChecked();
    expect(screen.getByTestId("cover-field-popup-uppercase")).toBeChecked();
    // Uppercase off leaves Markdown on; Markdown off falls back to literal.
    await user.click(screen.getByTestId("cover-field-popup-uppercase"));
    await waitFor(() =>
      expect(mockedCommands.coverToggleFieldFormatting).toHaveBeenNthCalledWith(
        2,
        "uppercase",
        "uppercase"
      )
    );
    expect(screen.getByTestId("cover-field-popup-markdown")).toBeChecked();
    expect(screen.getByTestId("cover-field-popup-uppercase")).not.toBeChecked();
    await user.click(screen.getByTestId("cover-field-popup-markdown"));
    await waitFor(() =>
      expect(mockedCommands.coverToggleFieldFormatting).toHaveBeenNthCalledWith(
        3,
        "markdown",
        "markdown"
      )
    );
    expect(screen.getByTestId("cover-field-popup-markdown")).not.toBeChecked();
    expect(screen.getByTestId("cover-field-popup-uppercase")).not.toBeChecked();
    await user.click(screen.getByTestId("cover-field-popup-done"));
    await user.click(screen.getByTestId("cover-save-variables"));
    await waitFor(() =>
      expect(mockedCommands.coverSaveFields).toHaveBeenNthCalledWith(
        2,
        "/tmp/book.md",
        [
          { name: "Title", value: "", formatting: "literal" },
          { name: "Series", value: "", formatting: "literal" },
          { name: "Volume", value: "", formatting: "literal" },
          { name: "SideVolume", value: "", formatting: "literal" },
          { name: "Author", value: "", formatting: "literal" },
          { name: "Blurb", value: "", formatting: "markdown" },
        ]
      )
    );
    await waitFor(() =>
      expect(
        screen.queryByTestId("cover-variables-dirty")
      ).not.toBeInTheDocument()
    );
  });

  it("shows the invalid-file repair escape hatch and recovers on reload", async () => {
    const user = userEvent.setup();
    const broken = panelState(
      [...standardFields(), ...customRows([["Tagline", "Old"]])],
      { custom_variables_error: "cover.yaml is invalid" }
    );
    const repaired = panelState(standardFields());
    mockedCommands.coverPanelState.mockReset();
    mockedCommands.coverPanelState
      .mockResolvedValueOnce({ status: "ok", data: broken })
      .mockResolvedValueOnce({ status: "ok", data: repaired });

    render(<CoverPanel bookPath="/tmp/book.md" />);

    expect(await screen.findByTestId("cover-variables-error")).toHaveTextContent(
      "cover.yaml is invalid"
    );
    expect(screen.getByTestId("cover-add-variable")).toBeDisabled();
    expect(screen.getByTestId("cover-save-variables")).toBeDisabled();
    expect(screen.getByTestId("cover-field-pencil-standard-Title")).toBeDisabled();
    expect(screen.getByTestId("cover-field-value-standard-Title")).toBeDisabled();
    expect(screen.getByTestId("cover-field-name-custom-1")).toBeDisabled();
    expect(screen.getByTestId("cover-field-remove-custom-1")).toBeDisabled();

    await user.click(screen.getByTestId("cover-variables-open"));
    await waitFor(() =>
      expect(mockedCommands.openFile).toHaveBeenCalledWith(
        "/tmp/book/cover.yaml"
      )
    );

    await user.click(screen.getByTestId("cover-variables-reload"));
    await waitFor(() =>
      expect(
        screen.queryByTestId("cover-variables-error")
      ).not.toBeInTheDocument()
    );
    expect(screen.getByTestId("cover-field-pencil-standard-Title")).toBeEnabled();
    expect(screen.getByTestId("cover-field-value-standard-Title")).toBeEnabled();
    expect(
      screen.queryByTestId("cover-field-row-custom-1")
    ).not.toBeInTheDocument();
  });

  it("locks the editor while a field save is in flight", async () => {
    const user = userEvent.setup();
    arrangePanel(panelState(standardFields()));
    let resolveSave!: (
      result: Awaited<ReturnType<typeof commands.coverSaveFields>>
    ) => void;
    const pending = new Promise<
      Awaited<ReturnType<typeof commands.coverSaveFields>>
    >((resolve) => {
      resolveSave = resolve;
    });
    mockedCommands.coverSaveFields.mockReturnValue(pending);

    render(<CoverPanel bookPath="/tmp/book.md" />);
    await screen.findByTestId("cover-field-row-standard-Title");
    await user.click(screen.getByTestId("cover-field-pencil-standard-Title"));
    fireEvent.change(screen.getByTestId("cover-field-popup-value"), {
      target: { value: "In Flight" },
    });
    await user.click(screen.getByTestId("cover-field-popup-done"));
    await user.click(screen.getByTestId("cover-save-variables"));

    await waitFor(() =>
      expect(mockedCommands.coverSaveFields).toHaveBeenCalledTimes(1)
    );
    expect(screen.getByTestId("cover-add-variable")).toBeDisabled();
    expect(screen.getByTestId("cover-save-variables")).toBeDisabled();
    expect(screen.getByTestId("cover-field-pencil-standard-Title")).toBeDisabled();
    expect(screen.getByTestId("cover-field-value-standard-Title")).toBeDisabled();

    resolveSave({
      status: "ok",
      data: panelState(standardFields({ Title: "In Flight" })),
    });
    await waitFor(() =>
      expect(
        screen.queryByTestId("cover-variables-dirty")
      ).not.toBeInTheDocument()
    );
    expect(screen.getByTestId("cover-add-variable")).toBeEnabled();
    expect(screen.getByTestId("cover-field-pencil-standard-Title")).toBeEnabled();
    expect(screen.getByTestId("cover-field-value-standard-Title")).toHaveValue(
      "In Flight"
    );
  });
});
