//! Acceptance for the unified control typography.
//!
//! Every Button size now carries the shared `text-sm` control text style; the
//! size variants keep only their height/padding hierarchy. jsdom does not
//! compute Tailwind's CSS variables, so the 14 px value is pinned by the class
//! contract (`text-sm` = 0.875rem) and the built stylesheet, not by a layout
//! measurement.

import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { Button } from "./button";

describe("Button typography acceptance", () => {
  afterEach(cleanup);

  it.each(["default", "sm", "lg"] as const)(
    "keeps the %s size at the shared control text size",
    (size) => {
      render(<Button size={size}>Action</Button>);
      const button = screen.getByRole("button", { name: "Action" });

      expect(button).toHaveClass("text-sm");
      expect(button).not.toHaveClass("text-xs");
    }
  );

  it("keeps the size hierarchy in height and padding only", () => {
    render(
      <>
        <Button size="default">Default</Button>
        <Button size="sm">Small</Button>
        <Button size="lg">Large</Button>
      </>
    );

    const defaultButton = screen.getByRole("button", { name: "Default" });
    const small = screen.getByRole("button", { name: "Small" });
    const large = screen.getByRole("button", { name: "Large" });

    expect(defaultButton).toHaveClass("h-9", "px-4", "py-2");
    expect(small).toHaveClass("h-8", "px-3");
    expect(large).toHaveClass("h-10", "px-8");
    for (const button of [defaultButton, small, large]) {
      expect(button).toHaveClass("whitespace-nowrap", "text-sm");
      expect(button).not.toHaveClass("text-xs");
    }
  });

  it("keeps the primary/outline hierarchy distinct", () => {
    render(
      <>
        <Button>Primary</Button>
        <Button variant="outline">Outline</Button>
      </>
    );

    const primary = screen.getByRole("button", { name: "Primary" });
    const outline = screen.getByRole("button", { name: "Outline" });

    expect(primary).toHaveClass("bg-primary", "text-primary-foreground");
    expect(outline).toHaveClass("border", "border-input", "bg-background");
  });
});
