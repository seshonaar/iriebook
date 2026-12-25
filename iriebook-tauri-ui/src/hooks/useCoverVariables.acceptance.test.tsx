//! Acceptance for the Cover fields row lifecycle: explicit core rows, custom
//! row removal/rename, standard value edits, draft protection against incoming
//! panel state, and the explicit `coverSaveFields` payload.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, renderHook } from "@testing-library/react";
import { commands, type CoverPanelState } from "../bindings";
import { useCoverVariables } from "./useCoverVariables";

const mockedCommands = vi.mocked(commands);

function stateWith(fields: Array<Record<string, unknown>>): CoverPanelState {
  return { fields } as unknown as CoverPanelState;
}

const baseState = stateWith([
  {
    name: "Title",
    kind: "standard",
    value: "",
    default_value: "Synthetic Title",
  },
  {
    name: "Series",
    kind: "standard",
    value: "",
    default_value: "Synthetic Series",
  },
  {
    name: "Tagline",
    kind: "custom",
    value: "A quiet harbour",
    default_value: "",
  },
  {
    name: "Imprint",
    kind: "custom",
    value: "Cartea I",
    default_value: "",
  },
]);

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
    });
    expect(result.current.fields[2]).toMatchObject({
      name: "Tagline",
      kind: "custom",
      value: "A quiet harbour",
      defaultValue: "",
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
    });
    expect(result.current.dirty).toBe(true);
  });

  it("protects a dirty draft, adds custom rows, and saves explicit CoverFieldInput rows", async () => {
    const savedState = stateWith([
      {
        name: "Title",
        kind: "standard",
        value: "Draft Title",
        default_value: "Synthetic Title",
      },
      {
        name: "Series",
        kind: "standard",
        value: "",
        default_value: "Synthetic Series",
      },
      {
        name: "Tagline",
        kind: "custom",
        value: "A quiet harbour",
        default_value: "",
      },
      {
        name: "Imprint",
        kind: "custom",
        value: "Cartea I",
        default_value: "",
      },
      {
        name: "Epigraph",
        kind: "custom",
        value: "Motto",
        default_value: "",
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

    // Incoming panel state must not overwrite an unsaved draft.
    act(() =>
      result.current.sync(
        stateWith([
          {
            name: "Title",
            kind: "standard",
            value: "Server Title",
            default_value: "Synthetic Title",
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

    act(() => result.current.add());
    expect(result.current.fields[4]).toMatchObject({
      id: "custom-3",
      name: "",
      kind: "custom",
      value: "",
      defaultValue: "",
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
        { name: "Title", value: "Draft Title" },
        { name: "Series", value: "" },
        { name: "Tagline", value: "A quiet harbour" },
        { name: "Imprint", value: "Cartea I" },
        { name: "Epigraph", value: "Motto" },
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

    // Once clean, an incoming panel state replaces the rows again.
    act(() =>
      result.current.sync(
        stateWith([
          {
            name: "Title",
            kind: "standard",
            value: "Server Title",
            default_value: "Synthetic Title",
          },
        ])
      )
    );
    expect(result.current.fields.map((field) => field.name)).toEqual(["Title"]);
    expect(result.current.fields[0].value).toBe("Server Title");
    expect(result.current.dirty).toBe(false);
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
