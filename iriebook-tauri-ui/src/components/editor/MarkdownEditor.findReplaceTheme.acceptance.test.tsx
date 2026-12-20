//! Acceptance for the find/replace panel colors in the translation editor.
//!
//! CodeMirror paints its search panel, fields, and buttons with its own light
//! palette because the editor does not opt into CodeMirror's dark theme. The
//! app is dark by default and Old Book is a light parchment theme, so the panel
//! must consume the active manuscript tokens instead of hardcoded CM colors.
//! jsdom cannot resolve CSS variables on computed styles, so the contract pins
//! the DOM hooks and the token declarations in App.css.

import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import css from "../../App.css?raw";
import { MarkdownEditor } from "./MarkdownEditor";

describe("MarkdownEditor find/replace colors acceptance", () => {
  afterEach(cleanup);

  it("renders the search panel inside the themed manuscript editor", () => {
    render(
      <MarkdownEditor
        documentKey="translation"
        initialText="Alpha beta"
        label="Translation"
        className="manuscript-editor"
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "editor.search" }));

    const panel = document.querySelector(".manuscript-editor .cm-editor .cm-panels .cm-search");
    expect(panel).not.toBeNull();
    expect(panel).toContainElement(screen.getByRole("textbox", { name: "editor.find" }));
    expect(panel).toContainElement(screen.getByRole("textbox", { name: "editor.replaceLabel" }));
    expect(panel?.querySelector(".cm-textfield")).not.toBeNull();
    expect(panel?.querySelector(".cm-button")).not.toBeNull();
    expect(panel?.querySelector('input[type="checkbox"]')).not.toBeNull();
  });

  it("applies the Old Book class on the ancestor whose tokens the panel inherits", () => {
    render(
      <MarkdownEditor
        documentKey="translation"
        initialText="Alpha beta"
        label="Translation"
        className="manuscript-editor manuscript-old-book"
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "editor.search" }));

    const panel = document.querySelector(".cm-search");
    expect(panel?.closest(".manuscript-editor.manuscript-old-book")).not.toBeNull();
  });

  it("paints the panel and controls with manuscript color tokens", () => {
    expect(css).toMatch(
      /\.manuscript-editor \.cm-editor \.cm-panels\s*\{[^}]*background-color:\s*var\(--secondary\)/,
    );
    expect(css).toMatch(
      /\.manuscript-editor \.cm-editor \.cm-panels\s*\{[^}]*color:\s*var\(--secondary-foreground\)/,
    );
    expect(css).toMatch(
      /\.manuscript-editor \.cm-editor \.cm-panels-top\s*\{[^}]*border-bottom:\s*1px solid var\(--border\)/,
    );
    expect(css).toMatch(
      /\.manuscript-editor \.cm-editor \.cm-panels \.cm-textfield\s*\{[^}]*border:\s*1px solid var\(--input\)/,
    );
    expect(css).toMatch(
      /\.manuscript-editor \.cm-editor \.cm-panels \.cm-textfield\s*\{[^}]*background-color:\s*var\(--background\)/,
    );
    expect(css).toMatch(
      /\.manuscript-editor \.cm-editor \.cm-panels \.cm-textfield\s*\{[^}]*color:\s*var\(--foreground\)/,
    );
    expect(css).toMatch(
      /\.manuscript-editor \.cm-editor \.cm-panels \.cm-textfield::placeholder\s*\{[^}]*color:\s*var\(--muted-foreground\)/,
    );
    expect(css).toMatch(
      /\.manuscript-editor \.cm-editor \.cm-panels \.cm-button\s*\{[^}]*background-image:\s*none/,
    );
    expect(css).toMatch(
      /\.manuscript-editor \.cm-editor \.cm-panels \.cm-button\s*\{[^}]*background-color:\s*var\(--background\)/,
    );
    expect(css).toMatch(
      /\.manuscript-editor \.cm-editor \.cm-panels \.cm-button\s*\{[^}]*color:\s*var\(--foreground\)/,
    );
  });
});
