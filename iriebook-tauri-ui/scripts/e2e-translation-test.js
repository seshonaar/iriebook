#!/usr/bin/env node
// Native Tauri smoke test. All files/config are isolated; no AI or remote Git calls.
import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Builder, By } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition, switchTab, waitForTranslationWorkspace } from "./e2e-translation-creation.js";
import { openManuscript, openTool, waitForTabSelected } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native translation E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH or install webkit2gtk-driver. Missing: ${nativeDriver}`);
const temp = mkdtempSync("/tmp/opencode/translation-e2e-");
const library = path.join(temp, "library");
const original = path.join(library, "original", "novel.md");
mkdirSync(path.dirname(original), { recursive: true });
writeFileSync(original, "## First chapter\nOriginal prose\n");
writeFileSync(path.join(path.dirname(original), "metadata.yaml"), "title: Original title\nauthor: Test Author\nlanguage: ro\n");
const port = Number(process.env.TRANSLATION_DRIVER_PORT || 9665);
const env = { ...process.env, IRIEBOOK_WORKSPACE: library,
  XDG_CONFIG_HOME: path.join(temp, "config"), XDG_DATA_HOME: path.join(temp, "data") };
let driver;
const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "inherit", env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}
async function ready(url, child) {
  for (let i = 0; i < 100; i++) {
    if (child.exitCode !== null) throw new Error(`Test process exited: ${child.exitCode}`);
    try { if ((await fetch(url)).ok) return; } catch { /* Still starting. */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw new Error(`Test service did not start: ${url}`);
}
try {
  // Never terminate an existing dev server or WebDriver owned by another session.
  let busy = false;
  try { await fetch(`http://127.0.0.1:${port}/status`); busy = true; } catch { /* Port is free. */ }
  assert(!busy, `Test port already in use: http://127.0.0.1:${port}/status`);
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  let vite = null;
  try {
    const current = await fetch("http://127.0.0.1:1420");
    if (!current.ok) throw new Error(`Vite returned ${current.status}`);
  } catch {
    vite = start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
    await ready("http://127.0.0.1:1420", vite);
  }
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver", ["--native-driver", nativeDriver, "--port", String(port), "--native-port", String(port + 1)]);
  await ready(`http://127.0.0.1:${port}/status`, server);
  driver = await new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({ browserName: "wry", "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
  const button = text => By.xpath(`//button[normalize-space()='${text}']`);
  await createTranslationEdition(driver, { name: "Literary English", sourceName: "Original title" });
  const editionPath = path.join(path.dirname(original), "translations/en/manuscript.md");
  await driver.wait(async () => existsSync(editionPath) && (await driver.findElements(By.css("[data-testid='book-item']"))).length === 2, 15000);
  const firstEditionBytes = readFileSync(editionPath);

  // A second same-language creation must allocate the next folder and must not
  // touch the first edition's files.
  await createTranslationEdition(driver, { name: "Second Literary English", sourceName: "Original title" });
  const secondEditionPath = path.join(path.dirname(original), "translations/en-2/manuscript.md");
  await driver.wait(async () => existsSync(secondEditionPath)
    && (await driver.findElements(By.css("[data-testid='book-item']"))).length === 3, 15000,
    "second same-language edition did not appear");
  assert.deepEqual(readFileSync(editionPath), firstEditionBytes,
    "second creation changed the first edition's manuscript");
  assert.ok(existsSync(secondEditionPath), "second same-language edition did not use en-2");

  // Workflow shortcuts must open the correct tools; Manuscript remains the editing surface.
  await switchTab(driver, "Translations");
  await waitForTranslationWorkspace(driver);
  // The editor opens on the Metadata chapter (new in the metadata-chapter slice).
  // That chapter owns no translate/review workflow shortcuts, so select a
  // manuscript chapter before exercising them.
  await driver.wait(async () => {
    for (const element of await driver.findElements(
      By.xpath("//nav//button[contains(normalize-space(), 'First chapter')]"),
    )) {
      try {
        if (await element.isDisplayed()) { await element.click(); return true; }
      } catch { /* re-render */ }
    }
    return false;
  }, 10000, "manuscript chapter 'First chapter' was not selectable");
  await driver.wait(async () => {
    for (const element of await driver.findElements(By.css("[data-workflow-step='translate']"))) {
      try { if (await element.isDisplayed()) return true; } catch { /* re-render */ }
    }
    return false;
  }, 5000, "workflow shortcuts did not appear after selecting a manuscript chapter");
  const clickWorkflow = async key => {
    await driver.wait(async () => {
      for (const element of await driver.findElements(By.css(`[data-workflow-step='${key}']`))) {
        try {
          if (await element.isDisplayed()) { await element.click(); return true; }
        } catch { /* re-render */ }
      }
      return false;
    }, 10000, `${key} workflow shortcut did not appear`);
  };
  await clickWorkflow("translate");
  await waitForTabSelected(driver, "Manuscript");
  await driver.wait(async () => await driver.executeScript(
    "return document.activeElement?.getAttribute('data-testid');") === "draft-with-ai",
    5000, "Draft workflow shortcut did not focus the header Draft with AI action");
  await clickWorkflow("review");
  await waitForTabSelected(driver, "Manuscript");
  await driver.wait(async () => await driver.executeScript(
    "return document.activeElement?.getAttribute('aria-label');") === "Translation Markdown",
    5000, "Review workflow shortcut did not focus the Manuscript translation");
  await openTool(driver, "Review & assess");
  await waitForTabSelected(driver, "Review & assess");
  await openManuscript(driver);
  await driver.wait(async () => driver.executeScript(
    "return [...document.querySelectorAll('section[aria-label=\\'Bilingual editorial workspace\\'] .cm-content[aria-label=\\'Translation Markdown\\']')].some(e => !!e.offsetParent);"
  ), 5000, "Manuscript did not restore the editors");

  // The Books filter is intentionally hidden for now. Exercise the live tab
  // navigation instead of clicking a hidden control.
  const visibleFilter = async () => {
    for (const element of await driver.findElements(By.css("#edition-filter"))) {
      try { if (await element.isDisplayed()) return true; } catch { /* re-render */ }
    }
    return false;
  };
  assert.equal(await visibleFilter(), false, "the Books edition filter must stay hidden");
  await switchTab(driver, "Translations");
  await waitForTranslationWorkspace(driver);
  await switchTab(driver, "Books");
  await driver.wait(async () => {
    const rows = await driver.findElements(By.css("[data-testid='book-item']"));
    return rows.length === 3;
  }, 10000, "Book rows did not return after tab navigation");
  const paths = await Promise.all((await driver.findElements(By.css("[data-testid='book-item']")))
    .map(row => row.getAttribute("data-book-path")));
  assert.ok(paths.includes(original) && paths.includes(editionPath) && paths.includes(secondEditionPath),
    `tab navigation lost a book: ${paths}`);
  console.log(`PASS: native same-language edition allocation and Books/Translations navigation; fixtures retained at ${temp}`);
} finally {
  try { if (driver) await driver.quit(); }
  finally { for (const child of owned.reverse()) child.kill("SIGTERM"); }
}
