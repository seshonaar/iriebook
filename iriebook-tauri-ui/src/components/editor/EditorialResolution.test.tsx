import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { chooseOption } from "../../test/select";
import { EditorView } from "@codemirror/view";
import { describe, expect, it, vi } from "vitest";
import type { EditorWorkspace } from "../../bindings";
import { EditorialResolution } from "./EditorialResolution";

export function reviewedWorkspace(): EditorWorkspace {
  return { requires_reconnect: false, edition_id: "edition", checkpoint_id: "checkpoint", revision: "review-revision", saved_revision: "saved", dirty: true,
    source_matches_at_last_refresh: true,
    chapters: ["one", "two"].map(id => ({ id, heading: id, kind: "chapter", source: "Source", text: `Local ${id}\r\n`, saved_text: `Captured ${id}`,
      saved: false, accepted: false, edited_since_acceptance: false, retained: false, retired: false, observed_source_differs: false, acceptances: [] })),
    review: { id: "review", source_changed: false, translation_changed: true, saved_state_changed: true, observed_revision: "observed",
      observed_chapters: ["two", "one"].map(id => ({ id, heading: id, kind: "chapter", source: "Observed source", saved_text: `Observed ${id}` })),
      external_source: "Full observed source", external_translation: "Full external wording\r\n" } };
}

describe("explicit ordered translation resolution", () => {
  it("shows all competing evidence without choosing a default", async () => {
    const resolve = vi.fn();
    render(<EditorialResolution workspace={reviewedWorkspace()} disabled={false} resolve={resolve} />);
    expect(screen.getByText("Full external wording")).toBeInTheDocument();
    expect(screen.getByText("Captured one")).toBeInTheDocument();
    expect(screen.getByText("Observed one")).toBeInTheDocument();
    expect(screen.getByText("Local one")).toBeInTheDocument();
    for (const select of screen.getAllByRole("combobox")) {
      expect(select).toHaveTextContent("editor.resolution.choose");
    }
    fireEvent.click(screen.getByRole("button", { name: "editor.resolution.publish" }));
    expect(resolve).toHaveBeenCalledWith("review-revision", "review", []);
  });

  it("submits explicit choices in observed publication order, preserving exact CR bytes", async () => {
    const resolve = vi.fn();
    render(<EditorialResolution workspace={reviewedWorkspace()} disabled={false} resolve={resolve} />);
    const selects = screen.getAllByRole("combobox");
    await chooseOption(selects[0], "editor.resolution.observed");
    await chooseOption(selects[1], "editor.resolution.local");
    fireEvent.click(screen.getByRole("button", { name: "editor.resolution.publish" }));
    expect(resolve).toHaveBeenCalledWith("review-revision", "review", [{ id: "two", text: "Observed two" }, { id: "one", text: "Local one\r\n" }]);
  });

  it("allows an explicitly empty manual assignment and disables publication while input is unsettled", async () => {
    const resolve = vi.fn();
    const { rerender } = render(<EditorialResolution workspace={reviewedWorkspace()} disabled={false} resolve={resolve} />);
    await chooseOption(screen.getAllByRole("combobox")[0], "editor.resolution.manual");
    expect(screen.getByRole("textbox", { name: "editor.resolution.manualText" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "editor.resolution.publish" }));
    expect(resolve).toHaveBeenCalledWith("review-revision", "review", [{ id: "two", text: "" }]);
    rerender(<EditorialResolution workspace={reviewedWorkspace()} disabled resolve={resolve} />);
    expect(screen.getByRole("button", { name: "editor.resolution.publish" })).toBeDisabled();
  });

  it("submits manually assigned external Markdown without normalizing mixed line endings", async () => {
    const resolve = vi.fn();
    render(<EditorialResolution workspace={reviewedWorkspace()} disabled={false} resolve={resolve} />);
    await chooseOption(screen.getAllByRole("combobox")[0], "editor.resolution.manual");
    const widget = EditorView.findFromDOM(screen.getByRole("textbox", { name: "editor.resolution.manualText" }))!;
    const text = "## External\r\nExact 🦇\r\n\n[ref]: chapter.md\r\n";
    act(() => widget.dispatch({ changes: { from: 0, insert: text } }));
    fireEvent.click(screen.getByRole("button", { name: "editor.resolution.publish" }));
    expect(resolve).toHaveBeenCalledWith("review-revision", "review", [{ id: "two", text }]);
  });

  it("shows checkpoint-only evidence and does not guess local correspondence for a new observed identity", async () => {
    const workspace = reviewedWorkspace();
    workspace.review!.observed_chapters = [{ ...workspace.review!.observed_chapters[0], id: "new-identity" }];
    const user = userEvent.setup();
    render(<EditorialResolution workspace={workspace} disabled={false} resolve={vi.fn()} />);
    expect(screen.getByText("Local one")).toBeInTheDocument();
    expect(screen.getByText("Captured two")).toBeInTheDocument();
    const trigger = screen.getByRole("combobox");
    expect(trigger).toHaveTextContent("editor.resolution.choose");
    await user.click(trigger);
    expect(screen.queryByRole("option", { name: "editor.resolution.local" })).not.toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(trigger).toHaveTextContent("editor.resolution.choose");
  });
});
