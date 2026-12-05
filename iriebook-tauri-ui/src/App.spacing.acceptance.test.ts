//! Acceptance for the tightened top content spacing on the app shell.
//!
//! The change is one className on the content wrapper in `App.tsx`. These rows
//! pin the shell contract so a later edit cannot silently reintroduce the old
//! top band or change the translation workspace.
//!
//! jsdom cannot compute Tailwind layout, so this suite asserts the class
//! contract; the compiled scale maps `pt-3` to 0.75 rem (12 px) and `lg:pt-4` to
//! 1 rem (16 px).

import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const shell = readFileSync("src/App.tsx", "utf8");

const NON_TRANSLATION =
  "overflow-auto px-6 pb-6 pt-3 lg:px-10 lg:pb-10 lg:pt-4";
const TRANSLATION = "overflow-hidden p-3 sm:p-4";

describe("App content spacing acceptance", () => {
  it("uses a tight top edge while keeping the horizontal and bottom padding", () => {
    expect(shell).toContain(`\${state.activeTab === "translations" ? "${TRANSLATION}" : "${NON_TRANSLATION}"}`);

    expect(NON_TRANSLATION).toContain("pt-3");
    expect(NON_TRANSLATION).toContain("lg:pt-4");
    expect(NON_TRANSLATION).toContain("px-6");
    expect(NON_TRANSLATION).toContain("pb-6");
    expect(NON_TRANSLATION).toContain("lg:px-10");
    expect(NON_TRANSLATION).toContain("lg:pb-10");
  });

  it("leaves the Translation workspace on its own padding", () => {
    expect(shell).toContain(`"${TRANSLATION}"`);
    expect(shell).not.toContain("p-6 lg:p-10");
  });
});
