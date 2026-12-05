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
});
