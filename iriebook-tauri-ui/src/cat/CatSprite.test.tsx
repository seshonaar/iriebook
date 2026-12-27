import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CatSprite } from "./CatSprite";
import { CAT_CLIPS } from "./atlas.generated";

describe("CatSprite", () => {
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("starts at frame zero of the selected clip sheet", () => {
    render(<CatSprite clip="idle" />);
    const sprite = screen.getByTestId("ducesa-sprite");
    expect(sprite).toHaveAttribute("data-clip", "idle");
    expect(sprite).toHaveAttribute("data-frame", "0");
    expect(sprite.style.backgroundImage).toContain(String(CAT_CLIPS.idle.sheet));
    expect(sprite.style.backgroundPosition).toBe("0px 0px");
  });

  it("cycles frames at the clip rate and loops idle clips", () => {
    vi.useFakeTimers();
    render(<CatSprite clip="idle" />);
    const sprite = screen.getByTestId("ducesa-sprite");
    const step = Math.round(1000 / CAT_CLIPS.idle.fps);
    act(() => { vi.advanceTimersByTime(step * 4); });
    expect(Number(sprite.getAttribute("data-frame"))).toBe(4);
    act(() => { vi.advanceTimersByTime(step * (CAT_CLIPS.idle.frames - 4)); });
    expect(sprite.getAttribute("data-frame")).toBe("0");
  });

  it("holds the last frame for one-shot clips", () => {
    vi.useFakeTimers();
    render(<CatSprite clip="hop" />);
    const sprite = screen.getByTestId("ducesa-sprite");
    const step = Math.round(1000 / CAT_CLIPS.hop.fps);
    act(() => { vi.advanceTimersByTime(step * 20); });
    expect(sprite.getAttribute("data-frame")).toBe(String(CAT_CLIPS.hop.frames - 1));
  });

  it("honours an explicit frame duration for a synced hop move", () => {
    vi.useFakeTimers();
    render(<CatSprite clip="hop" frameMs={100} />);
    const sprite = screen.getByTestId("ducesa-sprite");
    expect(sprite).toHaveAttribute("data-frame", "0");
    act(() => {
      vi.advanceTimersByTime(200);
    });
    expect(sprite).toHaveAttribute("data-frame", "2");
    act(() => {
      vi.advanceTimersByTime(1000);
    });
    expect(sprite).toHaveAttribute("data-frame", String(CAT_CLIPS.hop.frames - 1));
  });

  it("stays on frame zero when animation is off and flips direction", () => {
    vi.useFakeTimers();
    const { rerender } = render(<CatSprite clip="idle" animate={false} />);
    const sprite = screen.getByTestId("ducesa-sprite");
    act(() => { vi.advanceTimersByTime(2000); });
    expect(sprite.getAttribute("data-frame")).toBe("0");
    rerender(<CatSprite clip="idle" animate={false} direction={-1} />);
    expect(sprite.style.transform).toBe("scaleX(-1)");
  });
});
