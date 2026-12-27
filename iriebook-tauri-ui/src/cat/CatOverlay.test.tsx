import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CatOverlay } from "./CatOverlay";
import { emitCatSignal } from "./catEvents";
import { clearCatPosition, setCatPosition } from "./catPreferences";
import { installMemoryStorage } from "../test/memoryStorage";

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
  tag?: "div" | "button";
  activePanel?: boolean;
}) {
  const el = document.createElement(options.tag ?? "div");
  el.dataset.catPerch = options.kind;
  const left = options.left ?? 0;
  const right = options.right ?? 1024;
  const height = options.height ?? 32;
  el.getBoundingClientRect = () => rect(left, options.top, right - left, height);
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
  const listeners = new Set<() => void>();
  Object.defineProperty(window, "matchMedia", {
    configurable: true,
    writable: true,
    value: vi.fn().mockImplementation((query: string) => ({
      matches: query.includes("reduce") ? reduced : false,
      media: query,
      addEventListener: (_: string, listener: () => void) => listeners.add(listener),
      removeEventListener: (_: string, listener: () => void) => listeners.delete(listener),
      addListener: (listener: () => void) => listeners.add(listener),
      removeListener: (listener: () => void) => listeners.delete(listener),
      dispatchEvent: vi.fn(),
    })),
  });
}

function installFrameClock() {
  window.requestAnimationFrame = ((callback: FrameRequestCallback) =>
    window.setTimeout(() => callback(performance.now()), 16) as unknown as number);
  window.cancelAnimationFrame = ((id: number) => window.clearTimeout(id)) as typeof window.cancelAnimationFrame;
}

describe("Ducesa overlay", () => {
  let storage: Map<string, string>;

  beforeEach(() => {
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
    storage = installMemoryStorage();
    setViewport(1024, 800);
    Object.defineProperty(window, "matchMedia", {
      configurable: true,
      writable: true,
      value: vi.fn().mockImplementation((query: string) => ({
        matches: false,
        media: query,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
        addListener: vi.fn(),
        removeListener: vi.fn(),
        dispatchEvent: vi.fn(),
      })),
    });
  });

  afterEach(() => {
    cleanup();
    storage.clear();
    document.body.innerHTML = "";
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("sits on the status bar, is pettable and purrs with hearts and a bubble", () => {
    addPerch({ kind: "status", top: 768 });
    render(<CatOverlay />);

    const overlay = screen.getByTestId("ducesa-overlay");
    expect(overlay).toHaveClass("pointer-events-none");
    const cat = screen.getByTestId("ducesa-cat");
    expect(cat).toHaveAttribute("data-clip", "idle");
    expect(cat).toHaveAttribute("data-pettable", "true");
    expect(cat.style.transform).toContain("translate3d(464px");
    expect(screen.getByTestId("ducesa-sprite")).toHaveAttribute("data-clip", "idle");

    const petButton = screen.getByRole("button", { name: "cat.petLabel" });
    fireEvent.click(petButton);

    expect(cat).toHaveAttribute("data-clip", "purr");
    expect(screen.getByTestId("ducesa-sprite")).toHaveAttribute("data-clip", "purr");
    expect(screen.getByTestId("ducesa-bubble")).toHaveTextContent("cat.bubbles.purr");
    expect(screen.getAllByTestId("ducesa-heart").length).toBeGreaterThan(0);
  });

  it("is hidden while disabled in settings", () => {
    addPerch({ kind: "status", top: 768 });
    storage.set("iriebook.ducesa-enabled", "false");
    render(<CatOverlay />);
    expect(screen.queryByTestId("ducesa-overlay")).not.toBeInTheDocument();
  });

  it("stays click-through and un-pettable when perched on a real control", () => {
    addPerch({ kind: "control", top: 300, left: 200, right: 400, tag: "button" });
    render(<CatOverlay />);

    const cat = screen.getByTestId("ducesa-cat");
    expect(cat).toHaveAttribute("data-pettable", "false");
    expect(screen.getByTestId("ducesa-cat-visual")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "cat.petLabel" })).not.toBeInTheDocument();
  });

  it("respects reduced motion with a still sprite and no floating hearts", () => {
    mockReducedMotion(true);
    addPerch({ kind: "status", top: 768 });
    vi.useFakeTimers();
    render(<CatOverlay />);

    const cat = screen.getByTestId("ducesa-cat");
    const before = cat.style.transform;
    act(() => {
      vi.advanceTimersByTime(12000);
    });
    expect(screen.getByTestId("ducesa-sprite")).toHaveAttribute("data-frame", "0");
    expect(cat.style.transform).toBe(before);

    fireEvent.click(screen.getByRole("button", { name: "cat.petLabel" }));
    expect(cat).toHaveAttribute("data-clip", "idle");
    expect(screen.getByTestId("ducesa-bubble")).toHaveTextContent("cat.bubbles.purr");
    expect(screen.queryAllByTestId("ducesa-heart")).toHaveLength(0);
  });

  it("drags to a preferred spot, persists it and restores it after remount", () => {
    addPerch({ kind: "status", top: 768 });
    const { unmount } = render(<CatOverlay />);

    const petButton = screen.getByRole("button", { name: "cat.petLabel" });
    fireEvent.pointerDown(petButton, { pointerId: 1, button: 0, clientX: 512, clientY: 768 });
    fireEvent.pointerMove(petButton, { pointerId: 1, clientX: 462, clientY: 668 });
    expect(petButton).toHaveAttribute("data-dragging", "true");
    fireEvent.pointerUp(petButton, { pointerId: 1, clientX: 462, clientY: 668 });

    const stored = JSON.parse(storage.get("iriebook.ducesa-position") ?? "null");
    expect(stored).toEqual({ x: 462, y: 668 });
    expect(screen.getByTestId("ducesa-cat").style.transform).toContain("translate3d(414px");

    unmount();
    render(<CatOverlay />);
    const cat = screen.getByTestId("ducesa-cat");
    expect(cat).toHaveAttribute("data-pettable", "true");
    expect(cat.style.transform).toContain("translate3d(414px");
    expect(cat.style.transform).toContain("579.2px");
  });

  it("returns home when the saved position is reset", () => {
    addPerch({ kind: "status", top: 768 });
    setCatPosition({ x: 462, y: 668 });
    render(<CatOverlay />);
    expect(screen.getByTestId("ducesa-cat").style.transform).toContain("translate3d(414px");

    act(() => {
      clearCatPosition();
    });
    expect(screen.getByTestId("ducesa-cat").style.transform).toContain("translate3d(464px");
  });

  it("hops to the active tab panel when the tab changes", () => {
    installFrameClock();
    addPerch({ kind: "status", top: 768 });
    addPerch({ kind: "panel", top: 300, left: 100, right: 500, activePanel: true });
    vi.useFakeTimers();
    render(<CatOverlay />);

    act(() => {
      emitCatSignal({ type: "tab-change" });
    });
    expect(screen.getByTestId("ducesa-cat")).toHaveAttribute("data-clip", "hop");

    act(() => {
      vi.advanceTimersByTime(1200);
    });
    const cat = screen.getByTestId("ducesa-cat");
    expect(cat).toHaveAttribute("data-clip", "idle");
    expect(cat.style.transform).toContain("translate3d(252px");
    expect(cat.style.transform).toContain("211.2px");
    expect(cat).toHaveAttribute("data-pettable", "true");
  });

  it("waits for a lazily mounted active panel before hopping on tab change", () => {
    installFrameClock();
    addPerch({ kind: "status", top: 768 });
    vi.useFakeTimers();
    render(<CatOverlay />);

    act(() => {
      emitCatSignal({ type: "tab-change" });
    });
    expect(screen.getByTestId("ducesa-cat")).toHaveAttribute("data-clip", "idle");

    act(() => {
      vi.advanceTimersByTime(50);
    });
    addPerch({ kind: "panel", top: 300, left: 100, right: 500, activePanel: true });
    act(() => {
      vi.advanceTimersByTime(120);
    });
    expect(screen.getByTestId("ducesa-cat")).toHaveAttribute("data-clip", "hop");

    act(() => {
      vi.advanceTimersByTime(1200);
    });
    const cat = screen.getByTestId("ducesa-cat");
    expect(cat).toHaveAttribute("data-clip", "idle");
    expect(cat.style.transform).toContain("translate3d(252px");
    expect(cat.style.transform).toContain("211.2px");
    expect(cat).toHaveAttribute("data-pettable", "true");
  });

  it("reacts happily to good moments and with concern to errors", () => {
    addPerch({ kind: "status", top: 768 });
    render(<CatOverlay />);

    act(() => {
      emitCatSignal({ type: "happy" });
    });
    expect(screen.getByTestId("ducesa-cat")).toHaveAttribute("data-clip", "hop");
    expect(screen.getByTestId("ducesa-bubble")).toBeInTheDocument();

    act(() => {
      emitCatSignal({ type: "concern" });
    });
    expect(screen.getByTestId("ducesa-cat")).toHaveAttribute("data-clip", "idle");
    expect(["cat.bubbles.concern", "cat.bubbles.prrt"]).toContain(
      screen.getByTestId("ducesa-bubble").textContent,
    );
  });
});
