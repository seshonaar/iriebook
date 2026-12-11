#!/usr/bin/env node
// Native acceptance for the app-shell scroll boundary (8c54bf2).
//
// Symptom: wheel gestures over the menu bar, page padding, or Show Log status
// bar scrolled the whole document, moved the status bar out of the viewport and
// exposed empty space beneath it. Books had a tall internal pane (WebKitGTK
// reported the panel overflow in documentElement.scrollHeight), so the document
// itself became scrollable.
//
// This journey uses real WebDriver wheel actions against the production app:
//   1. a tall Books list scrolls through its own pane, never the window;
//   2. wheel over the menu bar, page padding and status bar leaves scrollY 0
//      and keeps the Show Log status bar inside the viewport;
//   3. the translation editor still scrolls its own CodeMirror pane.
//
// No AI, Git remote or native file dialog is used. All state lives in a temp
// workspace with isolated XDG dirs. Ports are overridable so another session's
// running dev server is never disturbed.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition } from "./e2e-translation-creation.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const workspaceRoot = path.resolve(ui, "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
const port = Number(process.env.APP_SHELL_DRIVER_PORT || 9685);
const vitePort = 1420;
assert(existsSync(nativeDriver), `Native acceptance requires WebKitWebDriver; missing ${nativeDriver}`);

const temp = mkdtempSync("/tmp/opencode/app-shell-scroll-");
const library = path.join(temp, "library");
const env = {
  ...process.env,
  IRIEBOOK_WORKSPACE: library,
  XDG_CONFIG_HOME: path.join(temp, "config"),
  XDG_DATA_HOME: path.join(temp, "data"),
};

const longChapter = Array.from(
  { length: 160 },
  (_, index) => `Line ${index + 1} of the long chapter.`,
).join("\n");

function seedLibrary() {
  mkdirSync(library, { recursive: true });
  // Enough books that the Books pane is far taller than the viewport.
  for (let index = 0; index < 30; index++) {
    const folder = path.join(library, `book-${String(index).padStart(2, "0")}`);
    mkdirSync(folder, { recursive: true });
    writeFileSync(path.join(folder, "book.md"), `# Book ${index}\n\n## One\n${longChapter}\n`);
    writeFileSync(
      path.join(folder, "metadata.yaml"),
      `title: Book ${index}\nauthor: Scroll Acceptance\nlanguage: en\n`,
    );
  }
}

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "inherit", env, ...options });
  child.on("error", error => console.error(`[app-shell] ${binary}: ${error.message}`));
  owned.push(child);
  return child;
}

async function ready(url, child) {
  for (let attempt = 0; attempt < 150; attempt++) {
    if (child.exitCode !== null) throw new Error(`Test process exited: ${child.exitCode}`);
    try {
      if ((await fetch(url)).ok) return;
    } catch {
      // Still starting.
    }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw new Error(`Test service did not start: ${url}`);
}

async function assertPortFree(url, label) {
  let busy = false;
  try {
    await fetch(url);
    busy = true;
  } catch {
    // Free.
  }
  assert(!busy, `${label} already in use, refusing to disturb it: ${url}`);
}

async function shellState(driver) {
  return driver.executeScript(`
    function scrollableAncestor(element) {
      for (let node = element; node; node = node.parentElement) {
        const style = getComputedStyle(node);
        if (/(auto|scroll)/.test(style.overflowY) && node.scrollHeight > node.clientHeight + 2) return node;
      }
      return null;
    }
    function rectOf(element) {
      if (!element) return null;
      const rect = element.getBoundingClientRect();
      return { x: rect.x, y: rect.y, width: rect.width, height: rect.height, top: rect.top, bottom: rect.bottom };
    }
    const button = text => [...document.querySelectorAll("button")]
      .find(element => element.textContent?.trim() === text && element.offsetParent);
    const pane = scrollableAncestor(document.querySelector("li[data-testid='book-item']"));
    const menu = button("File");
    const status = button("Show Log");
    return {
      innerWidth,
      innerHeight,
      scrollY: window.scrollY,
      documentScrollHeight: document.documentElement.scrollHeight,
      bodyScrollHeight: document.body.scrollHeight,
      htmlOverflow: getComputedStyle(document.documentElement).overflow,
      bodyOverflow: getComputedStyle(document.body).overflow,
      rootHeight: document.getElementById("root")?.getBoundingClientRect().height ?? null,
      pane: pane ? {
        rect: rectOf(pane),
        scrollTop: pane.scrollTop,
        scrollHeight: pane.scrollHeight,
        clientHeight: pane.clientHeight,
      } : null,
      menu: rectOf(menu),
      status: rectOf(status),
      statusText: status?.textContent?.trim() ?? null,
    };
  `);
}

async function scrollSnapshot(driver) {
  return driver.executeScript(`
    function scrollableAncestor(element) {
      for (let node = element; node; node = node.parentElement) {
        const style = getComputedStyle(node);
        if (/(auto|scroll)/.test(style.overflowY) && node.scrollHeight > node.clientHeight + 2) return node;
      }
      return null;
    }
    const pane = scrollableAncestor(document.querySelector("li[data-testid='book-item']"));
    const status = [...document.querySelectorAll("button")]
      .find(element => element.textContent?.trim() === "Show Log" && element.offsetParent);
    const rect = status?.getBoundingClientRect();
    return {
      scrollY: window.scrollY,
      paneScrollTop: pane?.scrollTop ?? null,
      statusTop: rect?.top ?? null,
      statusBottom: rect?.bottom ?? null,
      statusVisible: Boolean(rect) && rect.top >= 0 && rect.bottom <= innerHeight + 0.5,
      innerHeight,
    };
  `);
}

async function wheel(driver, x, y, deltaY) {
  await driver.actions().scroll(Math.round(x), Math.round(y), 0, deltaY).perform();
  await driver.sleep(350);
}

async function resetScroll(driver) {
  await driver.executeScript(`
    function scrollableAncestor(element) {
      for (let node = element; node; node = node.parentElement) {
        const style = getComputedStyle(node);
        if (/(auto|scroll)/.test(style.overflowY) && node.scrollHeight > node.clientHeight + 2) return node;
      }
      return null;
    }
    const pane = scrollableAncestor(document.querySelector("li[data-testid='book-item']"));
    if (pane) pane.scrollTop = 0;
    window.scrollTo(0, 0);
  `);
  await driver.sleep(150);
}

async function expectChromeWheel(driver, label, x, y) {
  await resetScroll(driver);
  await wheel(driver, x, y, 600);
  const state = await scrollSnapshot(driver);
  assert.equal(state.scrollY, 0, `${label}: wheel over chrome must not move the document: ${JSON.stringify(state)}`);
  assert.equal(state.paneScrollTop, 0, `${label}: chrome wheel must not scroll the Books pane: ${JSON.stringify(state)}`);
  assert(state.statusVisible, `${label}: the Show Log status bar must stay inside the viewport: ${JSON.stringify(state)}`);
  console.log(`[EVIDENCE] ${label}: scrollY=${state.scrollY} paneScrollTop=${state.paneScrollTop} statusBottom=${state.statusBottom}/${state.innerHeight}`);
}

let driver;
try {
  seedLibrary();
  await assertPortFree(`http://127.0.0.1:${vitePort}`, "Vite");
  await assertPortFree(`http://127.0.0.1:${port}/status`, "tauri-driver");

  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  const targetDir = process.env.CARGO_TARGET_DIR
    ? path.resolve(process.env.CARGO_TARGET_DIR)
    : path.join(workspaceRoot, "target");
  const binaryPath = path.join(targetDir, "debug", "iriebook-tauri-ui");

  const vite = start(process.execPath, [
    path.join(ui, "node_modules/vite/bin/vite.js"),
    "--host", "127.0.0.1", "--port", String(vitePort), "--strictPort",
  ], { cwd: ui });
  await ready(`http://127.0.0.1:${vitePort}`, vite);

  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver", [
    "--native-driver", nativeDriver,
    "--port", String(port),
    "--native-port", String(port + 1),
  ]);
  await ready(`http://127.0.0.1:${port}/status`, server);

  driver = await new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({
      browserName: "wry",
      "tauri:options": { application: binaryPath },
    })
    .build();
  await driver.manage().window().maximize();

  const rows = await driver.wait(async () => {
    const found = await driver.findElements(By.css("li[data-testid='book-item']"));
    return found.length === 30 ? found : null;
  }, 30_000, "the tall Books list did not load");
  console.log(`[EVIDENCE] books=${rows.length} workspace=${library}`);
  await driver.sleep(800);

  const initial = await shellState(driver);
  console.log(`[EVIDENCE] viewport=${initial.innerWidth}x${initial.innerHeight} documentScrollHeight=${initial.documentScrollHeight} pane=${initial.pane.scrollHeight}/${initial.pane.clientHeight} html/body overflow=${initial.htmlOverflow}/${initial.bodyOverflow} rootHeight=${initial.rootHeight}`);
  assert(initial.pane, "the Books pane must have its own scrollable ancestor");
  assert(
    initial.pane.scrollHeight > initial.pane.clientHeight,
    `the Books pane must be tall enough to scroll: ${JSON.stringify(initial.pane)}`,
  );
  assert(
    initial.documentScrollHeight > initial.innerHeight,
    "the acceptance workspace must reproduce WebKit's tall document scrollHeight",
  );
  assert.equal(initial.htmlOverflow, "hidden", "html must not scroll the app shell");
  assert.equal(initial.bodyOverflow, "hidden", "body must not scroll the app shell");
  assert(Math.abs(initial.rootHeight - initial.innerHeight) <= 1, `#root must be pinned to the viewport: ${initial.rootHeight} vs ${initial.innerHeight}`);
  assert.equal(initial.scrollY, 0);
  assert(initial.status, "the Show Log status bar must render");

  // 1. Tall Books content scrolls inside its pane.
  await resetScroll(driver);
  await wheel(
    driver,
    initial.pane.rect.x + initial.pane.rect.width / 2,
    initial.menu.height + initial.pane.rect.height / 2,
    500,
  );
  const paneState = await scrollSnapshot(driver);
  assert(paneState.paneScrollTop > 0, `the Books pane must scroll: ${JSON.stringify(paneState)}`);
  assert.equal(paneState.scrollY, 0, `pane scroll must not move the document: ${JSON.stringify(paneState)}`);
  assert(paneState.statusVisible, `status bar must stay visible while the pane scrolls: ${JSON.stringify(paneState)}`);
  console.log(`[EVIDENCE] pane wheel: paneScrollTop=${paneState.paneScrollTop} scrollY=${paneState.scrollY} statusBottom=${paneState.statusBottom}/${paneState.innerHeight}`);

  // 2. Shell chrome (menu bar, page padding, status bar) never moves the document.
  await expectChromeWheel(driver, "menu bar", initial.menu.x + initial.menu.width / 2, initial.menu.y + initial.menu.height / 2);
  await expectChromeWheel(driver, "page padding", 8, initial.innerHeight / 2);
  await expectChromeWheel(driver, "status bar", initial.status.x + initial.status.width / 2, initial.status.y + initial.status.height / 2);

  // 3. The translation editor keeps its own scroll pane.
  await createTranslationEdition(driver, { name: "Scroll Acceptance", returnToBooks: false });
  const chapter = await driver.wait(
    until.elementLocated(By.xpath('//nav//button[contains(normalize-space(), "One")]')),
    15_000,
    "the long manuscript chapter was not in the edition",
  );
  await chapter.click();
  await driver.sleep(900);
  const editor = await driver.executeScript(`
    const scrollers = [...document.querySelectorAll(".cm-scroller")]
      .filter(element => element.offsetParent && element.scrollHeight > element.clientHeight + 2)
      .sort((left, right) => right.scrollHeight - left.scrollHeight);
    const scroller = scrollers[0];
    if (!scroller) return null;
    scroller.scrollTop = 0;
    const rect = scroller.getBoundingClientRect();
    return {
      x: rect.x, y: rect.y, width: rect.width, height: rect.height,
      scrollTop: scroller.scrollTop,
      scrollHeight: scroller.scrollHeight,
      clientHeight: scroller.clientHeight,
    };
  `);
  assert(editor, "the translation editor must expose a scrollable CodeMirror pane");
  await wheel(driver, editor.x + editor.width / 2, editor.y + 80, 800);
  const editorState = await driver.executeScript(`
    const scrollers = [...document.querySelectorAll(".cm-scroller")]
      .filter(element => element.offsetParent && element.scrollHeight > element.clientHeight + 2)
      .sort((left, right) => right.scrollHeight - left.scrollHeight);
    const status = [...document.querySelectorAll("button")]
      .find(element => element.textContent?.trim() === "Show Log" && element.offsetParent);
    const rect = status?.getBoundingClientRect();
    return {
      editorScrollTop: scrollers[0]?.scrollTop ?? null,
      scrollY: window.scrollY,
      statusVisible: Boolean(rect) && rect.top >= 0 && rect.bottom <= innerHeight + 0.5,
      innerHeight,
      statusBottom: rect?.bottom ?? null,
    };
  `);
  assert(editorState.editorScrollTop > 0, `the translation editor must scroll: ${JSON.stringify(editorState)}`);
  assert.equal(editorState.scrollY, 0, `editor scroll must not move the document: ${JSON.stringify(editorState)}`);
  assert(editorState.statusVisible, `status bar must stay visible in the editor: ${JSON.stringify(editorState)}`);
  console.log(`[EVIDENCE] translation editor: editorScrollTop=${editorState.editorScrollTop} scrollY=${editorState.scrollY} statusBottom=${editorState.statusBottom}/${editorState.innerHeight}`);

  console.log(`[SUCCESS] app shell scroll acceptance passed (workspace ${library})`);
} finally {
  try {
    await driver?.quit();
  } catch {
    // Session already closed.
  }
  for (const child of owned) {
    try {
      child.kill("SIGTERM");
    } catch {
      // Already gone.
    }
  }
}
