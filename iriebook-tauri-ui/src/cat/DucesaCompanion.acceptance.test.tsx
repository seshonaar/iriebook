//! Independent acceptance for Ducesa, the presentation-only office cat.
//!
//! Pins the visible acceptance contract rather than the internal helpers:
//! side-view walk/hop sheets selected on real movement, calm reduced-motion
//! behavior, persisted show/hide + dragged pin with reset, and Git save
//! success/failure driving only cat presentation through the production hook.

import { act, cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { useAppContext, type AppState } from "../contexts/AppContext";
import { useGitOperations } from "../hooks/useGitOperations";
import { installMemoryStorage } from "../test/memoryStorage";
import { CatOverlay } from "./CatOverlay";
import { CatSettingsSection } from "./CatSettingsSection";
import { emitCatSignal } from "./catEvents";

vi.mock("../contexts/AppContext", () => ({ useAppContext: vi.fn() }));

function rect(left: number, top: number, width: number, height: number): DOMRect {
  return {
    x: left,
    y: top,
    left,
    top,
    width,
    height,
    right: left + width,
    bottom: top + height,
    toJSON: () => ({}),
  } as DOMRect;
}

function addPerch(options: {
  kind: string;
  left?: number;
  right?: number;
  top: number;
  height?: number;
  activePanel?: boolean;
}) {
  const el = document.createElement("div");
  el.dataset.catPerch = options.kind;
  const left = options.left ?? 0;
  const right = options.right ?? 1024;
  el.getBoundingClientRect = () => rect(left, options.top, right - left, options.height ?? 32);
  if (options.activePanel) {
    const panel = document.createElement("div");
    panel.setAttribute("role", "tabpanel");
    panel.dataset.state = "active";
    panel.appendChild(el);
    document.body.appendChild(panel);
  } else {
    document.body.appendChild(el);
  }
  return el;
}

function setViewport(width: number, height: number) {
  Object.defineProperty(window, "innerWidth", { value: width, configurable: true });
  Object.defineProperty(window, "innerHeight", { value: height, configurable: true });
}

function mockReducedMotion(reduced: boolean) {
  Object.defineProperty(window, "matchMedia", {
    configurable: true,
    writable: true,
    value: vi.fn().mockImplementation((query: string) => ({
      matches: query.includes("reduce") ? reduced : false,
      media: query,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      addListener: vi.fn(),
      removeListener: vi.fn(),
      dispatchEvent: vi.fn(),
    })),
  });
}

function installFrameClock() {
  window.requestAnimationFrame = ((callback: FrameRequestCallback) =>
    window.setTimeout(() => callback(performance.now()), 16) as unknown as number);
  window.cancelAnimationFrame = ((id: number) => window.clearTimeout(id)) as typeof window.cancelAnimationFrame;
}

function installPointerEvents() {
  class TestPointerEvent extends MouseEvent {
    pointerId: number;
    pointerType = "mouse";
    constructor(type: string, init: PointerEventInit = {}) {
      super(type, init);
      this.pointerId = init.pointerId ?? 0;
    }
  }
  Object.defineProperty(window, "PointerEvent", {
    configurable: true,
    writable: true,
    value: TestPointerEvent,
  });
}

describe("Ducesa office cat acceptance", () => {
  let storage: Map<string, string>;

  beforeEach(() => {
    storage = installMemoryStorage();
    setViewport(1024, 800);
    mockReducedMotion(false);
    installPointerEvents();
  });

  afterEach(() => {
    cleanup();
    document.body.innerHTML = "";
    vi.useRealTimers();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    storage.clear();
  });

  it("walks and hops with side-view sheets, turns direction, and lands on the active panel", async () => {
    installFrameClock();
    addPerch({ kind: "status", top: 768 });
    addPerch({ kind: "panel", top: 300, left: 100, right: 500, activePanel: true });
    // CatOverlay captures Math.random at module load, so load a fresh module graph
    // after seeding the random source for a deterministic walk.
    vi.resetModules();
    vi.spyOn(Math, "random").mockReturnValue(0.4);
    const { CatOverlay: SeededOverlay } = await import("./CatOverlay");
    const { emitCatSignal: emitSeededSignal } = await import("./catEvents");
    vi.useFakeTimers();
    render(<SeededOverlay />);

    const cat = screen.getByTestId("ducesa-cat");
    const sprite = screen.getByTestId("ducesa-sprite");
    expect(cat).toHaveAttribute("data-clip", "idle");
    expect(sprite.style.backgroundImage).toContain("ducesa-idle");

    // First ambient decision: 2400 + 0.4 * 1800 = 3120ms, then a leftward walk.
    await act(async () => {
      await vi.advanceTimersByTimeAsync(3120);
    });
    expect(cat).toHaveAttribute("data-clip", "walk");
    const walkingSprite = screen.getByTestId("ducesa-sprite");
    expect(walkingSprite).toHaveAttribute("data-clip", "walk");
    expect(walkingSprite.style.backgroundImage).toContain("ducesa-walk");
    expect(walkingSprite.style.backgroundImage).not.toContain("ducesa-idle");
    expect(walkingSprite.style.transform).toBe("scaleX(-1)");

    await act(async () => {
      await vi.advanceTimersByTimeAsync(120);
    });
    expect(cat).toHaveAttribute("data-clip", "walk");
    expect(cat.style.transform).not.toContain("translate3d(464px");

    // 58px at 0.07px/ms = 829ms. The walk lands back on the status bar.
    await act(async () => {
      await vi.advanceTimersByTimeAsync(900);
    });
    expect(cat).toHaveAttribute("data-clip", "idle");
    expect(cat.style.transform).toContain("translate3d(406px");
    expect(cat).toHaveAttribute("data-pettable", "true");

    await act(async () => {
      emitSeededSignal({ type: "tab-change" });
    });
    expect(cat).toHaveAttribute("data-clip", "hop");
    const hoppingSprite = screen.getByTestId("ducesa-sprite");
    expect(hoppingSprite).toHaveAttribute("data-clip", "hop");
    expect(hoppingSprite.style.backgroundImage).toContain("ducesa-hop");
    expect(hoppingSprite.style.backgroundImage).not.toContain("ducesa-walk");
    expect(hoppingSprite.style.transform).toBe("scaleX(-1)");

    // Hops last 700–1100ms; advance past the hop and still before its next hold.
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1200);
    });
    expect(cat).toHaveAttribute("data-clip", "idle");
    expect(cat.style.transform).toContain("translate3d(252px");
    expect(cat.style.transform).toContain("211.2px");
    expect(cat).toHaveAttribute("data-pettable", "true");
  });

  it("stays calm under reduced motion: no movement, no hop, no hearts, still sprite", async () => {
    installFrameClock();
    mockReducedMotion(true);
    addPerch({ kind: "status", top: 768 });
    addPerch({ kind: "panel", top: 300, left: 100, right: 500, activePanel: true });
    vi.spyOn(Math, "random").mockReturnValue(0.2);
    vi.useFakeTimers();
    render(<CatOverlay />);

    const cat = screen.getByTestId("ducesa-cat");
    const sprite = screen.getByTestId("ducesa-sprite");
    const homeTransform = cat.style.transform;
    expect(cat).toHaveAttribute("data-clip", "idle");
    const seen = new Set<string>(["idle"]);

    for (let step = 0; step < 80; step += 1) {
      await act(async () => {
        await vi.advanceTimersByTimeAsync(250);
      });
      const clip = cat.getAttribute("data-clip") ?? "";
      seen.add(clip);
      expect(["idle", "sleep", "meow"]).toContain(clip);
      expect(cat.style.transform).toBe(homeTransform);
      expect(sprite).toHaveAttribute("data-frame", "0");
      expect(screen.queryAllByTestId("ducesa-heart")).toHaveLength(0);
    }

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "cat.petLabel" }));
    });
    expect(cat).toHaveAttribute("data-clip", "idle");
    expect(screen.getByTestId("ducesa-bubble")).toHaveTextContent("cat.bubbles.purr");
    expect(screen.queryAllByTestId("ducesa-heart")).toHaveLength(0);
    expect(cat.style.transform).toBe(homeTransform);

    act(() => {
      emitCatSignal({ type: "tab-change" });
    });
    expect(cat).toHaveAttribute("data-clip", "idle");
    expect(cat.style.transform).toBe(homeTransform);

    act(() => {
      emitCatSignal({ type: "happy" });
    });
    expect(cat).toHaveAttribute("data-clip", "idle");
    expect(["happy", "mrrp", "mew"]).toContain(
      screen.getByTestId("ducesa-bubble").getAttribute("data-bubble"),
    );
    expect(screen.queryAllByTestId("ducesa-heart")).toHaveLength(0);
    expect(cat.style.transform).toBe(homeTransform);
  });

  it("persists show/hide and a dragged pin across remounts, then resets to the home perch", () => {
    addPerch({ kind: "status", top: 768 });
    const first = render(
      <>
        <CatOverlay />
        <CatSettingsSection />
      </>,
    );

    expect(screen.getByTestId("ducesa-overlay")).toBeInTheDocument();
    const toggle = screen.getByRole("switch", { name: "cat.settings.show" });
    expect(toggle).toBeChecked();
    const reset = screen.getByRole("button", { name: "cat.settings.position.reset" });
    expect(reset).toBeDisabled();

    fireEvent.click(toggle);
    expect(screen.queryByTestId("ducesa-overlay")).not.toBeInTheDocument();
    expect(storage.get("iriebook.ducesa-enabled")).toBe("false");
    first.unmount();

    const second = render(
      <>
        <CatOverlay />
        <CatSettingsSection />
      </>,
    );
    expect(screen.queryByTestId("ducesa-overlay")).not.toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "cat.settings.show" })).not.toBeChecked();
    fireEvent.click(screen.getByRole("switch", { name: "cat.settings.show" }));
    expect(storage.get("iriebook.ducesa-enabled")).toBe("true");
    expect(screen.getByTestId("ducesa-overlay")).toBeInTheDocument();

    const petButton = screen.getByRole("button", { name: "cat.petLabel" });
    fireEvent.pointerDown(petButton, { pointerId: 7, button: 0, clientX: 512, clientY: 768 });
    fireEvent.pointerMove(petButton, { pointerId: 7, clientX: 402, clientY: 618 });
    expect(petButton).toHaveAttribute("data-dragging", "true");
    fireEvent.pointerUp(petButton, { pointerId: 7, clientX: 402, clientY: 618 });
    expect(JSON.parse(storage.get("iriebook.ducesa-position") ?? "null")).toEqual({ x: 402, y: 618 });
    expect(screen.getByTestId("ducesa-cat")).toHaveAttribute("data-pettable", "true");
    const enabledReset = screen.getByRole("button", { name: "cat.settings.position.reset" });
    expect(enabledReset).toBeEnabled();
    expect(screen.getByText("cat.settings.position.hintChosen")).toBeInTheDocument();
    second.unmount();

    const third = render(
      <>
        <CatOverlay />
        <CatSettingsSection />
      </>,
    );
    const restored = screen.getByTestId("ducesa-cat");
    expect(restored.style.transform).toContain("translate3d(354px");
    expect(restored.style.transform).toContain("529.2px");
    expect(restored).toHaveAttribute("data-pettable", "true");
    expect(screen.getByRole("button", { name: "cat.settings.position.reset" })).toBeEnabled();

    fireEvent.click(screen.getByRole("button", { name: "cat.settings.position.reset" }));
    expect(storage.has("iriebook.ducesa-position")).toBe(false);
    expect(screen.getByTestId("ducesa-cat").style.transform).toContain("translate3d(464px");
    expect(screen.getByRole("button", { name: "cat.settings.position.reset" })).toBeDisabled();
    expect(screen.getByText("cat.settings.position.hint")).toBeInTheDocument();
    third.unmount();
  });

  it("Git save success and failure drive cat presentation only, with no stored preference changes", async () => {
    addPerch({ kind: "status", top: 768 });
    const dispatch = vi.fn();
    vi.mocked(useAppContext).mockReturnValue({
      state: {
        selectedFolder: "/library",
        gitOperationInProgress: false,
        gitAuthStatus: { status: "NotAuthenticated" },
      } as AppState,
      dispatch,
    });
    vi.mocked(commands.gitGetWorkspaceMode).mockResolvedValue({ status: "ok", data: "LocalRevision" });
    vi.mocked(commands.gitCheckInitialized).mockResolvedValue({ status: "ok", data: true });
    vi.mocked(commands.gitGetStatus).mockResolvedValue({ status: "ok", data: { status: "Clean" } });
    vi.spyOn(Math, "random").mockReturnValue(0);

    const { result } = renderHook(() => useGitOperations());
    render(<CatOverlay />);
    const cat = screen.getByTestId("ducesa-cat");
    const homeTransform = cat.style.transform;

    act(() => {
      result.current.setCommitMessage("Acceptance save");
      result.current.openCommitDialog();
    });
    vi.mocked(commands.editorialGitSave).mockResolvedValue({
      status: "ok",
      data: { settlements: [], message: "Saved", error: null, conflict: null },
    });
    await act(async () => {
      await result.current.handleSave();
    });
    expect(cat).toHaveAttribute("data-clip", "hop");
    expect(["happy", "mrrp", "mew"]).toContain(
      screen.getByTestId("ducesa-bubble").getAttribute("data-bubble"),
    );
    expect(cat.style.transform).toBe(homeTransform);
    expect(storage.has("iriebook.ducesa-enabled")).toBe(false);
    expect(storage.has("iriebook.ducesa-position")).toBe(false);

    act(() => {
      result.current.setCommitMessage("Acceptance failure");
    });
    vi.mocked(commands.editorialGitSave).mockResolvedValue({
      status: "error",
      error: "disk is read-only",
    });
    await act(async () => {
      await result.current.handleSave();
    });
    expect(cat).toHaveAttribute("data-clip", "idle");
    expect(["concern", "prrt"]).toContain(
      screen.getByTestId("ducesa-bubble").getAttribute("data-bubble"),
    );
    expect(cat.style.transform).toBe(homeTransform);
    expect(storage.has("iriebook.ducesa-enabled")).toBe(false);
    expect(storage.has("iriebook.ducesa-position")).toBe(false);
  });
});
