import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { Button } from "./button";

describe("Button", () => {
  afterEach(cleanup);

  it.each(["default", "sm", "lg"] as const)(
    "keeps the shared control text size for the %s size",
    (size) => {
      render(<Button size={size}>Action</Button>);
      const button = screen.getByRole("button", { name: "Action" });

      expect(button).toHaveClass("text-sm");
      expect(button).not.toHaveClass("text-xs");
    }
  );

  it("wraps direct text, fragment text and text-only spans with the shared vertical alignment", () => {
    render(
      <>
        <Button>
          <svg data-testid="direct-icon" />
          Direct
        </Button>
        <Button>
          <>
            <svg data-testid="fragment-icon" />
            Fragment
          </>
        </Button>
        <Button>
          <span className="sr-only sm:not-sr-only">Span label</span>
        </Button>
      </>,
    );

    const direct = screen.getByRole("button", { name: "Direct" });
    expect(direct.firstElementChild).toBe(screen.getByTestId("direct-icon"));
    expect(direct.querySelector("span")).toHaveClass("translate-y-[2.5px]");
    expect(direct.querySelector("span")).toHaveTextContent("Direct");

    const fragment = screen.getByRole("button", { name: "Fragment" });
    expect(fragment.firstElementChild).toBe(screen.getByTestId("fragment-icon"));
    expect(fragment.querySelector("span")).toHaveClass("translate-y-[2.5px]");
    expect(fragment.querySelector("span")).toHaveTextContent("Fragment");

    const spanLabel = screen.getByText("Span label");
    expect(spanLabel).toHaveClass("sr-only", "sm:not-sr-only", "translate-y-[2.5px]");
  });
});
