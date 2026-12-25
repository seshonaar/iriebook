//! Acceptance for the Cover fields row lifecycle: explicit core rows, custom
//! row removal/rename, standard value edits, core-owned formatting toggle
//! choices, draft protection against incoming panel state, and the explicit
//! `coverSaveFields` payload.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, renderHook } from "@testing-library/react";
import {
  commands,
  type CoverFieldFormattingChoice,
  type CoverPanelState,
} from "../bindings";
import { useCoverVariables } from "./useCoverVariables";

const mockedCommands = vi.mocked(commands);

function formatting(choice: CoverFieldFormattingChoice) {
  return {
    choice,
    markdown: choice !== "literal",
    uppercase: choice === "uppercase",
  };
}

function stateWith(
  fields: Array<Record<string, unknown>>,
  newCustomFormatting = formatting("literal")
): CoverPanelState {
  return {
    fields,
    new_custom_formatting: newCustomFormatting,
  } as unknown as CoverPanelState;
}

const baseState = stateWith(
  [
    {
      name: "Title",
      kind: "standard",
      value: "",
      default_value: "Synthetic Title",
      formatting: formatting("literal"),
    },
    {
      name: "Series",
      kind: "standard",
      value: "",
      default_value: "Synthetic Series",
      formatting: formatting("literal"),
    },
    {
      name: "Tagline",
      kind: "custom",
      value: "A quiet harbour",
      default_value: "",
      formatting: formatting("uppercase"),
    },
    {
      name: "Imprint",
      kind: "custom",
      value: "Cartea I",
      default_value: "",
      formatting: formatting("literal"),
    },
  ],
  formatting("markdown")
);

function renderVariables() {
  const onFailure = vi.fn();
  const onSaved = vi.fn();
  const hook = renderHook(() =>
    useCoverVariables({
      bookPath: "/tmp/book.md",
      onFailure,
      onSaved,
    })
  );
  return { ...hook, onFailure, onSaved };
}

describe("useCoverVariables acceptance", () => {
  beforeEach(() => {
    mockedCommands.coverSaveFields.mockReset();
    mockedCommands.coverToggleFieldFormatting.mockReset();
  });

  it("maps core rows and removes a custom row while marking the editor dirty", () => {
    const { result } = renderVariables();

    act(() => result.current.sync(baseState));
    expect(result.current.fields.map((field) => field.id)).toEqual([
      "standard-Title",
      "standard-Series",
      "custom-1",
      "custom-2",
    ]);
    expect(result.current.fields[0]).toMatchObject({
      name: "Title",
      kind: "standard",
      value: "",
      defaultValue: "Synthetic Title",
      formatting: formatting("literal"),
    });
    expect(result.current.fields[2]).toMatchObject({
      name: "Tagline",
      kind: "custom",
      value: "A quiet harbour",
      defaultValue: "",
      formatting: formatting("uppercase"),
    });
    expect(result.current.dirty).toBe(false);

    act(() => result.current.remove("custom-1"));

    expect(result.current.fields.map((field) => field.id)).toEqual([
      "standard-Title",
      "standard-Series",
      "custom-2",
    ]);
    expect(result.current.fields.map((field) => field.name)).toEqual([
      "Title",
      "Series",
      "Imprint",
    ]);
    expect(result.current.dirty).toBe(true);
  });

  it("edits custom names and values plus standard overrides and marks dirty", () => {
    const { result } = renderVariables();
    act(() => result.current.sync(baseState));

    act(() => {
      result.current.updateName("custom-1", "TaglineEdited");
      result.current.updateValue("custom-1", "Harbour lights");
      result.current.updateValue("standard-Title", "Override Title");
      result.current.updateName("standard-Title", "Hacked");
    });

    expect(result.current.fields[0]).toMatchObject({
      name: "Title",
      value: "Override Title",
    });
    expect(result.current.fields[2]).toMatchObject({
      name: "TaglineEdited",
      value: "Harbour lights",
      formatting: formatting("uppercase"),
    });
    expect(result.current.dirty).toBe(true);
  });

  it("protects a dirty draft, adds rows with core formatting, and saves explicit formatting choices", async () => {
    const savedState = stateWith([
      {
        name: "Title",
        kind: "standard",
        value: "Draft Title",
        default_value: "Synthetic Title",
        formatting: formatting("literal"),
      },
      {
        name: "Series",
        kind: "standard",
        value: "",
        default_value: "Synthetic Series",
        formatting: formatting("literal"),
      },
      {
        name: "Tagline",
        kind: "custom",
        value: "A quiet harbour",
        default_value: "",
        formatting: formatting("uppercase"),
      },
      {
        name: "Imprint",
        kind: "custom",
        value: "Cartea I",
        default_value: "",
        formatting: formatting("literal"),
      },
      {
        name: "Epigraph",
        kind: "custom",
        value: "Motto",
        default_value: "",
        formatting: formatting("markdown"),
      },
    ]);
    mockedCommands.coverSaveFields.mockResolvedValue({
      status: "ok",
      data: savedState,
    });
    const { result, onFailure, onSaved } = renderVariables();
    act(() => result.current.sync(baseState));

    act(() => result.current.updateValue("standard-Title", "Draft Title"));
    expect(result.current.dirty).toBe(true);

    // Incoming panel state must not overwrite an unsaved draft or its formatting.
    act(() =>
      result.current.sync(
        stateWith([
          {
            name: "Title",
            kind: "standard",
            value: "Server Title",
            default_value: "Synthetic Title",
            formatting: formatting("uppercase"),
          },
        ])
      )
    );
    expect(result.current.fields.map((field) => field.name)).toEqual([
      "Title",
      "Series",
      "Tagline",
      "Imprint",
    ]);
    expect(result.current.fields[0].value).toBe("Draft Title");
    expect(result.current.fields[0].formatting).toEqual(formatting("literal"));

    act(() => result.current.add());
    expect(result.current.fields[4]).toMatchObject({
      id: "custom-3",
      name: "",
      kind: "custom",
      value: "",
      defaultValue: "",
      formatting: formatting("markdown"),
    });
    act(() => {
      result.current.updateName("custom-3", "Epigraph");
      result.current.updateValue("custom-3", "Motto");
    });

    let pending!: Promise<void>;
    act(() => {
      pending = result.current.save();
    });
    expect(result.current.saving).toBe(true);
    expect(mockedCommands.coverSaveFields).toHaveBeenCalledWith(
      "/tmp/book.md",
      [
        { name: "Title", value: "Draft Title", formatting: "literal" },
        { name: "Series", value: "", formatting: "literal" },
        { name: "Tagline", value: "A quiet harbour", formatting: "uppercase" },
        { name: "Imprint", value: "Cartea I", formatting: "literal" },
        { name: "Epigraph", value: "Motto", formatting: "markdown" },
      ]
    );
    await act(async () => {
      await pending;
    });
    expect(result.current.saving).toBe(false);
    expect(result.current.dirty).toBe(false);
    expect(onFailure).not.toHaveBeenCalled();
    expect(onSaved).toHaveBeenCalledWith(savedState);
    expect(result.current.fields.map((field) => field.id)).toEqual([
      "standard-Title",
      "standard-Series",
      "custom-1",
      "custom-2",
      "custom-3",
    ]);
    expect(result.current.fields[4].name).toBe("Epigraph");
    expect(result.current.fields[4].formatting).toEqual(formatting("markdown"));

    // Once clean, an incoming panel state replaces the rows again.
    act(() =>
      result.current.sync(
        stateWith([
          {
            name: "Title",
            kind: "standard",
            value: "Server Title",
            default_value: "Synthetic Title",
            formatting: formatting("uppercase"),
          },
        ])
      )
    );
    expect(result.current.fields.map((field) => field.name)).toEqual(["Title"]);
    expect(result.current.fields[0].value).toBe("Server Title");
    expect(result.current.fields[0].formatting).toEqual(
      formatting("uppercase")
    );
    expect(result.current.dirty).toBe(false);
  });

  it("applies toggle intents through the core command and reports command failures", async () => {
    const { result, onFailure } = renderVariables();
    act(() => result.current.sync(baseState));

    mockedCommands.coverToggleFieldFormatting.mockResolvedValueOnce(
      formatting("uppercase")
    );
    await act(async () => {
      await result.current.toggleFormatting("standard-Title", "uppercase");
    });
    expect(mockedCommands.coverToggleFieldFormatting).toHaveBeenNthCalledWith(
      1,
      "literal",
      "uppercase"
    );
    expect(result.current.fields[0].formatting).toEqual(
      formatting("uppercase")
    );
    expect(result.current.dirty).toBe(true);

    mockedCommands.coverToggleFieldFormatting.mockResolvedValueOnce(
      formatting("literal")
    );
    await act(async () => {
      await result.current.toggleFormatting("custom-1", "markdown");
    });
    expect(mockedCommands.coverToggleFieldFormatting).toHaveBeenNthCalledWith(
      2,
      "uppercase",
      "markdown"
    );
    expect(result.current.fields[2].formatting).toEqual(
      formatting("literal")
    );

    mockedCommands.coverToggleFieldFormatting.mockRejectedValueOnce(
      new Error("toggle unavailable")
    );
    await act(async () => {
      await result.current.toggleFormatting("custom-1", "uppercase");
    });
    expect(onFailure).toHaveBeenCalledWith({
      code: "resource_failure",
      message: "Error: toggle unavailable",
    });
    expect(result.current.fields[2].formatting).toEqual(
      formatting("literal")
    );
  });

  it("reports a refused save and keeps the draft dirty", async () => {
    const failure = {
      code: "invalid_cover_fields",
      message: 'The custom variable "Tagline" is listed more than once.',
    };
    mockedCommands.coverSaveFields.mockResolvedValue({
      status: "error",
      error: failure,
    });
    const { result, onFailure, onSaved } = renderVariables();
    act(() => result.current.sync(baseState));
    act(() => result.current.updateValue("standard-Title", "Bad Draft"));

    await act(async () => {
      await result.current.save();
    });

    expect(onFailure).toHaveBeenCalledWith(failure);
    expect(onSaved).not.toHaveBeenCalled();
    expect(result.current.saving).toBe(false);
    expect(result.current.dirty).toBe(true);
    expect(
      result.current.fields.find((field) => field.id === "standard-Title")
        ?.value
    ).toBe("Bad Draft");
  });
});
