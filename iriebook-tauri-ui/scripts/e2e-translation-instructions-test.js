#!/usr/bin/env node
// Native manual-instructions journey.
//
// Asserts durable truth across worker, webview and disk:
// 1. The normal non-fullscreen chapter workspace scrolls the Instructions content itself.
// 2. Only edition-first guidance cards remain, each with an aligned icon+Save action after
//    its label, disabled/dark when clean, primary/enabled when dirty, full accessible label.
// 3. Book and edition manual guidance save to their two durable homes through Instructions.
// 4. A fresh process reopens both homes from disk with the retired knowledge file untouched.
// 5. Empty save removes only that home; a stale save is refused without overwriting edits.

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
const vitePort = Number(process.env.IRIEBOOK_E2E_VITE_PORT || 1420);
const viteUrl = `http://127.0.0.1:${vitePort}`;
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

async function prepareNormalViewport(driver, sessionName) {
  await driver.manage().window().maximize().catch(() => {});
  await driver.manage().window().setRect({ width: 1180, height: 560 }).catch(() => {});
  await driver.sleep(300);
  const viewport = await driver.executeScript("return { width: window.innerWidth, height: window.innerHeight };");
  console.log(`[EVIDENCE] ${sessionName} viewport=${viewport.width}x${viewport.height}`);
}

const chapterOne = By.xpath("//button[starts-with(@data-testid,'chapter-') and @aria-label='Chapter One']");
const translationEditor = By.css(".cm-content[aria-label='Translation Markdown']");
const bookField = By.css("textarea[id='manual-instructions-book']");
const editionField = By.css("textarea[id='manual-instructions-edition']");
const bookCard = "[data-testid='manual-instructions-book']";
const editionCard = "[data-testid='manual-instructions-edition']";
const bookSave = By.css(`${bookCard} button`);
const editionSave = By.css(`${editionCard} button`);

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

async function saveState(driver, cardSelector) {
  return driver.executeScript(`
    const button = document.querySelector(arguments[0])?.querySelector("button");
    if (!button) return null;
    const style = getComputedStyle(button);
    return {
      disabled: button.disabled,
      classes: button.className,
      text: (button.textContent || "").trim(),
      aria: button.getAttribute("aria-label"),
      background: style.backgroundColor,
      color: style.color,
    };
  `, cardSelector);
}

async function waitForSaveState(driver, cardSelector, dirty, label, timeout = 10000) {
  await driver.wait(async () => {
    const state = await saveState(driver, cardSelector);
    if (!state) return false;
    return dirty
      ? !state.disabled && state.classes.includes("bg-primary") && !state.classes.includes("bg-background")
      : state.disabled && state.classes.includes("bg-background") && !state.classes.includes("bg-primary");
  }, timeout, `${label}: save button did not become ${dirty ? "dirty primary enabled" : "clean outline disabled"}`);
  return saveState(driver, cardSelector);
}

async function assertPanelContract(driver, label) {
  const state = await driver.executeScript(`
    const panel = document.querySelector("[data-testid='instructions-panel']");
    const editionCard = document.querySelector("[data-testid='manual-instructions-edition']");
    const bookCard = document.querySelector("[data-testid='manual-instructions-book']");
    if (!panel || !editionCard || !bookCard) return { present: false };
    const editionLabel = editionCard.querySelector("label");
    const bookLabel = bookCard.querySelector("label");
    const editionButton = editionCard.querySelector("button");
    const bookButton = bookCard.querySelector("button");
    const fieldFor = card => {
      const label = card.querySelector("label");
      const id = label?.getAttribute("for");
      const field = id ? document.getElementById(id) : null;
      return { id, tag: field?.tagName ?? null };
    };
    const buttonState = button => {
      const svg = button?.querySelector("svg");
      const label = [...(button?.children || [])].find(element => element.tagName === "SPAN");
      return {
        text: (button?.textContent || "").trim(),
        aria: button?.getAttribute("aria-label") ?? null,
        hasDirectIcon: Boolean(svg && svg.parentElement === button),
        hasDirectLabel: Boolean(label && label.parentElement === button
          && [...label.classList].some(name => name.startsWith("translate-y-"))
          && (label.textContent || "").trim() === "Save"),
        nestedLabelWrapper: Boolean(button?.querySelector("span span")),
      };
    };
    const removedPhrases = ["Translation instructions", "Manual instructions", "No guidance recorded"];
    const leaves = [...panel.querySelectorAll("*")]
      .filter(element => element.children.length === 0)
      .map(element => (element.textContent || "").trim())
      .filter(Boolean);
    return {
      present: true,
      ariaLabel: panel.getAttribute("aria-label"),
      editionFirst: Boolean(editionCard.compareDocumentPosition(bookCard) & Node.DOCUMENT_POSITION_FOLLOWING),
      editionLabelFor: editionLabel?.getAttribute("for") ?? null,
      bookLabelFor: bookLabel?.getAttribute("for") ?? null,
      editionField: fieldFor(editionCard),
      bookField: fieldFor(bookCard),
      editionSaveAfterLabel: editionLabel?.nextElementSibling === editionButton,
      bookSaveAfterLabel: bookLabel?.nextElementSibling === bookButton,
      editionSave: buttonState(editionButton),
      bookSave: buttonState(bookButton),
      removedFound: leaves.filter(text =>
        removedPhrases.some(phrase => text.includes(phrase)) || text.startsWith("Read at ")),
    };
  `);
  assert.equal(state.present, true, `${label}: instructions panel or cards missing`);
  assert.equal(state.ariaLabel, "Instructions", `${label}: panel label changed`);
  assert.equal(state.editionFirst, true, `${label}: edition guidance must render before book guidance`);
  assert.equal(state.editionLabelFor, "manual-instructions-edition", `${label}: edition label target changed`);
  assert.equal(state.bookLabelFor, "manual-instructions-book", `${label}: book label target changed`);
  assert.deepEqual(state.editionField, { id: "manual-instructions-edition", tag: "TEXTAREA" },
    `${label}: edition label does not bound its field`);
  assert.deepEqual(state.bookField, { id: "manual-instructions-book", tag: "TEXTAREA" },
    `${label}: book label does not bound its field`);
  assert.equal(state.editionSaveAfterLabel, true, `${label}: edition save must follow its label`);
  assert.equal(state.bookSaveAfterLabel, true, `${label}: book save must follow its label`);
  assert.equal(state.editionSave.text, "Save", `${label}: edition save visible copy changed`);
  assert.equal(state.bookSave.text, "Save", `${label}: book save visible copy changed`);
  assert.equal(state.editionSave.aria, "Save edition guidance", `${label}: edition accessible label changed`);
  assert.equal(state.bookSave.aria, "Save book guidance", `${label}: book accessible label changed`);
  for (const [name, save] of [["edition", state.editionSave], ["book", state.bookSave]]) {
    assert.equal(save.hasDirectIcon, true, `${label}: ${name} save icon must be a direct button child`);
    assert.equal(save.hasDirectLabel, true, `${label}: ${name} save label must be a direct translated span`);
    assert.equal(save.nestedLabelWrapper, false, `${label}: ${name} save label must not add a nested wrapper span`);
  }
  assert.deepEqual(state.removedFound, [],
    `${label}: removed instructions headings/status/hash text is still rendered`);
  return state;
}

async function assertNormalWindowScroll(driver) {
  const state = await driver.executeScript(`
    const panel = document.querySelector("[data-testid='instructions-panel']");
    const dialog = panel?.closest("dialog");
    if (!panel || !dialog) return { present: false };
    const style = getComputedStyle(dialog);
    const rect = dialog.getBoundingClientRect();
    return {
      present: true,
      role: dialog.getAttribute("role"),
      modal: dialog.matches(":modal"),
      position: style.position,
      overflowY: style.overflowY,
      scrollHeight: dialog.scrollHeight,
      clientHeight: dialog.clientHeight,
      scrollTop: dialog.scrollTop,
      rect: { x: rect.x, y: rect.y, width: rect.width, height: rect.height },
      innerWidth: window.innerWidth,
      innerHeight: window.innerHeight,
    };
  `);
  assert.equal(state.present, true, "normal-window instructions panel missing");
  assert.equal(state.role, "presentation", `workspace must stay in normal non-fullscreen mode: ${JSON.stringify(state)}`);
  assert.equal(state.modal, false, `normal workspace dialog must not be modal: ${JSON.stringify(state)}`);
  assert.equal(state.position, "relative", `normal workspace dialog must stay in flow: ${JSON.stringify(state)}`);
  assert.match(state.overflowY, /^(auto|scroll)$/, `normal workspace dialog must own its overflow: ${JSON.stringify(state)}`);
  assert.ok(state.scrollHeight > state.clientHeight + 2,
    `normal workspace dialog content must overflow at this viewport: ${JSON.stringify(state)}`);
  const x = Math.round(state.rect.x + state.rect.width / 2);
  const y = Math.round(state.rect.y + 22);
  let after = null;
  for (let step = 0; step < 10; step++) {
    await driver.actions().scroll(x, y, 0, 450).perform();
    await driver.sleep(200);
    after = await driver.executeScript(`
      const dialog = document.querySelector("[data-testid='instructions-panel']").closest("dialog");
      const book = document.querySelector("[data-testid='manual-instructions-book']");
      const dialogRect = dialog.getBoundingClientRect();
      const bookRect = book.getBoundingClientRect();
      return {
        scrollTop: dialog.scrollTop,
        atBottom: dialog.scrollTop + dialog.clientHeight >= dialog.scrollHeight - 2,
        bookVisible: bookRect.top >= dialogRect.top - 1 && bookRect.bottom <= dialogRect.bottom + 1,
        scrollY: window.scrollY,
      };
    `);
    if (after.atBottom) break;
  }
  assert.ok(after.scrollTop > 0, `wheel did not scroll the normal-window dialog: ${JSON.stringify(after)}`);
  assert.equal(after.atBottom, true, `wheel did not reach the dialog bottom: ${JSON.stringify(after)}`);
  assert.equal(after.bookVisible, true, `book guidance card not reachable inside dialog: ${JSON.stringify(after)}`);
  assert.equal(after.scrollY, 0, "dialog scrolling must not scroll the app shell");
  console.log(`SCROLL ok: normal-window dialog overflowY=${state.overflowY} content=${state.scrollHeight}/${state.clientHeight} scrollTop=${after.scrollTop} viewport=${state.innerWidth}x${state.innerHeight}`);
  await driver.executeScript(`
    const dialog = document.querySelector("[data-testid='instructions-panel']").closest("dialog");
    dialog.scrollTop = 0;
  `);
}

async function assertSaveTooltip(driver, cardSelector, expected) {
  const button = await locate(driver, By.css(`${cardSelector} button`), 10000, "save button missing");
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", button);
  const point = await driver.executeScript(`
    const rect = arguments[0].getBoundingClientRect();
    return { x: Math.round(rect.x + rect.width / 2), y: Math.round(rect.y + rect.height / 2) };
  `, button);
  await driver.actions().move({ x: point.x, y: point.y }).perform();
  await driver.wait(async () => {
    const tooltips = await driver.executeScript(`
      return [...document.querySelectorAll("[role='tooltip']")]
        .filter(element => element.offsetParent !== null)
        .map(element => (element.textContent || "").trim());
    `);
    return tooltips.includes(expected);
  }, 5000, `tooltip ${expected} did not appear on hover`);
  await driver.actions().move({ x: 4, y: 4 }).perform();
  await driver.sleep(250);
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
  for (const candidate of [vitePort, port, port + 1, port + 2, port + 3]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }

  stage = "build";
  await buildTauriBinary(path.join(ui, "src-tauri", "Cargo.toml"));
  try {
    const current = await fetch(viteUrl);
    if (!current.ok) throw new Error(`Vite returned ${current.status}`);
  } catch {
    vite = start(process.execPath,
      [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", String(vitePort), "--strictPort"],
      { cwd: ui });
    await ready(viteUrl, vite);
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
  await prepareNormalViewport(driver, "instructions-a");
  await openInstructions(driver);
  await driver.sleep(250);
  await assertNoKnowledgeControls(driver, "opening Instructions");
  assert.equal(await valueOf(driver, bookField), "", "book guidance must start absent, not derived from knowledge.json");
  assert.equal(await valueOf(driver, editionField), "", "edition guidance must start absent");
  const openBookClean = await waitForSaveState(driver, bookCard, false, "opening book save");
  const openEditionClean = await waitForSaveState(driver, editionCard, false, "opening edition save");
  assert.equal(openBookClean.background, openEditionClean.background,
    "both clean save buttons must share the outline background");
  await assertPanelContract(driver, "opening Instructions");
  assert.equal(existsSync(bookInstructions), false, "book guidance file must not exist before a save");
  assert.equal(existsSync(editionInstructions), false, "edition guidance file must not exist before a save");
  assert.equal(readFileSync(retiredKnowledge, "utf8"), retiredBytes,
    "opening Instructions must not rewrite the retired knowledge file");
  await assertNormalWindowScroll(driver);
  console.log("OPEN ok: edition-first simplified panel, both homes empty, clean disabled saves, normal-window dialog scroll, no Knowledge controls, retired knowledge untouched");

  stage = "save-book";
  const BOOK_TEXT = "Keep the dry irony and the quiet harbour tone.";
  const EDITION_TEXT = "Use Romanian place names in this edition.";
  const bookClean = await saveState(driver, bookCard);
  await typeInto(driver, bookField, BOOK_TEXT);
  const bookDirty = await waitForSaveState(driver, bookCard, true, "book save after typing");
  assert.notEqual(bookDirty.background, bookClean.background,
    `dirty primary save must differ from clean outline: ${JSON.stringify({ clean: bookClean, dirty: bookDirty })}`);
  await waitForSaveState(driver, editionCard, false, "edition save while book is dirty");
  await assertSaveTooltip(driver, bookCard, "Save book guidance");
  await press(driver, bookSave);
  await waitForFile(bookInstructions, BOOK_TEXT);
  await waitForValue(driver, bookField, BOOK_TEXT);
  await waitForSaveState(driver, bookCard, false, "book save after persisting");
  await waitForSaveState(driver, editionCard, false, "edition save after book save");
  await assertPanelContract(driver, "after book save");
  assert.equal(existsSync(editionInstructions), false,
    "saving book guidance must not create the edition home");
  assert.equal(readFileSync(retiredKnowledge, "utf8"), retiredBytes,
    "saving book guidance must not touch the retired knowledge file");
  console.log("BOOK ok: book guidance persisted, save returned clean disabled, tooltip shown, edition untouched");

  stage = "save-edition";
  await typeInto(driver, editionField, EDITION_TEXT);
  await waitForSaveState(driver, editionCard, true, "edition save after typing");
  await waitForSaveState(driver, bookCard, false, "book save while edition is dirty");
  await assertSaveTooltip(driver, editionCard, "Save edition guidance");
  await press(driver, editionSave);
  await waitForFile(editionInstructions, EDITION_TEXT);
  await waitForValue(driver, editionField, EDITION_TEXT);
  await waitForSaveState(driver, editionCard, false, "edition save after persisting");
  await waitForSaveState(driver, bookCard, false, "book save after edition save");
  await assertPanelContract(driver, "after edition save");
  assert.equal(readFileSync(bookInstructions, "utf8"), BOOK_TEXT,
    "saving edition guidance must leave the book home unchanged");
  assert.equal(readFileSync(retiredKnowledge, "utf8"), retiredBytes,
    "saving edition guidance must not touch the retired knowledge file");
  console.log("EDITION ok: edition guidance persisted separately, save returned clean disabled, tooltip shown");

  stage = "reopen";
  await driver.quit();
  driver = await bootSession(port + 2, "instructions-b");
  await press(driver, By.xpath(`//li[@data-book-path='${editionBookPath}']//div[contains(@class,'font-medium')]`));
  await switchTab(driver, "Translations");
  await waitForTranslationWorkspace(driver);
  await prepareNormalViewport(driver, "instructions-b");
  await openInstructions(driver);
  await waitForValue(driver, bookField, BOOK_TEXT);
  await waitForValue(driver, editionField, EDITION_TEXT);
  await waitForSaveState(driver, bookCard, false, "reopened book save");
  await waitForSaveState(driver, editionCard, false, "reopened edition save");
  await assertPanelContract(driver, "reopening Instructions in a fresh process");
  await assertNoKnowledgeControls(driver, "reopening Instructions in a fresh process");
  assert.equal(readFileSync(bookInstructions, "utf8"), BOOK_TEXT,
    "reopening must read the persisted book guidance");
  assert.equal(readFileSync(editionInstructions, "utf8"), EDITION_TEXT,
    "reopening must read the persisted edition guidance");
  assert.equal(readFileSync(retiredKnowledge, "utf8"), retiredBytes,
    "reopening must not rewrite the retired knowledge file");
  console.log("REOPEN ok: a fresh process reloads both manual homes with clean disabled saves and no Knowledge controls");

  stage = "clear-book";
  await typeInto(driver, bookField, "");
  await waitForSaveState(driver, bookCard, true, "book save after clearing");
  await waitForSaveState(driver, editionCard, false, "edition save while clearing book");
  await press(driver, bookSave);
  await waitForFile(bookInstructions, null);
  await waitForValue(driver, bookField, "");
  await waitForSaveState(driver, bookCard, false, "book save after removal");
  await assertPanelContract(driver, "after clearing book guidance");
  assert.equal(readFileSync(editionInstructions, "utf8"), EDITION_TEXT,
    "clearing book guidance must leave the edition home untouched");
  assert.equal(readFileSync(retiredKnowledge, "utf8"), retiredBytes,
    "clearing book guidance must not touch the retired knowledge file");
  console.log("CLEAR ok: empty save removes only the book home and returns clean disabled");

  stage = "stale-refusal";
  const EXTERNAL = "External book edit.\n";
  writeFileSync(bookInstructions, EXTERNAL);
  await typeInto(driver, bookField, "Stale overwrite attempt.");
  await waitForSaveState(driver, bookCard, true, "book save before stale attempt");
  await press(driver, bookSave);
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
  assert.equal(await valueOf(driver, bookField), "Stale overwrite attempt.",
    "stale refusal must keep the attempted text available for retry");
  await waitForSaveState(driver, bookCard, true, "book save remains retryable after stale refusal");
  assert.equal(readFileSync(bookInstructions, "utf8"), EXTERNAL,
    "a stale save must not overwrite the external edit");
  assert.equal(readFileSync(editionInstructions, "utf8"), EDITION_TEXT,
    "a stale save must not alter the other manual home");
  assert.equal(readFileSync(retiredKnowledge, "utf8"), retiredBytes,
    "a stale save must not touch the retired knowledge file");
  console.log("STALE ok: compare-and-swap refusal kept attempted text and retryable dirty save, external edit untouched");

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
