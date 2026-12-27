#!/usr/bin/env node
// Native manual-instructions journey (automatic knowledge retired; production 0b5d503,
// docs a283d1e).
//
// Asserts durable truth across worker, webview and disk:
// 1. Seeded retired knowledge.json yields no Knowledge tab/controls and no instruction text.
// 2. Book and edition manual guidance save to their two durable homes through Instructions.
// 3. A fresh process reopens both homes from disk with their read hashes.
// 4. Empty save removes only that home; the retired knowledge file stays byte-identical.
// 5. A stale save after an external edit is refused without overwriting the external file.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, Key, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition, switchTab, waitForTranslationWorkspace } from "./e2e-translation-creation.js";
import { openManuscript, openTool, waitForTabSelected } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), "Native instructions E2E requires WebKitWebDriver.");

const scratch = mkdtempSync(path.join(os.tmpdir(), "iriebook-instructions-e2e-"));
const port = Number(process.env.INSTRUCTIONS_DRIVER_PORT || 9834);
const library = path.join(scratch, "library");
const originalDir = path.join(library, "original");
const editionDir = path.join(originalDir, "translations", "en");
const editionBookPath = path.join(editionDir, "manuscript.md");
const chaptersJson = path.join(editionDir, ".iriebook", "translation", "chapters.json");
const bookInstructions = path.join(originalDir, ".iriebook", "translations", "manual-instructions.md");
const editionInstructions = path.join(editionDir, ".iriebook", "translation", "manual-instructions.md");
const retiredKnowledge = path.join(editionDir, ".iriebook", "translation", "knowledge.json");

mkdirSync(originalDir, { recursive: true });
writeFileSync(path.join(originalDir, "novel.md"),
  "## Chapter One\n\nThe ferryman kept the lanterns burning while Mara counted the coins.\n");
writeFileSync(path.join(originalDir, "metadata.yaml"),
  "title: Instructions title\nauthor: Test Author\nlanguage: ro\n");

const owned = [];
let vite = null;
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}

async function ready(url, child) {
  for (let i = 0; i < 200; i++) {
    if (child?.exitCode !== null) throw new Error(`process exited: ${child.exitCode}`);
    try { if ((await fetch(url)).ok) return; } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw new Error(`service did not start: ${url}`);
}

async function bootSession(driverPort, sessionName) {
  const sessionEnv = {
    ...process.env,
    XDG_CONFIG_HOME: path.join(scratch, `config-${sessionName}`),
    XDG_DATA_HOME: path.join(scratch, `data-${sessionName}`),
    IRIEBOOK_WORKSPACE: library,
  };
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(driverPort), "--native-port", String(driverPort + 1)],
    { env: sessionEnv });
  await ready(`http://127.0.0.1:${driverPort}/status`, server);
  const driver = await new Builder().usingServer(`http://127.0.0.1:${driverPort}`)
    .withCapabilities({ browserName: "wry",
      "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
  await driver.manage().setTimeouts({ implicit: 0 });
  await driver.wait(async () =>
    (await driver.findElements(By.css("[data-testid='book-item']"))).length >= 1,
  30000, "book list did not load");
  return driver;
}

const button = text => By.xpath(`//button[normalize-space()='${text}']`);
const chapterOne = By.xpath("//button[starts-with(@data-testid,'chapter-') and @aria-label='Chapter One']");
const translationEditor = By.css(".cm-content[aria-label='Translation Markdown']");
const bookField = By.css("textarea[id='manual-instructions-book']");
const editionField = By.css("textarea[id='manual-instructions-edition']");
const bookCard = By.css("[data-testid='manual-instructions-book']");
const editionCard = By.css("[data-testid='manual-instructions-edition']");

async function locate(driver, loc, timeout = 20000, message) {
  return driver.wait(until.elementLocated(loc), timeout, message ?? `Element not found: ${loc}`);
}

async function press(driver, loc, timeout = 15000, message) {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      for (const element of await driver.findElements(loc)) {
        try {
          await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
          if (!(await element.isDisplayed()) || !(await element.isEnabled())) continue;
          await element.click();
          return element;
        } catch (error) {
          if (error.name === "StaleElementReferenceError" || error.name === "ElementNotInteractableError") continue;
          throw error;
        }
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

async function valueOf(driver, loc) {
  const element = await locate(driver, loc, 10000, `missing field ${loc}`);
  return driver.executeScript("return arguments[0].value;", element);
}

async function waitForValue(driver, loc, expected, timeout = 15000) {
  await driver.wait(async () => (await valueOf(driver, loc)) === expected, timeout,
    `${expected ? "saved guidance" : "empty guidance"} did not load into ${loc}`);
}

async function waitForFile(file, expected, timeout = 15000) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    if (expected === null && !existsSync(file)) return;
    if (expected !== null && existsSync(file) && readFileSync(file, "utf8") === expected) return;
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  const actual = existsSync(file) ? JSON.stringify(readFileSync(file, "utf8")) : "<absent>";
  throw new Error(`${file} did not become ${expected === null ? "<absent>" : JSON.stringify(expected)}; saw ${actual}`);
}

async function cardText(driver, loc) {
  const element = await locate(driver, loc, 10000, "missing instruction card");
  return (await element.getText()).trim();
}

async function openInstructions(driver) {
  await openManuscript(driver);
  await press(driver, chapterOne, 20000, "Chapter One button missing");
  await driver.wait(async () => {
    const editors = await driver.findElements(translationEditor);
    for (const editor of editors) {
      try { if (await editor.isDisplayed()) return true; } catch { /* re-render */ }
    }
    return false;
  }, 20000, "translation editor did not become visible");
  await openTool(driver, "Instructions");
  await waitForTabSelected(driver, "Instructions");
  await driver.wait(async () => {
    const panels = await driver.findElements(By.css("[data-testid='instructions-panel']"));
    return [...panels].some(panel => panel.isDisplayed?.());
  }, 15000, "instructions panel did not appear");
  await locate(driver, bookField, 15000, "book guidance field missing");
  await locate(driver, editionField, 15000, "edition guidance field missing");
}

async function assertNoKnowledgeControls(driver, label) {
  const found = await driver.executeScript(`
    const visible = element => Boolean(element && element.offsetParent !== null);
    const tabs = [...document.querySelectorAll("[role='tab'], button")]
      .filter(element => visible(element) && (element.textContent || "").trim() === "Knowledge")
      .map(element => element.textContent.trim());
    const buttons = [...document.querySelectorAll("button")]
      .filter(button => visible(button) && /knowledge/i.test(button.textContent || ""))
      .map(button => button.textContent.trim());
    const panels = [...document.querySelectorAll(
      "[data-testid='knowledge-panel'], [data-testid='knowledge-flow-panel'], [data-testid='knowledge-revision']"
    )].filter(visible).map(element => element.getAttribute("data-testid"));
    return { tabs, buttons, panels };
  `);
  assert.deepEqual(found, { tabs: [], buttons: [], panels: [] },
    `retired knowledge controls were visible after ${label}: ${JSON.stringify(found)}`);
}

async function typeInto(driver, loc, text) {
  const field = await locate(driver, loc, 10000, "instruction field missing");
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", field);
  await field.click();
  await driver.actions().keyDown(Key.CONTROL).sendKeys("a").keyUp(Key.CONTROL).perform();
  await driver.actions().sendKeys(Key.BACK_SPACE).perform();
  if (text) await field.sendKeys(text);
  await driver.wait(async () => (await driver.executeScript("return arguments[0].value;", field)) === (text ?? ""),
    10000, "instruction field did not accept typed text");
}

let driver = null;
let stage = "init";
try {
  for (const candidate of [1420, port, port + 1, port + 2, port + 3]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }

  stage = "build";
  await buildTauriBinary(path.join(ui, "src-tauri", "Cargo.toml"));
  try {
    const current = await fetch("http://127.0.0.1:1420");
    if (!current.ok) throw new Error(`Vite returned ${current.status}`);
  } catch {
    vite = start(process.execPath,
      [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"],
      { cwd: ui });
    await ready("http://127.0.0.1:1420", vite);
  }

  stage = "create-edition";
  driver = await bootSession(port, "instructions-a");
  await createTranslationEdition(driver, { name: "Instructions English", target: "en", returnToBooks: false });
  await driver.wait(async () => existsSync(chaptersJson), 20000,
    "edition creation did not initialize chapters.json");
  await waitForTranslationWorkspace(driver);

  const retiredBytes = JSON.stringify({
    format_version: 1,
    edition_id: "retired",
    revision: "retired-revision",
    entries: [{
      id: "retired-entry",
      status: "active",
      kind: { category: "terminology", source: "ferryman", preferred: "ferryman" },
      rationale: "Retired automatic knowledge must be untouched and invisible.",
      evidence: [],
      created_at: "2026-01-01T00:00:00Z",
      updated_at: "2026-01-01T00:00:00Z",
    }],
  }, null, 2);
  writeFileSync(retiredKnowledge, retiredBytes);

  stage = "open-instructions";
  await openInstructions(driver);
  await assertNoKnowledgeControls(driver, "opening Instructions");
  assert.equal(await valueOf(driver, bookField), "", "book guidance must start absent, not derived from knowledge.json");
  assert.equal(await valueOf(driver, editionField), "", "edition guidance must start absent");
  assert.match(await cardText(driver, bookCard), /No guidance recorded\./,
    "book guidance must show its empty state");
  assert.match(await cardText(driver, editionCard), /No guidance recorded\./,
    "edition guidance must show its empty state");
  assert.equal(existsSync(bookInstructions), false, "book guidance file must not exist before a save");
  assert.equal(existsSync(editionInstructions), false, "edition guidance file must not exist before a save");
  assert.equal(readFileSync(retiredKnowledge, "utf8"), retiredBytes,
    "opening Instructions must not rewrite the retired knowledge file");
  console.log("OPEN ok: both manual homes empty, no Knowledge controls, retired knowledge untouched");

  stage = "save-book";
  const BOOK_TEXT = "Keep the dry irony and the quiet harbour tone.";
  const EDITION_TEXT = "Use Romanian place names in this edition.";
  await typeInto(driver, bookField, BOOK_TEXT);
  await press(driver, button("Save book guidance"));
  await waitForFile(bookInstructions, BOOK_TEXT);
  await waitForValue(driver, bookField, BOOK_TEXT);
  await driver.wait(async () => /Read at /.test(await cardText(driver, bookCard)), 15000,
    "book guidance did not show its saved hash");
  assert.equal(existsSync(editionInstructions), false,
    "saving book guidance must not create the edition home");
  assert.equal(readFileSync(retiredKnowledge, "utf8"), retiredBytes,
    "saving book guidance must not touch the retired knowledge file");
  console.log("BOOK ok: book guidance persisted and displayed at its read hash");

  stage = "save-edition";
  await typeInto(driver, editionField, EDITION_TEXT);
  await press(driver, button("Save edition guidance"));
  await waitForFile(editionInstructions, EDITION_TEXT);
  await waitForValue(driver, editionField, EDITION_TEXT);
  await driver.wait(async () => /Read at /.test(await cardText(driver, editionCard)), 15000,
    "edition guidance did not show its saved hash");
  assert.equal(readFileSync(bookInstructions, "utf8"), BOOK_TEXT,
    "saving edition guidance must leave the book home unchanged");
  assert.equal(readFileSync(retiredKnowledge, "utf8"), retiredBytes,
    "saving edition guidance must not touch the retired knowledge file");
  console.log("EDITION ok: edition guidance persisted separately from the book home");

  stage = "reopen";
  await driver.quit();
  driver = await bootSession(port + 2, "instructions-b");
  await press(driver, By.xpath(`//li[@data-book-path='${editionBookPath}']//div[contains(@class,'font-medium')]`));
  await switchTab(driver, "Translations");
  await waitForTranslationWorkspace(driver);
  await openInstructions(driver);
  await waitForValue(driver, bookField, BOOK_TEXT);
  await waitForValue(driver, editionField, EDITION_TEXT);
  assert.match(await cardText(driver, bookCard), /Read at /, "reopened book guidance must keep its hash");
  assert.match(await cardText(driver, editionCard), /Read at /, "reopened edition guidance must keep its hash");
  await assertNoKnowledgeControls(driver, "reopening Instructions in a fresh process");
  assert.equal(readFileSync(retiredKnowledge, "utf8"), retiredBytes,
    "reopening must not rewrite the retired knowledge file");
  console.log("REOPEN ok: a fresh process loads both manual homes from disk");

  stage = "clear-book";
  await typeInto(driver, bookField, "");
  await press(driver, button("Save book guidance"));
  await waitForFile(bookInstructions, null);
  await driver.wait(async () => /No guidance recorded\./.test(await cardText(driver, bookCard)), 15000,
    "cleared book guidance did not show the empty state");
  assert.equal(readFileSync(editionInstructions, "utf8"), EDITION_TEXT,
    "clearing book guidance must leave the edition home untouched");
  assert.equal(readFileSync(retiredKnowledge, "utf8"), retiredBytes,
    "clearing book guidance must not touch the retired knowledge file");
  console.log("CLEAR ok: empty save removes only the book home");

  stage = "stale-refusal";
  const EXTERNAL = "External book edit.\n";
  writeFileSync(bookInstructions, EXTERNAL);
  await typeInto(driver, bookField, "Stale overwrite attempt.");
  await press(driver, button("Save book guidance"));
  const alert = await driver.wait(async () => {
    const texts = await driver.executeScript(`
      return [...document.querySelectorAll("[role='alert']")]
        .map(element => ({ text: (element.textContent || "").trim(), visible: element.offsetParent !== null }));
    `);
    const match = texts.find(item => /Manual instructions changed since they were loaded/.test(item.text));
    return match ? match.text : null;
  }, 15000, "stale save refusal did not surface an alert");
  assert.match(alert, /Manual instructions changed since they were loaded/,
    `stale save refusal copy changed: ${alert}`);
  assert.equal(readFileSync(bookInstructions, "utf8"), EXTERNAL,
    "a stale save must not overwrite the external edit");
  assert.equal(readFileSync(editionInstructions, "utf8"), EDITION_TEXT,
    "a stale save must not alter the other manual home");
  assert.equal(readFileSync(retiredKnowledge, "utf8"), retiredBytes,
    "a stale save must not touch the retired knowledge file");
  console.log("STALE ok: compare-and-swap refusal left the external edit untouched");

  console.log(`PASS: native manual instructions journey; fixtures retained at ${scratch}`);
  stage = "done";
} catch (error) {
  console.error(`[STAGE] native instructions journey failed during: ${stage}`);
  throw error;
} finally {
  if (driver) { try { await driver.quit(); } catch { /* gone */ } }
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
  if (vite) { try { vite.kill("SIGTERM"); } catch { /* gone */ } }
}
