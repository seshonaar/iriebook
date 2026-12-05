//! Acceptance for opening the library owner recovery panel on demand.

import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { setLibraryRecoveryOpen } from "../contexts/actions";
import { MenuBar } from "./MenuBar";

vi.mock("@tauri-apps/api/app", () => ({
  getVersion: vi.fn(() => Promise.resolve("0.0.0")),
}));

function RecoveryProbe() {
  const { state, dispatch } = useAppContext();
  return (
    <>
      <span data-testid="recovery-open">{String(state.libraryRecoveryOpen)}</span>
      <button
        type="button"
        onClick={() => dispatch(setLibraryRecoveryOpen(false))}
      >
        reset
      </button>
    </>
  );
}

async function openHelp(user: ReturnType<typeof userEvent.setup>) {
  const trigger = screen.getByText(
    (content, element) =>
      element?.tagName === "BUTTON" &&
      (content === "Help" || content === "menu.help.title")
  );
  await user.click(trigger);
}

function recoveryItem() {
  return screen.getByRole("menuitem", {
    name: /Inspect active library|menu\.help\.libraryRecovery/,
  });
}

describe("MenuBar library recovery acceptance", () => {
  afterEach(cleanup);

  it("starts closed and opens on demand from Help, again after dismissal", async () => {
    const user = userEvent.setup();
    render(
      <AppProvider>
        <RecoveryProbe />
        <MenuBar currentFolder="/library" />
      </AppProvider>
    );

    expect(screen.getByTestId("recovery-open")).toHaveTextContent("false");

    await openHelp(user);
    expect(recoveryItem()).toBeEnabled();
    await user.click(recoveryItem());
    expect(screen.getByTestId("recovery-open")).toHaveTextContent("true");

    await user.click(screen.getByRole("button", { name: "reset" }));
    expect(screen.getByTestId("recovery-open")).toHaveTextContent("false");

    await openHelp(user);
    await user.click(recoveryItem());
    expect(screen.getByTestId("recovery-open")).toHaveTextContent("true");
  });

  it("disables the Help action when no library is active", async () => {
    const user = userEvent.setup();
    render(
      <AppProvider>
        <MenuBar currentFolder={null} />
      </AppProvider>
    );

    await openHelp(user);
    const item = recoveryItem();
    expect(item).toHaveAttribute("aria-disabled", "true");
    expect(item).toHaveAttribute("data-disabled");
  });
});
