import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SettingsDialog } from "./SettingsDialog";
import enCommon from "../i18n/locales/en/common.json";
import { installMemoryStorage } from "../test/memoryStorage";

describe("SettingsDialog", () => {
  beforeEach(() => {
    installMemoryStorage();
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("shows global settings with Ducesa companion controls", () => {
    render(<SettingsDialog open onOpenChange={vi.fn()} />);

    expect(screen.getByTestId("settings-dialog")).toBeInTheDocument();
    expect(screen.getByText("common.settings.title")).toBeInTheDocument();
    expect(screen.getByText("common.settings.description")).toBeInTheDocument();
    expect(screen.getByTestId("ducesa-settings")).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "cat.settings.show" })).toBeChecked();
    expect(
      screen.getByRole("button", { name: "cat.settings.position.reset" }),
    ).toBeDisabled();
  });

  it("resolves its title and description under the common locale namespace", () => {
    expect(enCommon.settings.title).toBe("Settings");
    expect(enCommon.settings.description).toBe("Application preferences.");
  });
});
