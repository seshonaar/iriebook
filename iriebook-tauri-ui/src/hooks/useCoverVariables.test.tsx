import { describe, expect, it, vi } from "vitest";
import { act, renderHook } from "@testing-library/react";
import { commands, type CoverPanelState } from "../bindings";
import { useCoverVariables } from "./useCoverVariables";

const mockedCommands = vi.mocked(commands);

const state = {
  fields: [
    {
      name: "Title",
      kind: "standard",
      value: "",
      default_value: "Synthetic Title",
    },
    {
      name: "Tagline",
      kind: "custom",
      value: "Old",
      default_value: "",
    },
  ],
} as unknown as CoverPanelState;

function renderVariables() {
  return renderHook(() =>
    useCoverVariables({
      bookPath: "/tmp/book.md",
      onFailure: vi.fn(),
      onSaved: vi.fn(),
    })
  );
}

describe("useCoverVariables", () => {
  it("maps core rows, edits explicit values and names, and marks dirty", () => {
    const { result } = renderVariables();
    act(() => result.current.sync(state));

    expect(result.current.fields.map((field) => field.id)).toEqual([
      "standard-Title",
      "custom-1",
    ]);
    expect(result.current.fields[0]).toMatchObject({
      kind: "standard",
      defaultValue: "Synthetic Title",
    });
    expect(result.current.dirty).toBe(false);

    act(() => result.current.updateValue("standard-Title", "Override"));
    act(() => result.current.updateName("standard-Title", "Hacked"));
    act(() => result.current.updateName("custom-1", "Imprint"));
    expect(result.current.fields[0].value).toBe("Override");
    expect(result.current.fields[0].name).toBe("Title");
    expect(result.current.fields[1].name).toBe("Imprint");
    expect(result.current.dirty).toBe(true);
  });

  it("adds and removes custom rows while keeping standard rows", () => {
    const { result } = renderVariables();
    act(() => result.current.sync(state));

    act(() => result.current.add());
    expect(result.current.fields.map((field) => field.id)).toEqual([
      "standard-Title",
      "custom-1",
      "custom-2",
    ]);
    expect(result.current.fields[2]).toMatchObject({
      kind: "custom",
      name: "",
      value: "",
    });

    act(() => result.current.remove("custom-1"));
    expect(result.current.fields.map((field) => field.id)).toEqual([
      "standard-Title",
      "custom-2",
    ]);
  });

  it("saves the complete row set through the core field save operation", async () => {
    mockedCommands.coverSaveFields.mockResolvedValue({
      status: "ok",
      data: {
        ...state,
        fields: [
          {
            name: "Title",
            kind: "standard",
            value: "Override",
            default_value: "Synthetic Title",
          },
        ],
      } as unknown as CoverPanelState,
    });
    const onSaved = vi.fn();
    const { result } = renderHook(() =>
      useCoverVariables({
        bookPath: "/tmp/book.md",
        onFailure: vi.fn(),
        onSaved,
      })
    );
    act(() => result.current.sync(state));
    act(() => result.current.updateValue("standard-Title", "Override"));
    await act(async () => {
      await result.current.save();
    });

    expect(mockedCommands.coverSaveFields).toHaveBeenCalledWith(
      "/tmp/book.md",
      [
        { name: "Title", kind: "standard", value: "Override" },
        { name: "Tagline", kind: "custom", value: "Old" },
      ]
    );
    expect(onSaved).toHaveBeenCalled();
    expect(result.current.dirty).toBe(false);
    expect(result.current.fields).toHaveLength(1);
  });
});
