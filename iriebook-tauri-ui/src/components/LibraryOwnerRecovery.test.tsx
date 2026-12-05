import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { useAppContext, type AppState } from "../contexts/AppContext";
import { setLibraryRecoveryOpen, setLibraryView } from "../contexts/actions";
import { LibraryOwnerRecovery } from "./LibraryOwnerRecovery";

vi.mock("../contexts/AppContext", () => ({ useAppContext: vi.fn() }));
describe("explicit owner-status reattachment after an uncertain switch reply", () => {
  const dispatch = vi.fn();
  const status = { library_path: "/actual", generation: "observed-generation" };
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(useAppContext).mockReturnValue({ state: { selectedFolder: "/previous", viewedBookIndex: 2 } as AppState, dispatch });
    vi.mocked(commands.editorialInspectLibraryStatus).mockResolvedValue({ status: "ok", data: status });
  });
  it("does not dispatch on inspection and confirms only the displayed owner generation", async () => {
    vi.mocked(commands.editorialConfirmLibraryStatus).mockResolvedValue({ status: "ok", data: { status, presentation_path: "/actual", books: [] } });
    render(<LibraryOwnerRecovery />);
    fireEvent.click(screen.getByRole("button", { name: "editor.owner.inspect" }));
    await screen.findByText("/actual");
    expect(dispatch).not.toHaveBeenCalled();
    expect(commands.editorialSwitchLibrary).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "editor.owner.confirm" }));
    await waitFor(() => expect(dispatch).toHaveBeenCalledWith(setLibraryView("/actual", [], null)));
    expect(commands.editorialConfirmLibraryStatus).toHaveBeenCalledWith(status, "/previous");
    expect(dispatch).toHaveBeenCalledWith(setLibraryRecoveryOpen(false));
    expect(commands.scanBooks).not.toHaveBeenCalled();
  });
  it("closes without inspecting or changing the display", () => {
    render(<LibraryOwnerRecovery />);
    fireEvent.click(screen.getByRole("button", { name: "editor.owner.close" }));
    expect(dispatch).toHaveBeenCalledWith(setLibraryRecoveryOpen(false));
    expect(commands.editorialInspectLibraryStatus).not.toHaveBeenCalled();
  });

  it("ignores an inspected status without reattaching or switching", async () => {
    render(<LibraryOwnerRecovery />);
    fireEvent.click(screen.getByRole("button", { name: "editor.owner.inspect" }));
    await screen.findByText("/actual");

    fireEvent.click(screen.getByRole("button", { name: "editor.owner.ignore" }));

    await waitFor(() => expect(screen.queryByText("/actual")).not.toBeInTheDocument());
    expect(dispatch).toHaveBeenCalledWith(setLibraryRecoveryOpen(false));
    expect(dispatch).not.toHaveBeenCalledWith(expect.objectContaining({ type: "SET_LIBRARY_VIEW" }));
    expect(commands.editorialConfirmLibraryStatus).not.toHaveBeenCalled();
  });

  it("a stale confirmation leaves selection unchanged and requires another explicit inspection", async () => {
    vi.mocked(commands.editorialConfirmLibraryStatus).mockResolvedValue({ status: "error", error: "Ownership changed after inspection" });
    render(<LibraryOwnerRecovery />);
    fireEvent.click(screen.getByRole("button", { name: "editor.owner.inspect" }));
    await screen.findByText("/actual");
    fireEvent.click(screen.getByRole("button", { name: "editor.owner.confirm" }));
    await screen.findByRole("alert");
    expect(dispatch).not.toHaveBeenCalled();
    expect(commands.editorialInspectLibraryStatus).toHaveBeenCalledTimes(1);
  });

  it("does not reset the active book when reattaching the same displayed library", async () => {
    vi.mocked(commands.editorialConfirmLibraryStatus).mockResolvedValue({ status: "ok", data: {
      status, presentation_path: "/previous", books: [],
    } });
    render(<LibraryOwnerRecovery />);
    fireEvent.click(screen.getByRole("button", { name: "editor.owner.inspect" }));
    await screen.findByText("/actual");
    fireEvent.click(screen.getByRole("button", { name: "editor.owner.confirm" }));
    await waitFor(() => expect(dispatch).toHaveBeenCalledWith(setLibraryView("/previous", [], 2)));
  });
});
