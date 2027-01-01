import { useState } from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { Select, type SelectOption } from "./select";

const OPTIONS: SelectOption[] = [
  { value: "", label: "None" },
  { value: "alpha", label: "Alpha" },
  { value: "beta", label: "Beta" },
  ...Array.from({ length: 40 }, (_, index) => ({
    value: `model-${index}`,
    label: `Model ${index}`,
  })),
];

function Harness({ disabled = false }: { disabled?: boolean }) {
  const [value, setValue] = useState("");
  return (
    <div>
      <label htmlFor="widget-select">Choice</label>
      <Select
        id="widget-select"
        value={value}
        onChange={setValue}
        options={OPTIONS}
        disabled={disabled}
      />
      <output data-testid="selected">{value}</output>
    </div>
  );
}

describe("Select", () => {
  it("portals its options and selects one, including the last item in a long list", async () => {
    const user = userEvent.setup();
    const { container } = render(<Harness />);

    await user.click(screen.getByRole("combobox", { name: "Choice" }));
    expect(screen.getByRole("option", { name: "Model 39" }).closest("[role='listbox']")?.parentElement)
      .not.toBe(container);

    await user.click(screen.getByRole("option", { name: "Model 39" }));
    expect(screen.getByTestId("selected")).toHaveTextContent("model-39");
    expect(screen.getByRole("combobox", { name: "Choice" })).toHaveTextContent("Model 39");
  });

  it("keeps the empty-value option distinct from a placeholder", async () => {
    const user = userEvent.setup();
    render(<Harness />);

    await user.click(screen.getByRole("combobox", { name: "Choice" }));
    await user.click(screen.getByRole("option", { name: "Alpha" }));
    expect(screen.getByTestId("selected")).toHaveTextContent("alpha");

    await user.click(screen.getByRole("combobox", { name: "Choice" }));
    await user.click(screen.getByRole("option", { name: "None" }));
    expect(screen.getByTestId("selected")).toHaveTextContent("");
    expect(screen.getByRole("combobox", { name: "Choice" })).toHaveTextContent("None");
  });

  it("supports keyboard selection and does not open when disabled", async () => {
    const user = userEvent.setup();
    const { rerender } = render(<Harness />);
    const trigger = screen.getByRole("combobox", { name: "Choice" });
    trigger.focus();
    await user.keyboard("{ArrowDown}");
    expect(await screen.findByRole("option", { name: "Alpha" })).toBeVisible();
    await user.keyboard("{ArrowDown}{Enter}");
    expect(screen.getByTestId("selected")).toHaveTextContent("alpha");

    rerender(<Harness disabled />);
    await user.click(screen.getByRole("combobox", { name: "Choice" }));
    expect(screen.queryByRole("option", { name: "Beta" })).not.toBeInTheDocument();
  });
});
