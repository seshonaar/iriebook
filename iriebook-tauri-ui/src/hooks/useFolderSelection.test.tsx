import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { useAppContext, type AppState } from "../contexts/AppContext";
import { setLibraryView } from "../contexts/actions";
import { useFolderSelection } from "./useFolderSelection";

vi.mock("../contexts/AppContext", () => ({ useAppContext: vi.fn() }));

describe("folder selection preserves the current library until scan succeeds", () => {
  const dispatch = vi.fn();
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(useAppContext).mockReturnValue({ state: { selectedFolder: "/original" } as AppState, dispatch });
    vi.mocked(commands.selectFolder).mockResolvedValue({ status: "ok", data: "/replacement" });
  });

  it("does not select or persist a replacement when owner settlement is refused", async () => {
    vi.mocked(commands.editorialSwitchLibrary).mockResolvedValue({ status: "error", error: "Translation editors still own this library" });
    const { result } = renderHook(() => useFolderSelection());
    await act(async () => { await result.current(); });
    expect(dispatch).not.toHaveBeenCalledWith(setLibraryView("/replacement", [], null));
    expect(commands.saveSession).not.toHaveBeenCalled();
    expect(commands.editorialSwitchLibrary).toHaveBeenCalledWith({ workspace_path: "/original", destination: "/replacement", editors: [] });
    expect(commands.scanBooks).not.toHaveBeenCalled();
  });

  it("waits for scan approval before selecting the replacement", async () => {
    let finish!: (result: Awaited<ReturnType<typeof commands.editorialSwitchLibrary>>) => void;
    vi.mocked(commands.editorialSwitchLibrary).mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    const { result } = renderHook(() => useFolderSelection());
    let selection!: Promise<void>;
    await act(async () => { selection = result.current(); await Promise.resolve(); });
    expect(dispatch).not.toHaveBeenCalledWith(setLibraryView("/replacement", [], null));
    await act(async () => { await result.current(); });
    expect(commands.selectFolder).toHaveBeenCalledTimes(1);
    await act(async () => { finish({ status: "ok", data: { books: [], settlements: [], error: null } }); await selection; });
    // One atomic view replacement, so no frame pairs the new folder with the old catalog.
    expect(dispatch).toHaveBeenCalledWith(setLibraryView("/replacement", [], null));
    expect(vi.mocked(dispatch).mock.calls.filter(([action]) => action.type === "SET_LIBRARY_VIEW")).toHaveLength(1);
  });

  it("initial selection uses the existing scan initialization path", async () => {
    vi.mocked(useAppContext).mockReturnValue({ state: { selectedFolder: null } as AppState, dispatch });
    vi.mocked(commands.scanBooks).mockResolvedValue({ status: "ok", data: [] });
    const { result } = renderHook(() => useFolderSelection());
    await act(async () => { await result.current(); });
    expect(commands.scanBooks).toHaveBeenCalledWith("/replacement");
    expect(commands.editorialSwitchLibrary).not.toHaveBeenCalled();
    expect(dispatch).toHaveBeenCalledWith(setLibraryView("/replacement", [], null));
  });

  it("cancellation leaves the library and book list alone", async () => {
    vi.mocked(commands.selectFolder).mockResolvedValue({ status: "ok", data: null });
    const { result } = renderHook(() => useFolderSelection());
    await act(async () => { await result.current(); });
    expect(commands.scanBooks).not.toHaveBeenCalled();
    expect(dispatch).not.toHaveBeenCalledWith(setLibraryView("/replacement", [], null));
  });
});
