#!/usr/bin/env node
// Native guided chapter-workflow journey: accept -> direct Next chapter in fullscreen ->
// accept the last chapter with no onward knowledge action.
//
// Automatic knowledge retirement (production 0b5d503, docs a283d1e) means there is no
// knowledge generation/review step after acceptance and no onward action on the last
// accepted chapter. No model endpoint is involved; the full journey is production UI and
// durable editorial files.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition, switchTab, waitForTranslationWorkspace } from "./e2e-translation-creation.js";
import { openManuscript } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), "Native guided-workflow E2E requires WebKitWebDriver.");

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-guided-e2e-"));
const port = Number(process.env.GUIDED_WORKFLOW_DRIVER_PORT || 9820);
const env = { ...process.env,
  XDG_CONFIG_HOME: path.join(scratch, "config"),
  XDG_DATA_HOME: path.join(scratch, "data") };

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: ["ignore", "ignore", "pipe"], env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}

function makeLibrary() {
  const library = path.join(scratch, "library");
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  writeFileSync(path.join(originalDir, "novel.md"),
    "## Chapter One\n\nThe ferryman kept the lanterns burning while Mara counted the coins.\n\n"
    + "## Chapter Two\n\nThe harbour closed at dusk and the last boat left.\n");
  writeFileSync(path.join(originalDir, "metadata.yaml"),
    "title: Guided workflow\nauthor: Test Author\nlanguage: ro\n");
  return { library, originalDir,
    editionDir: path.join(originalDir, "translations", "en"),
    editionBookPath: path.join(originalDir, "translations", "en", "manuscript.md"),
    chaptersJson: path.join(originalDir, "translations", "en", ".iriebook", "translation", "chapters.json"),
    retiredKnowledgePath: path.join(originalDir, "translations", "en", ".iriebook", "translation", "knowledge.json") };
}

async function bootSession(workspace) {
  const driver = await new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({ browserName: "wry",
      "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
  return driver;
}

const button = text => By.xpath(`//button[normalize-space()='${text}']`);
const chapterButton = text => By.xpath(`//button[starts-with(@data-testid,'chapter-') and @aria-label='${text}']`);
const savedFact = By.css("[data-testid='editor-saved']");
const acceptedFact = By.css("[data-testid='editor-accepted']");
const translationEditor = By.css(".cm-content[aria-label='Translation Markdown']");

async function locate(driver, loc, timeout = 20_000, message) {
  return driver.wait(until.elementLocated(loc), timeout, message ?? `Element not found: ${loc}`);
}
async function press(driver, loc, timeout = 20_000, message) {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      for (const element of await driver.findElements(loc)) {
        if (!(await element.isDisplayed()) || !(await element.isEnabled())) continue;
        await driver.executeScript("arguments[0].scrollIntoView({block: 'center'});", element);
        await element.click();
        return element;
      }
    } catch (error) {
      lastError = error;
      if (!["StaleElementReferenceError", "NoSuchElementError", "ElementNotInteractableError",
        "ElementClickInterceptedError"].includes(error.name)) throw error;
    }
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw lastError ?? new Error(message ?? `could not press ${loc}`);
}
async function visible(driver, loc) {
  for (const element of await driver.findElements(loc)) {
    try { if (await element.isDisplayed()) return element; } catch { /* re-render */ }
  }
  return null;
}
async function waitVisible(driver, loc, timeout = 20_000, message) {
  let found = null;
  await driver.wait(async () => (found = await visible(driver, loc)) !== null, timeout,
    message ?? `${loc} never became visible`);
  return found;
}

async function assertNoKnowledgeControls(driver, label) {
  const found = await driver.executeScript(`
    const visible = element => element && element.offsetParent !== null;
    const knowledgeButtons = [...document.querySelectorAll("button")]
      .filter(button => visible(button) && /knowledge/i.test(button.textContent || ""))
      .map(button => button.textContent.trim());
    const knowledgeTabs = [...document.querySelectorAll("[role='tab'], button")]
      .filter(element => visible(element) && (element.textContent || "").trim() === "Knowledge")
      .map(element => element.textContent.trim());
    const panels = [...document.querySelectorAll(
      "[data-testid='knowledge-panel'], [data-testid='knowledge-flow-panel'], [data-testid='knowledge-revision']"
    )].filter(visible).map(element => element.getAttribute("data-testid"));
    return { knowledgeButtons, knowledgeTabs, panels };
  `);
  assert.deepEqual(found, { knowledgeButtons: [], knowledgeTabs: [], panels: [] },
    `retired knowledge controls were visible after ${label}: ${JSON.stringify(found)}`);
}

async function ready(url, child) {
  for (let i = 0; i < 200; i++) {
    if (child?.exitCode !== null) throw new Error(`Process exited: ${child.exitCode}`);
    try { if ((await fetch(url)).ok) return; } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw new Error(`Service did not start: ${url}`);
}

try {
  assert(!(await fetch(`http://127.0.0.1:${port}/status`).then(() => true, () => false)), "driver port busy");

  await buildTauriBinary(path.join(ui, "src-tauri", "Cargo.toml"));
  let vite = null;
  try {
    const current = await fetch("http://127.0.0.1:1420");
    if (!current.ok) throw new Error(`Vite returned ${current.status}`);
  } catch {
    vite = start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
    await ready("http://127.0.0.1:1420", vite);
  }

  const workspace = makeLibrary();
  const driver = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(port), "--native-port", String(port + 1)],
    { env: { ...env, IRIEBOOK_WORKSPACE: workspace.library }, stdio: "inherit" });
  await ready(`http://127.0.0.1:${port}/status`, driver);
  const session = await bootSession(workspace);

  try {
    await createTranslationEdition(session, { name: "Guided English", folder: "en", target: "en" });
    await switchTab(session, "Translations");
    await waitForTranslationWorkspace(session);
    await openManuscript(session);
    assert.ok(existsSync(workspace.chaptersJson), "edition workspace must initialize durable chapters.json");
    // Seed a retired automatic-knowledge file: the workflow must ignore it and leave it untouched.
    const retiredKnowledge = JSON.stringify({
      format_version: 1,
      edition_id: "retired",
      revision: "retired-review",
      entries: [{
        id: "retired-entry",
        status: "active",
        kind: { category: "terminology", source: "ferryman", preferred: "ferryman" },
        rationale: "Retired automatic knowledge must never surface.",
        evidence: [],
        created_at: "2026-01-01T00:00:00Z",
        updated_at: "2026-01-01T00:00:00Z",
      }],
    }, null, 2);
    writeFileSync(workspace.retiredKnowledgePath, retiredKnowledge);

    await press(session, chapterButton("Chapter One"));
    const editor = await waitVisible(session, translationEditor, 20_000, "translation editor missing");
    await editor.click();
    await session.actions().sendKeys("The ferryman kept the lanterns burning while Mara counted the coins.")
      .perform();
    await session.wait(async () => (await (await locate(session, savedFact)).getText()).trim() === "Saved",
      20_000, "translation did not save");

    await press(session, button("Accept chapter"));
    await session.wait(async () => (await (await locate(session, acceptedFact)).getText()).trim() === "Accepted",
      20_000, "chapter did not become accepted");
    await assertNoKnowledgeControls(session, "accepting Chapter One");
    assert.equal((await session.findElements(button("Generate knowledge"))).length, 0,
      "Generate knowledge must not exist after acceptance");
    assert.equal((await session.findElements(button("Review knowledge suggestions"))).length, 0,
      "Review knowledge suggestions must not exist after acceptance");
    const firstWorkflowSteps = await session.executeScript(`
      return [...document.querySelectorAll("ol[aria-label='Chapter workflow'] button")].map(button => button.textContent.trim());
    `);
    assert.deepEqual(firstWorkflowSteps, ["Draft", "Review & edit", "Accept"],
      `workflow must have only translate/review/accept, saw ${JSON.stringify(firstWorkflowSteps)}`);

    await press(session, button("Full screen"));
    await session.wait(async () => (await session.findElements(By.css("dialog[aria-label='Chapter view']"))).length === 1,
      10_000, "fullscreen chapter view did not open");
    await assertNoKnowledgeControls(session, "opening fullscreen Chapter One");

    await waitVisible(session, button("Next chapter"), 20_000, "direct Next chapter missing after acceptance");
    await press(session, button("Next chapter"));
    await session.wait(async () => {
      const current = await visible(session, By.css("[data-testid^='chapter-'][aria-current='page']"));
      return current && (await current.getText()).includes("Chapter Two");
    }, 20_000, "direct Next chapter did not select Chapter Two");
    assert.equal((await session.findElements(By.css("dialog[aria-label='Chapter view']"))).length, 1,
      "Next chapter did not stay in fullscreen");
    await assertNoKnowledgeControls(session, "moving to Chapter Two");

    // Accept the last chapter in fullscreen: no onward action may be offered.
    const chapterTwoEditor = await waitVisible(session, translationEditor, 20_000,
      "Chapter Two translation editor missing");
    await chapterTwoEditor.click();
    await session.actions().sendKeys("The harbour closed at dusk and the last boat left.").perform();
    await session.wait(async () => {
      const elements = await session.findElements(savedFact);
      for (const element of elements) {
        try { if (await element.isDisplayed() && (await element.getText()).trim() === "Saved") return true; } catch { /* re-render */ }
      }
      return false;
    }, 20_000, "Chapter Two translation did not save");
    await press(session, button("Accept chapter"));
    await session.wait(async () => {
      const elements = await session.findElements(acceptedFact);
      for (const element of elements) {
        try { if (await element.isDisplayed() && (await element.getText()).trim() === "Accepted") return true; } catch { /* re-render */ }
      }
      return false;
    }, 20_000, "Chapter Two did not become accepted");
    await assertNoKnowledgeControls(session, "accepting the last chapter");
    assert.equal((await session.findElements(button("Next chapter"))).length, 0,
      "a last accepted chapter must not offer an onward Next chapter action");
    assert.equal((await session.findElements(button("Finish knowledge review"))).length, 0,
      "the retired Finish knowledge review action must not exist");
    assert.equal((await session.findElements(button("Skip knowledge"))).length, 0,
      "the retired Skip knowledge action must not exist");
    assert.equal(readFileSync(workspace.retiredKnowledgePath, "utf8"), retiredKnowledge,
      "the retired knowledge.json file must stay byte-identical");

    console.log(`PASS: guided fullscreen accept -> direct Next chapter -> last chapter without onward action; fixtures retained at ${scratch}`);
  } finally {
    try { await session.quit(); } catch { /* gone */ }
  }
} finally {
  for (const child of owned.reverse()) child.kill("SIGTERM");
}
