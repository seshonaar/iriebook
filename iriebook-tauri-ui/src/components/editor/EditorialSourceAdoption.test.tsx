import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../../bindings";
import { sourcePlan, sourcePreview, sourceWorkspace } from "../../test/editorialSourceFixtures";
import { EditorialSourceAdoption } from "./EditorialSourceAdoption";

describe("explicit source correspondence and order confirmation", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(commands.editorialSourcePreview).mockResolvedValue({ status: "ok", data: sourcePreview() });
    vi.mocked(commands.editorialSourcePlan).mockResolvedValue({ status: "ok", data: sourcePlan() });
  });

  it("loads only the explicitly refreshed observation on request and never preselects hints", async () => {
    render(<EditorialSourceAdoption workspace={sourceWorkspace()} disabled={false} adopt={vi.fn()} />);
    expect(commands.editorialSourcePreview).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "editor.structure.preview" }));
    const selects = await screen.findAllByRole("combobox");
    expect(commands.editorialSourcePreview).toHaveBeenCalledWith({ edition_id: "edition", expected_revision: "reviewed", review_id: "review" }, null);
    expect(selects.every(select => (select as HTMLSelectElement).value === "")).toBe(true);
    expect(screen.getByText("editor.structure.uncertain")).toBeInTheDocument();
    expect(screen.getByText("Captured retained")).toBeInTheDocument();
    expect(screen.getAllByRole("option", { name: /editor.structure.restore/ })).toHaveLength(2);
    expect(commands.editorialSourcePlan).not.toHaveBeenCalled();
    expect(commands.editorialApply).not.toHaveBeenCalled();
  });

  it("requires a validated active/retained order and explicit confirmation before adoption", async () => {
    const adopt = vi.fn();
    render(<EditorialSourceAdoption workspace={sourceWorkspace()} disabled={false} adopt={adopt} />);
    fireEvent.click(screen.getByRole("button", { name: "editor.structure.preview" }));
    const selects = await screen.findAllByRole("combobox");
    fireEvent.change(selects[0], { target: { value: "old-one" } });
    fireEvent.change(selects[1], { target: { value: "new" } });
    fireEvent.click(screen.getByRole("button", { name: "editor.structure.plan" }));
    const order = await screen.findByTestId("editor-source-publication-order");
    expect(within(order).getByTestId("editor-source-retained-order")).toHaveTextContent("retained");
    expect(within(order).getByTestId("editor-source-active-order")).toHaveTextContent("editor.structure.emptyNew");
    expect(adopt).not.toHaveBeenCalled();
    const publish = screen.getByRole("button", { name: "editor.structure.adopt" });
    expect(publish).toBeDisabled();
    fireEvent.click(screen.getByRole("checkbox", { name: "editor.structure.confirmOrder" }));
    fireEvent.click(publish);
    expect(adopt).toHaveBeenCalledWith("reviewed", "review", sourcePlan().active);
    expect(commands.editorialSourcePlan).toHaveBeenCalledWith({ edition_id: "edition", expected_revision: "reviewed", review_id: "review" }, sourcePlan().active, null);
  });

  it("invalidates order confirmation as soon as any assignment changes", async () => {
    render(<EditorialSourceAdoption workspace={sourceWorkspace()} disabled={false} adopt={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "editor.structure.preview" }));
    const selects = await screen.findAllByRole("combobox");
    fireEvent.change(selects[0], { target: { value: "old-one" } });
    fireEvent.change(selects[1], { target: { value: "new" } });
    fireEvent.click(screen.getByRole("button", { name: "editor.structure.plan" }));
    fireEvent.click(await screen.findByRole("checkbox", { name: "editor.structure.confirmOrder" }));
    fireEvent.change(selects[1], { target: { value: "retained" } });
    expect(screen.queryByTestId("editor-source-publication-order")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "editor.structure.adopt" })).not.toBeInTheDocument();
  });

  it("passes incomplete choices to Rust and keeps evidence on refusal", async () => {
    vi.mocked(commands.editorialSourcePlan).mockResolvedValue({ status: "error", error: "Explicit assignment must include every section" });
    render(<EditorialSourceAdoption workspace={sourceWorkspace()} disabled={false} adopt={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "editor.structure.preview" }));
    await screen.findAllByRole("combobox");
    fireEvent.click(screen.getByRole("button", { name: "editor.structure.plan" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("include every section");
    expect(commands.editorialSourcePlan).toHaveBeenCalledWith(expect.anything(), [], null);
    expect(screen.getAllByRole("combobox")).toHaveLength(2);
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("does not let a late plan response restore a plan invalidated by an assignment change", async () => {
    let finish!: (value: Awaited<ReturnType<typeof commands.editorialSourcePlan>>) => void;
    vi.mocked(commands.editorialSourcePlan).mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    render(<EditorialSourceAdoption workspace={sourceWorkspace()} disabled={false} adopt={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "editor.structure.preview" }));
    const selects = await screen.findAllByRole("combobox");
    fireEvent.click(screen.getByRole("button", { name: "editor.structure.plan" }));
    await waitFor(() => expect(commands.editorialSourcePlan).toHaveBeenCalledTimes(1));
    // A synthetic change also guards handlers against stale in-flight form events.
    fireEvent.change(selects[0], { target: { value: "retained" } });
    finish({ status: "ok", data: sourcePlan() });
    await waitFor(() => expect(screen.queryByRole("status")).not.toBeInTheDocument());
    expect(screen.queryByTestId("editor-source-publication-order")).not.toBeInTheDocument();
  });
});
