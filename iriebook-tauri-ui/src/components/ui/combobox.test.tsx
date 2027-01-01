import { useState } from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { Combobox, type ComboboxOption } from "./combobox";

const OPTIONS: ComboboxOption[] = [
  { value: "openai/gpt-5", label: "openai/gpt-5", hint: "128,000 tokens" },
  { value: "anthropic/claude-sonnet", label: "anthropic/claude-sonnet", hint: "200,000 tokens" },
  { value: "google/gemini", label: "google/gemini", hint: "1,000,000 tokens" },
];

function Harness({ onSelect = vi.fn() }: { onSelect?: (value: string) => void }) {
  const [value, setValue] = useState("");
  return (
    <div>
      <label htmlFor="model-combobox">Model</label>
      <Combobox
        id="model-combobox"
        value={value}
        onSelect={(next) => {
          setValue(next);
          onSelect(next);
        }}
        options={OPTIONS}
        placeholder="Choose a model"
        searchLabel="Filter models"
        searchPlaceholder="Search models"
        emptyMessage="No models match"
      />
    </div>
  );
}

describe("Combobox", () => {
  it("filters and selects in the same control", async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    render(<Harness onSelect={onSelect} />);

    await user.click(screen.getByRole("combobox", { name: "Model" }));
    const search = screen.getByRole("combobox", { name: "Filter models" });
    await user.type(search, "claude");
    expect(screen.queryByRole("option", { name: /openai\/gpt-5/ })).not.toBeInTheDocument();
    expect(screen.getByRole("option", { name: /anthropic\/claude-sonnet/ })).toBeVisible();

    await user.click(screen.getByRole("option", { name: /anthropic\/claude-sonnet/ }));
    expect(onSelect).toHaveBeenCalledWith("anthropic/claude-sonnet");
    expect(screen.getByRole("combobox", { name: "Model" })).toHaveTextContent("anthropic/claude-sonnet");
  });

  it("shows the empty message when nothing matches and clears the query on reopen", async () => {
    const user = userEvent.setup();
    render(<Harness />);

    await user.click(screen.getByRole("combobox", { name: "Model" }));
    await user.type(screen.getByRole("combobox", { name: "Filter models" }), "zzzz");
    expect(screen.getByText("No models match")).toBeVisible();
    await user.keyboard("{Escape}");

    await user.click(screen.getByRole("combobox", { name: "Model" }));
    expect(screen.getByRole("option", { name: /openai\/gpt-5/ })).toBeVisible();
  });

  it("supports keyboard filtering and selection", async () => {
    const user = userEvent.setup();
    render(<Harness />);

    await user.click(screen.getByRole("combobox", { name: "Model" }));
    const search = screen.getByRole("combobox", { name: "Filter models" });
    await user.type(search, "gemini");
    await user.keyboard("{ArrowDown}{Enter}");
    expect(screen.getByRole("combobox", { name: "Model" })).toHaveTextContent("google/gemini");
  });
});
