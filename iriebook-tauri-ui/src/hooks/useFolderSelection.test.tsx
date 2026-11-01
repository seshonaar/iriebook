import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { useAppContext, type AppState } from "../contexts/AppContext";
import { setBooks, setFolder, setViewedBook } from "../contexts/actions";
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
    vi.mocked(commands.scanBooks).mockResolvedValue({ status: "error", error: "Translation editors still own this library" });
    const { result } = renderHook(() => useFolderSelection());
    await act(async () => { await result.current(); });
    expect(dispatch).not.toHaveBeenCalledWith(setFolder("/replacement"));
    expect(dispatch).not.toHaveBeenCalledWith(setBooks([]));
    expect(dispatch).not.toHaveBeenCalledWith(setViewedBook(0));
    expect(commands.saveSession).not.toHaveBeenCalled();
  });

  it("waits for scan approval before selecting the replacement", async () => {
    let finish!: (result: Awaited<ReturnType<typeof commands.scanBooks>>) => void;
    vi.mocked(commands.scanBooks).mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    const { result } = renderHook(() => useFolderSelection());
    let selection!: Promise<void>;
    await act(async () => { selection = result.current(); await Promise.resolve(); });
    expect(dispatch).not.toHaveBeenCalledWith(setFolder("/replacement"));
    await act(async () => { finish({ status: "ok", data: [] }); await selection; });
    expect(dispatch).toHaveBeenCalledWith(setFolder("/replacement"));
    expect(dispatch).toHaveBeenCalledWith(setBooks([]));
  });

  it("cancellation leaves the library and book list alone", async () => {
    vi.mocked(commands.selectFolder).mockResolvedValue({ status: "ok", data: null });
    const { result } = renderHook(() => useFolderSelection());
    await act(async () => { await result.current(); });
    expect(commands.scanBooks).not.toHaveBeenCalled();
    expect(dispatch).not.toHaveBeenCalledWith(setFolder("/replacement"));
  });
});
