import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AppProvider } from "../contexts/AppContext";
import { MenuBar } from "./MenuBar";
import { installMemoryStorage } from "../test/memoryStorage";

vi.mock("@tauri-apps/api/app", () => ({
  getVersion: vi.fn(() => Promise.resolve("0.0.0")),
}));

describe("MenuBar settings entry", () => {
  let storage: Map<string, string>;

  beforeEach(() => {
    storage = installMemoryStorage();
  });

  afterEach(() => {
    cleanup();
    storage.clear();
    vi.unstubAllGlobals();
  });

  it("opens the settings dialog from the gear button and can hide Ducesa", async () => {
    render(
      <AppProvider>
        <MenuBar />
      </AppProvider>,
    );

    const open = screen.getByTestId("open-settings");
    expect(open).toHaveAttribute("aria-label", "common.settings.open");
    fireEvent.click(open);

    expect(screen.getByTestId("settings-dialog")).toBeInTheDocument();
    const toggle = screen.getByRole("switch", { name: "cat.settings.show" });
    expect(toggle).toBeChecked();
    fireEvent.click(toggle);
    expect(toggle).not.toBeChecked();
    expect(storage.get("iriebook.ducesa-enabled")).toBe("false");
    await act(async () => {
      await Promise.resolve();
    });
  });
});
