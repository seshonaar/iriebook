import { fireEvent, render, screen } from "@testing-library/react";
import { chooseOption, chooseOptionAt } from "../../test/select";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setManuscriptFontSize, setManuscriptTheme, setScrollSync } from "./manuscriptPreferences";
import { TranslationAppearanceSettings } from "./TranslationAppearanceSettings";

describe("translation appearance settings", () => {
  const storage = new Map<string, string>();
  beforeEach(() => {
    storage.clear();
    vi.stubGlobal("localStorage", {
      getItem: (key: string) => storage.get(key) ?? null,
      setItem: (key: string, value: string) => storage.set(key, value),
    });
    setScrollSync(true);
    setManuscriptFontSize("16");
    setManuscriptTheme("default");
  });
  afterEach(() => vi.unstubAllGlobals());

  it("persists scroll sync, text size, and theme for the editor surfaces", async () => {
    const mounted = render(<TranslationAppearanceSettings />);
    const sync = screen.getByRole("switch", { name: "editor.syncScroll" });
    expect(sync).toBeChecked();

    fireEvent.click(sync);
    expect(sync).not.toBeChecked();
    expect(storage.get("iriebook.manuscript-scroll-sync")).toBe("false");

    const fontSize = screen.getByRole("combobox", { name: "editor.fontSize" });
    await chooseOptionAt(fontSize, 5);
    expect(fontSize).toHaveTextContent("editor.fontSizeOption");
    expect(storage.get("iriebook.manuscript-font-size")).toBe("22");

    const theme = screen.getByRole("combobox", { name: "editor.manuscriptTheme.label" });
    await chooseOption(theme, "editor.manuscriptTheme.old-book");
    expect(theme).toHaveTextContent("editor.manuscriptTheme.old-book");
    expect(storage.get("iriebook.manuscript-theme")).toBe("old-book");

    mounted.unmount();
    render(<TranslationAppearanceSettings />);
    expect(screen.getByRole("switch", { name: "editor.syncScroll" })).not.toBeChecked();
    expect(screen.getByRole("combobox", { name: "editor.fontSize" })).toHaveTextContent("editor.fontSizeOption");
    expect(screen.getByRole("combobox", { name: "editor.manuscriptTheme.label" })).toHaveTextContent("editor.manuscriptTheme.old-book");
  });
});
