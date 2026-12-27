import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CatSettingsSection } from "./CatSettingsSection";
import { setCatPosition } from "./catPreferences";
import { installMemoryStorage } from "../test/memoryStorage";

describe("Ducesa settings section", () => {
  let storage: Map<string, string>;

  beforeEach(() => {
    storage = installMemoryStorage();
  });

  afterEach(() => {
    cleanup();
    storage.clear();
    vi.unstubAllGlobals();
  });

  it("toggles the cat preference and persists it", () => {
    render(<CatSettingsSection />);
    const toggle = screen.getByRole("switch", { name: "cat.settings.show" });
    expect(toggle).toBeChecked();

    fireEvent.click(toggle);
    expect(toggle).not.toBeChecked();
    expect(storage.get("iriebook.ducesa-enabled")).toBe("false");

    fireEvent.click(toggle);
    expect(toggle).toBeChecked();
    expect(storage.get("iriebook.ducesa-enabled")).toBe("true");
  });

  it("enables reset only when Ducesa has a preferred spot", () => {
    render(<CatSettingsSection />);
    const reset = screen.getByRole("button", { name: "cat.settings.position.reset" });
    expect(reset).toBeDisabled();

    act(() => {
      setCatPosition({ x: 200, y: 300 });
    });
    expect(reset).toBeEnabled();
    expect(screen.getByText("cat.settings.position.hintChosen")).toBeInTheDocument();

    fireEvent.click(reset);
    expect(storage.has("iriebook.ducesa-position")).toBe(false);
    expect(reset).toBeDisabled();
    expect(screen.getByText("cat.settings.position.hint")).toBeInTheDocument();
  });
});
