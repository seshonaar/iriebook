//! Acceptance for the app shell's viewport scroll boundary.
//!
//! The content panes scroll themselves, but WebKitGTK also lets wheel gestures
//! over the menu bar, padding, or status bar scroll the document. That moved the
//! status bar out of view and exposed empty space beneath it. The shell therefore
//! pins html/body to the viewport and owns all scrolling.
//!
//! jsdom cannot run WebKit wheel chaining, so this suite pins the stylesheet
//! contract; the native wheel journey belongs to the E2E session.

import { describe, expect, it } from "vitest";
import css from "./App.css?raw";

describe("App viewport scroll boundary", () => {
  it("pins the document and root to the viewport height", () => {
    expect(css).toMatch(/html\s*,\s*body\s*,\s*#root\s*\{[^}]*height:\s*100%/);
  });

  it("prevents the document itself from scrolling past the status bar", () => {
    expect(css).toMatch(/html\s*,\s*body\s*\{[^}]*overflow:\s*hidden/);
    expect(css).toMatch(/html\s*,\s*body\s*\{[^}]*overscroll-behavior:\s*none/);
  });
});
