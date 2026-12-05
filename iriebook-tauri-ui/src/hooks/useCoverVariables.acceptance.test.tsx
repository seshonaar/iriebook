//! Acceptance for the variable row lifecycle: removing a row and editing
//! name/value both mark the custom-variable editor dirty.

import { describe, expect, it, vi } from "vitest";
import { act, renderHook } from "@testing-library/react";
import type { CoverPanelState } from "../bindings";
import { useCoverVariables } from "./useCoverVariables";

const state = {
  custom_variables: [
    { name: "Tagline", value: "A quiet harbour" },
    { name: "VolumeDisplay", value: "Cartea I" },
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

describe("useCoverVariables acceptance", () => {
  it("removes one row and marks the editor dirty", () => {
    const { result } = renderVariables();

    act(() => result.current.sync(state));
    expect(result.current.variables.map((row) => row.name)).toEqual([
      "Tagline",
      "VolumeDisplay",
    ]);
    expect(result.current.dirty).toBe(false);

    act(() => result.current.remove(1));

    expect(result.current.variables.map((row) => row.name)).toEqual([
      "VolumeDisplay",
    ]);
    expect(result.current.dirty).toBe(true);
  });

  it("still edits the name and value fields and marks dirty", () => {
    const { result } = renderVariables();
    act(() => result.current.sync(state));

    act(() => result.current.update(1, "name", "TaglineEdited"));
    act(() => result.current.update(1, "value", "Harbour lights"));

    expect(result.current.variables[0].name).toBe("TaglineEdited");
    expect(result.current.variables[0].value).toBe("Harbour lights");
    expect(result.current.dirty).toBe(true);
  });
});
