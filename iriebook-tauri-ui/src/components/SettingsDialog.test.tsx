import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SettingsDialog } from "./SettingsDialog";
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
    expect(screen.getByText("settings.title")).toBeInTheDocument();
    expect(screen.getByText("settings.description")).toBeInTheDocument();
    expect(screen.getByTestId("ducesa-settings")).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "cat.settings.show" })).toBeChecked();
    expect(
      screen.getByRole("button", { name: "cat.settings.position.reset" }),
    ).toBeDisabled();
  });
});
