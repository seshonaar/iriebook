import { describe, it, expect } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { AppProvider, useAppContext } from "../contexts/AppContext";
import { addLogEntry } from "../contexts/actions";
import { StatusBar } from "./StatusBar";

function Harness() {
  const { dispatch } = useAppContext();
  return (
    <>
      <button
        type="button"
        onClick={() =>
          dispatch(addLogEntry({ message: "Validation failed", type: "error" }))
        }
      >
        emit error
      </button>
      <StatusBar />
    </>
  );
}

describe("StatusBar", () => {
  it("draws attention to the log button for a new error and clears it when opened", async () => {
    render(
      <AppProvider>
        <Harness />
      </AppProvider>
    );

    const logButton = screen.getByRole("button", {
      name: "log.statusBar.showLog",
    });
    expect(logButton).toHaveAttribute("data-attention", "false");

    fireEvent.click(screen.getByRole("button", { name: "emit error" }));
    await waitFor(() =>
      expect(logButton).toHaveAttribute("data-attention", "true")
    );

    fireEvent.click(logButton);
    expect(logButton).toHaveAttribute("data-attention", "false");
  });
});
