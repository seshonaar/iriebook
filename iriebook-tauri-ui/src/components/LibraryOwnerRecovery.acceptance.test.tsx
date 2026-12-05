//! Acceptance for the recovery panel's read-only inspection surface.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { commands } from "../bindings";
import { useAppContext, type AppState } from "../contexts/AppContext";
import { LibraryOwnerRecovery } from "./LibraryOwnerRecovery";

vi.mock("../contexts/AppContext", () => ({ useAppContext: vi.fn() }));

describe("LibraryOwnerRecovery inspection acceptance", () => {
  const dispatch = vi.fn();
  const status = { library_path: "/actual-library", generation: "observed-generation" };

  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(useAppContext).mockReturnValue({
      state: { selectedFolder: "/displayed-library", viewedBookIndex: 0 } as AppState,
      dispatch,
    });
    vi.mocked(commands.editorialInspectLibraryStatus).mockResolvedValue({
      status: "ok",
      data: status,
    });
  });

  it("shows the displayed and actual owners without changing the display", async () => {
    render(<LibraryOwnerRecovery />);

    fireEvent.click(screen.getByRole("button", { name: "editor.owner.inspect" }));

    await screen.findByText("/actual-library");
    expect(screen.getByText("/displayed-library")).toBeInTheDocument();
    expect(screen.getByText("observed-generation")).toBeInTheDocument();
    expect(dispatch).not.toHaveBeenCalled();
    expect(commands.editorialConfirmLibraryStatus).not.toHaveBeenCalled();
    expect(commands.editorialSwitchLibrary).not.toHaveBeenCalled();
  });
});
