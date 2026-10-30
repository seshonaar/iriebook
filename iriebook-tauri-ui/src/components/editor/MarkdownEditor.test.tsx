import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { EditorView } from "@codemirror/view";
import { StrictMode } from "react";
import { describe, expect, it, vi } from "vitest";
import { MarkdownEditor } from "./MarkdownEditor";

function view() {
  return EditorView.findFromDOM(screen.getByRole("textbox", { name: "Translation" }))!;
}

describe("MarkdownEditor widget", () => {
  it("reports exact edits, keeps history on acknowledgment, and uses the latest callback", () => {
    const first = vi.fn();
    const latest = vi.fn();
    const { rerender } = render(<MarkdownEditor documentKey="one" initialText={"## One\r\n🦇\n"} label="Translation" onChange={first} />);
    act(() => view().dispatch({ changes: { from: view().state.doc.length, insert: "New" } }));
    expect(first).toHaveBeenLastCalledWith("## One\r\n🦇\nNew");
    // A backend acknowledgment must not replace the view or its undo history.
    const original = view();
    rerender(<MarkdownEditor documentKey="one" initialText="Older response" label="Translation" onChange={latest} />);
    expect(view()).toBe(original);
    expect(view().state.sliceDoc()).toBe("## One\r\n🦇\nNew");
    fireEvent.click(screen.getByRole("button", { name: "editor.undo" }));
    expect(latest).toHaveBeenLastCalledWith("## One\r\n🦇\n");
    fireEvent.click(screen.getByRole("button", { name: "editor.redo" }));
    expect(latest).toHaveBeenLastCalledWith("## One\r\n🦇\nNew");
  });

  it("locks and unlocks without losing input/history, and resets only on document identity change", () => {
    const changed = vi.fn();
    const { rerender, unmount } = render(<MarkdownEditor documentKey="one" initialText="First" label="Translation" onChange={changed} />);
    act(() => view().dispatch({ changes: { from: 5, insert: " draft" } }));
    const original = view();
    rerender(<MarkdownEditor documentKey="one" initialText="First" label="Translation" readOnly onChange={changed} />);
    expect(view()).toBe(original);
    expect(view().contentDOM).toHaveAttribute("contenteditable", "false");
    expect(screen.getByRole("button", { name: "editor.undo" })).toBeDisabled();
    changed.mockClear();
    act(() => view().dispatch({ changes: { from: 0, insert: "Blocked" } }));
    expect(view().state.sliceDoc()).toBe("First draft");
    expect(changed).not.toHaveBeenCalled();
    rerender(<MarkdownEditor documentKey="one" initialText="First" label="Translation" onChange={changed} />);
    fireEvent.click(screen.getByRole("button", { name: "editor.undo" }));
    expect(view().state.sliceDoc()).toBe("First");
    changed.mockClear();
    rerender(<MarkdownEditor documentKey="two" initialText="Second" label="Translation" onChange={changed} />);
    fireEvent.click(screen.getByRole("button", { name: "editor.undo" }));
    expect(view().state.sliceDoc()).toBe("Second");
    expect(changed).not.toHaveBeenCalled();
    unmount();
    expect(original.dom.isConnected).toBe(false);
  });

  it("exposes search and an accessible read-only source in StrictMode", async () => {
    render(<StrictMode><MarkdownEditor documentKey="source" initialText="Source" label="Source" readOnly /></StrictMode>);
    expect(screen.getAllByRole("textbox", { name: "Source" })).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: "editor.search" }));
    expect(screen.getByRole("textbox", { name: "editor.find" })).toBeInTheDocument();
    // JSDOM input.select() (used on panel mount) does not move focus like a browser.
    fireEvent.click(screen.getByRole("button", { name: "editor.search" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "editor.find" })).toHaveFocus());
  });
});
