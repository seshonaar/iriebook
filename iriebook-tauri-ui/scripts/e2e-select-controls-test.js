#!/usr/bin/env node
// Native acceptance for the shared selection controls:
// - standard Select portaled options, bounds, long-list scrolling and reachability;
// - searchable AI model Combobox filtering, selection, context-window fill and save;
// - keyboard operation, disabled and empty states;
// - no visible native <select> remains except the documented editor overlay.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Builder, By, Key, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { switchTab, waitForTranslationWorkspace } from "./e2e-translation-creation.js";
import {
  KIND_LABEL,
  chooseSelectOption,
  comboboxByLabel,
  comboboxOptionValues,
  comboboxQueryInput,
  isControlDisabled,
  normalizedText,
  openCombobox,
  selectedControlLabel,
  setComboboxQuery,
  waitForSelectedLabel,
} from "./e2e-controls.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native select acceptance requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH. Missing: ${nativeDriver}`);

const scratch = mkdtempSync("/tmp/opencode/select-controls-e2e-");
const port = Number(process.env.SELECT_DRIVER_PORT || 9731);
const stubPort = Number(process.env.MODEL_DISCOVERY_STUB_PORT || 9805);
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}

async function ready(url, child, label = url, attempts = 120) {
  for (let i = 0; i < attempts; i++) {
    if (child?.exitCode !== null && child?.exitCode !== undefined) {
      throw new Error(`${label} exited early: ${child.exitCode}`);
    }
    try { if ((await fetch(url)).ok) return; } catch { /* still starting */ }
    await sleep(100);
  }
  throw new Error(`service did not start: ${label}`);
}

function seedSource(library) {
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  writeFileSync(path.join(originalDir, "novel.md"), "## Chapter One\nOriginal prose.\n");
  writeFileSync(path.join(originalDir, "metadata.yaml"),
    "title: Original book\nauthor: Select Acceptance\nlanguage: ro\n");
  const sourceId = "11111111-1111-4111-8111-111111111111";
  mkdirSync(path.join(originalDir, ".iriebook", "translations"), { recursive: true });
  writeFileSync(path.join(originalDir, ".iriebook", "translations", "project.json"), JSON.stringify({
    format_version: 1, source_id: sourceId, manuscript: "novel.md",
  }, null, 2));
  return { originalDir, sourceId };
}

function seedEditions(library, count) {
  const { originalDir, sourceId } = seedSource(library);
  for (let index = 1; index <= count; index++) {
    const number = String(index).padStart(2, "0");
    const editionDir = path.join(originalDir, "translations", `edition-${number}`);
    const stateDir = path.join(editionDir, ".iriebook", "translation");
    mkdirSync(stateDir, { recursive: true });
    writeFileSync(path.join(editionDir, "manuscript.md"), `## Chapter One\nTranslated edition ${number}.\n`);
    writeFileSync(path.join(editionDir, "metadata.yaml"),
      `title: Edition ${number}\nauthor: Select Acceptance\nlanguage: en\n`);
    const editionId = `00000000-0000-4000-8000-${String(index).padStart(12, "0")}`;
    writeFileSync(path.join(stateDir, "edition.json"), JSON.stringify({
      format_version: 1,
      edition_id: editionId,
      source_id: sourceId,
      name: `Edition ${number}`,
      source_language: "ro",
      target_language: "en",
      manuscript: "manuscript.md",
    }, null, 2));
  }
}

async function bootApp(workDir, workspace, driverPort) {
  const env = {
    ...process.env,
    IRIEBOOK_WORKSPACE: workspace,
    XDG_CONFIG_HOME: path.join(workDir, "config"),
    XDG_DATA_HOME: path.join(workDir, "data"),
  };
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(driverPort), "--native-port", String(driverPort + 1)],
    { env });
  await ready(`http://127.0.0.1:${driverPort}/status`, server, `tauri-driver ${driverPort}`);
  const driver = await new Builder().usingServer(`http://127.0.0.1:${driverPort}`)
    .withCapabilities({ browserName: "wry",
      "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
  return { driver, server };
}

async function stopApp(app) {
  if (!app) return;
  try { await app.driver.quit(); } catch { /* session may already be gone */ }
  try { app.server.kill("SIGTERM"); } catch { /* gone */ }
}

async function visibleElements(driver, locator) {
  const result = [];
  for (const element of await driver.findElements(locator)) {
    try { if (await element.isDisplayed()) result.push(element); } catch { /* stale */ }
  }
  return result;
}

async function clickVisible(driver, locator, timeout = 15000, message = "control missing") {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      for (const element of await driver.findElements(locator)) {
        try {
          if (!(await element.isDisplayed())) continue;
          await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
          try {
            await element.click();
          } catch (error) {
            if (!["ElementClickInterceptedError", "ElementNotInteractableError"].includes(error.name)) throw error;
            await sleep(150);
            await driver.executeScript("arguments[0].click();", element);
          }
          return element;
        } catch (error) {
          lastError = error;
          if (!["StaleElementReferenceError", "NoSuchElementError"].includes(error.name)) throw error;
        }
      }
    } catch (error) {
      lastError = error;
    }
    await sleep(100);
  }
  throw lastError ?? new Error(message);
}

async function visibleListboxes(driver) {
  return visibleElements(driver, By.css("[role='listbox']"));
}

async function inspectOpenSelect(driver) {
  return driver.executeScript(`
    const listbox = [...document.querySelectorAll("[role='listbox']")]
      .find(element => element.offsetParent !== null) ?? null;
    if (!listbox) return null;
    const wrapper = listbox.closest("[data-radix-popper-content-wrapper]");
    const content = wrapper?.firstElementChild ?? listbox;
    const viewport = listbox.querySelector("[data-radix-select-viewport]")
      ?? [...listbox.querySelectorAll("*")].find(element => element.scrollHeight > element.clientHeight)
      ?? listbox;
    const rect = content.getBoundingClientRect();
    const options = [...listbox.querySelectorAll("[role='option']")];
    const last = options[options.length - 1] ?? null;
    return {
      rect: { top: rect.top, bottom: rect.bottom, left: rect.left, right: rect.right,
        width: rect.width, height: rect.height },
      viewport: { width: window.innerWidth, height: window.innerHeight },
      insideDialog: Boolean(content.closest("[role='dialog']")),
      insideConnections: Boolean(content.closest("[data-testid='connections-section']")),
      insideHeader: Boolean(content.closest("header")),
      scrollHeight: viewport.scrollHeight,
      clientHeight: viewport.clientHeight,
      optionCount: options.length,
      texts: options.map(option => (option.textContent ?? "").replace(/\\s+/g, " ").trim()),
      lastText: last ? (last.textContent ?? "").replace(/\\s+/g, " ").trim() : null,
    };
  `);
}

function assertWithinViewport(rect, viewport, label) {
  assert.ok(rect.left >= -1 && rect.top >= -1, `${label}: menu starts outside the viewport: ${JSON.stringify(rect)}`);
  assert.ok(rect.right <= viewport.width + 1 && rect.bottom <= viewport.height + 1,
    `${label}: menu is clipped by the viewport: ${JSON.stringify({ rect, viewport })}`);
}

async function clickOptionByText(driver, text) {
  const deadline = Date.now() + 10000;
  while (Date.now() < deadline) {
    for (const option of await visibleElements(driver, By.css("[role='option']"))) {
      try {
        if (normalizedText(await option.getAttribute("textContent")) === normalizedText(text)) {
          await driver.executeScript("arguments[0].scrollIntoView({block:'nearest'});", option);
          try { await option.click(); } catch (error) {
            if (!["ElementClickInterceptedError", "ElementNotInteractableError"].includes(error.name)) throw error;
            await driver.executeScript("arguments[0].click();", option);
          }
          return;
        }
      } catch { /* stale */ }
    }
    await sleep(100);
  }
  throw new Error(`option not found: ${text}`);
}

async function clickComboboxValue(driver, value) {
  const deadline = Date.now() + 10000;
  while (Date.now() < deadline) {
    for (const option of await visibleElements(driver, By.css("[cmdk-item]"))) {
      try {
        if ((await option.getAttribute("data-value")) === value) {
          await driver.executeScript("arguments[0].scrollIntoView({block:'nearest'});", option);
          try { await option.click(); } catch (error) {
            if (!["ElementClickInterceptedError", "ElementNotInteractableError"].includes(error.name)) throw error;
            await driver.executeScript("arguments[0].click();", option);
          }
          return;
        }
      } catch { /* stale */ }
    }
    await sleep(100);
  }
  throw new Error(`combobox option not found: ${value}`);
}

async function inspectOpenCombobox(driver) {
  return driver.executeScript(`
    const input = document.querySelector("input[cmdk-input]");
    if (!input) return null;
    const content = input.closest("[data-radix-popper-content-wrapper]")?.firstElementChild
      ?? input.closest(".z-50") ?? input.parentElement.parentElement;
    const list = content.querySelector("[cmdk-list]")
      ?? content.querySelector("[role='listbox']")
      ?? [...content.querySelectorAll("*")].find(element => element.scrollHeight > element.clientHeight)
      ?? content;
    const rect = content.getBoundingClientRect();
    const listRect = list.getBoundingClientRect();
    const options = [...content.querySelectorAll("[cmdk-item]")];
    const last = options[options.length - 1] ?? null;
    const lastRect = last?.getBoundingClientRect() ?? null;
    const settingsDialog = [...document.querySelectorAll("[role='dialog']")]
      .find(element => element.querySelector("[data-testid='connections-section']"));
    return {
      rect: { top: rect.top, bottom: rect.bottom, left: rect.left, right: rect.right },
      listRect: { top: listRect.top, bottom: listRect.bottom },
      viewport: { width: window.innerWidth, height: window.innerHeight },
      insideDialog: Boolean(settingsDialog && settingsDialog.contains(content)),
      insideConnections: Boolean(content.closest("[data-testid='connections-section']")),
      scrollHeight: list.scrollHeight,
      clientHeight: list.clientHeight,
      optionCount: options.length,
      lastValue: last?.getAttribute("data-value") ?? null,
      lastText: last ? (last.textContent ?? "").replace(/\\s+/g, " ").trim() : null,
      lastRect: lastRect ? { top: lastRect.top, bottom: lastRect.bottom } : null,
    };
  `);
}

async function inputValue(driver, locator) {
  const [element] = await visibleElements(driver, locator);
  assert.ok(element, `input missing: ${locator}`);
  return element.getAttribute("value");
}

async function waitFor(predicate, timeout, message) {
  const deadline = Date.now() + timeout;
  let last;
  while (Date.now() < deadline) {
    try {
      last = await predicate();
      if (last) return last;
    } catch (error) {
      last = error;
    }
    await sleep(100);
  }
  throw new Error(`${message}${last ? ` (last: ${last?.message ?? JSON.stringify(last)})` : ""}`);
}

let app = null;
let phase2 = null;
let vite = null;
try {
  for (const candidate of [1420, port, port + 3]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    assert(!busy, `test port already in use: ${candidate}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));

  const stub = start(process.execPath, [path.join(ui, "scripts/fake-model-discovery-api.js")],
    { env: { ...process.env, MODEL_DISCOVERY_STUB_PORT: String(stubPort) } });
  await ready(`http://127.0.0.1:${stubPort}/v1/models`, stub, "model discovery fixture");
  const advertised = await (await fetch(`http://127.0.0.1:${stubPort}/v1/models`)).json();
  assert.equal(advertised.data.length, 62, "fixture must advertise 62 models");

  vite = start(process.execPath,
    [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"],
    { cwd: ui });
  await ready("http://127.0.0.1:1420", vite, "vite dev server");

  // ---- Phase 1: disabled/empty tone of the edition picker -------------------
  const emptyLibrary = path.join(scratch, "library-empty");
  seedSource(emptyLibrary);
  app = await bootApp(path.join(scratch, "phase1"), emptyLibrary, port);
  {
    const driver = app.driver;
    await waitFor(async () => (await driver.findElements(By.css("[data-testid='book-item']"))).length === 1,
      30000, "source row did not load");
    await switchTab(driver, "Translations");
    const editionTrigger = comboboxByLabel("Translation edition");
    await driver.wait(until.elementLocated(editionTrigger), 15000, "Translation edition control missing");
    assert.equal(await isControlDisabled(driver, editionTrigger, 15000), true,
      "Translation edition select must be disabled when the library has no editions");
    assert.equal(await selectedControlLabel(driver, editionTrigger), "No translation editions in this library yet.",
      "Disabled edition select must show its empty-library label");
    const trigger = await driver.findElement(editionTrigger);
    await driver.executeScript("arguments[0].click();", trigger).catch(() => {});
    await sleep(300);
    assert.equal((await visibleListboxes(driver)).length, 0,
      "Disabled select must not open a listbox");
    const visibleNative = await driver.executeScript(`
      return [...document.querySelectorAll("select")]
        .filter(element => element.offsetParent !== null)
        .map(element => element.getAttribute("data-testid") ?? element.getAttribute("aria-label") ?? "native");
    `);
    assert.deepEqual(visibleNative, [], "No visible native select should remain on the Translations surface");
    console.log("PASS 1: disabled edition select stays closed and shows the empty-library state");
  }
  await stopApp(app);
  app = null;

  // ---- Phase 2: long standard Select + searchable model picker --------------
  const fullLibrary = path.join(scratch, "library-full");
  seedEditions(fullLibrary, 30);
  phase2 = await bootApp(path.join(scratch, "phase2"), fullLibrary, port + 3);
  const driver = phase2.driver;
  const connectionsFile = path.join(scratch, "phase2", "data", "iriebook", "connections", "connections.json");
  await waitFor(async () => (await driver.findElements(By.css("[data-testid='book-item']"))).length >= 31,
    40000, "seeded books and editions did not load");
  await switchTab(driver, "Translations");

  const editionTrigger = comboboxByLabel("Translation edition");
  await driver.wait(until.elementLocated(editionTrigger), 15000, "Translation edition control missing");
  const initialEditionLabel = await waitFor(async () => {
    const label = await selectedControlLabel(driver, editionTrigger, 1000);
    return label && label !== "Choose an edition"
      && label !== "No translation editions in this library yet." ? label : null;
  }, 15000, "edition picker did not show an active edition");
  assert.match(initialEditionLabel, /^Edition \d+$/, `unexpected initial edition label: ${initialEditionLabel}`);
  await clickVisible(driver, editionTrigger, 15000, "Translation edition trigger missing");
  await driver.wait(async () => (await visibleListboxes(driver)).length > 0, 10000,
    "long edition select did not open a portal listbox");
  const longSelect = await inspectOpenSelect(driver);
  assert.ok(longSelect, "long edition select listbox missing");
  assertWithinViewport(longSelect.rect, longSelect.viewport, "long edition select");
  assert.equal(longSelect.insideHeader, false, "edition options must be portaled outside the header");
  assert.equal(longSelect.optionCount, 31, `expected the empty choice plus 30 editions, saw ${longSelect.optionCount}`);
  assert.ok(longSelect.texts.includes("Edition 30"), "last seeded edition missing from the long select");
  assert.ok(longSelect.scrollHeight > longSelect.clientHeight,
    `long select should scroll internally (${longSelect.scrollHeight} <= ${longSelect.clientHeight})`);
  const reach = await driver.executeScript(`
    const listbox = [...document.querySelectorAll("[role='listbox']")]
      .find(element => element.offsetParent !== null);
    const options = [...listbox.querySelectorAll("[role='option']")];
    const last = options[options.length - 1];
    last.scrollIntoView({ block: "nearest" });
    const viewport = listbox.querySelector("[data-radix-select-viewport]")
      ?? [...listbox.querySelectorAll("*")].find(element => element.scrollHeight > element.clientHeight)
      ?? listbox;
    const optionRect = last.getBoundingClientRect();
    const viewportRect = viewport.getBoundingClientRect();
    return {
      text: (last.textContent ?? "").replace(/\\s+/g, " ").trim(),
      optionRect: { top: optionRect.top, bottom: optionRect.bottom },
      viewportRect: { top: viewportRect.top, bottom: viewportRect.bottom },
      viewportHeight: window.innerHeight,
      reachable: optionRect.top >= Math.max(0, viewportRect.top) - 1
        && optionRect.bottom <= Math.min(window.innerHeight, viewportRect.bottom) + 1,
    };
  `);
  assert.equal(reach.text, "Edition 30", "last edition option label changed unexpectedly");
  assert.equal(reach.reachable, true, `last long-list option was not reachable: ${JSON.stringify(reach)}`);
  await clickOptionByText(driver, "Edition 30");
  await waitForSelectedLabel(driver, editionTrigger, "Edition 30", "long select did not commit Edition 30");
  await waitForTranslationWorkspace(driver, 20000);
  console.log("PASS 2: long standard Select portals, scrolls internally and reaches its last option");

  const visibleNonOverlaySelects = await driver.executeScript(`
    return [...document.querySelectorAll("select")]
      .filter(element => element.offsetParent !== null && !(element.getAttribute("data-testid") ?? "").startsWith("overlay-select"))
      .map(element => element.getAttribute("aria-label") ?? element.getAttribute("data-testid") ?? "native");
  `);
  assert.deepEqual(visibleNonOverlaySelects, [],
    "Only the documented Markdown editor overlay select may remain native");

  // Open the settings dialog on its AI Connection tab.
  await clickVisible(driver, By.css("[aria-label='Translation settings']"), 15000, "translation settings trigger missing");
  await clickVisible(driver, By.xpath("//button[@role='tab' and normalize-space()='AI Connection']"),
    10000, "AI Connection tab missing");
  await driver.wait(until.elementLocated(By.css("[data-testid='connections-section']")), 10000,
    "connections section missing");
  assert.equal(await driver.executeScript(
    "return document.querySelectorAll(\"[role='dialog'] select\").length"), 0,
  "the settings dialog must contain no native select");

  // Standard Select inside the dialog portals outside it and is bounded.
  const kindTrigger = comboboxByLabel("Kind");
  await waitForSelectedLabel(driver, kindTrigger, "OpenRouter", "initial connection kind");
  await clickVisible(driver, kindTrigger, 10000, "Kind trigger missing");
  await driver.wait(async () => (await visibleListboxes(driver)).length > 0, 10000,
    "Kind select did not open");
  const kindMenu = await inspectOpenSelect(driver);
  assertWithinViewport(kindMenu.rect, kindMenu.viewport, "Kind select");
  assert.equal(kindMenu.insideDialog, false, "Kind options must be portaled outside the dialog");
  assert.equal(kindMenu.insideConnections, false, "Kind options must be portaled outside the connections section");
  assert.deepEqual(kindMenu.texts, ["OpenRouter", "OpenCode Go", "OpenAI-compatible server", "Offline deterministic (no network)"],
    `Kind options changed: ${JSON.stringify(kindMenu.texts)}`);
  await clickOptionByText(driver, KIND_LABEL.open_ai_compatible);
  await waitForSelectedLabel(driver, kindTrigger, KIND_LABEL.open_ai_compatible, "Kind did not change");

  await clickVisible(driver, By.css("[data-testid='advanced-settings'] > summary"), 10000,
    "advanced settings summary missing");
  await driver.wait(async () => driver.executeScript(
    "return document.querySelector(\"[data-testid='advanced-settings']\")?.open === true"),
  5000, "advanced settings did not open");
  const endpointInput = By.css("input[aria-label='Endpoint']");
  const endpoint = `http://127.0.0.1:${stubPort}/v1`;
  const [endpointElement] = await visibleElements(driver, endpointInput);
  assert.ok(endpointElement, "endpoint input missing");
  await endpointElement.sendKeys(endpoint);

  // Standard Select keyboard operation: focus, open with arrow, jump to last, commit.
  const reasoningTrigger = comboboxByLabel("Reasoning effort");
  const [reasoningElement] = await visibleElements(driver, reasoningTrigger);
  assert.ok(reasoningElement, "Reasoning effort trigger missing");
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'}); arguments[0].focus();", reasoningElement);
  await driver.actions().sendKeys(Key.ARROW_DOWN).perform();
  await driver.wait(async () => (await visibleListboxes(driver)).length > 0, 5000,
    "keyboard did not open the Reasoning effort select");
  const keyboardMenu = await inspectOpenSelect(driver);
  assertWithinViewport(keyboardMenu.rect, keyboardMenu.viewport, "Reasoning effort select");
  assert.equal(keyboardMenu.insideDialog, false, "Reasoning effort options must be portaled outside the dialog");
  await driver.actions().sendKeys(Key.END).perform();
  await driver.actions().sendKeys(Key.ENTER).perform();
  await waitForSelectedLabel(driver, reasoningTrigger, "High", "keyboard selection did not choose High");
  console.log("PASS 3: standard Select portal bounds and keyboard selection work inside the dialog");

  // Load discovered models and inspect the searchable Combobox.
  await clickVisible(driver, By.xpath("//button[normalize-space()='Load available models']"),
    10000, "Load available models button missing");
  const modelTrigger = comboboxByLabel("Available models");
  await driver.wait(until.elementLocated(modelTrigger), 15000, "discovered model Combobox did not appear");
  await openCombobox(driver, modelTrigger, "model Combobox did not open", 10000);
  const modelMenu = await inspectOpenCombobox(driver);
  assert.ok(modelMenu, "model Combobox popover missing");
  assertWithinViewport(modelMenu.rect, modelMenu.viewport, "model Combobox");
  assert.equal(modelMenu.insideDialog, false, "model Combobox popover must be portaled outside the dialog");
  assert.equal(modelMenu.insideConnections, false,
    "model Combobox popover must be portaled outside the connections section");
  assert.equal(modelMenu.optionCount, 62, `expected 62 discovered models, saw ${modelMenu.optionCount}`);
  assert.equal(modelMenu.lastValue, "acme/needle-omega", "last discovered model missing");
  assert.match(modelMenu.lastText, /acme\/needle-omega/);
  assert.match(modelMenu.lastText, /1[,.\s]?000[,.\s]?000 tokens/,
    `model option must show its token window: ${modelMenu.lastText}`);
  assert.ok(modelMenu.scrollHeight > modelMenu.clientHeight,
    `model list should scroll internally (${modelMenu.scrollHeight} <= ${modelMenu.clientHeight})`);
  const modelReach = await driver.executeScript(`
    const input = document.querySelector("input[cmdk-input]");
    const content = input.closest("[data-radix-popper-content-wrapper]")?.firstElementChild
      ?? input.closest(".z-50") ?? input.parentElement.parentElement;
    const list = content.querySelector("[cmdk-list]")
      ?? content.querySelector("[role='listbox']")
      ?? [...content.querySelectorAll("*")].find(element => element.scrollHeight > element.clientHeight)
      ?? content;
    const options = [...content.querySelectorAll("[cmdk-item]")];
    const last = options[options.length - 1];
    last.scrollIntoView({ block: "nearest" });
    const itemRect = last.getBoundingClientRect();
    const listRect = list.getBoundingClientRect();
    return {
      value: last.getAttribute("data-value"),
      reachable: itemRect.top >= Math.max(0, listRect.top) - 1
        && itemRect.bottom <= Math.min(window.innerHeight, listRect.bottom) + 1,
    };
  `);
  assert.equal(modelReach.value, "acme/needle-omega");
  assert.equal(modelReach.reachable, true, `last model option was not reachable: ${JSON.stringify(modelReach)}`);
  await clickComboboxValue(driver, "acme/needle-omega");
  await waitForSelectedLabel(driver, modelTrigger, "acme/needle-omega", "model Combobox did not commit omega");
  assert.equal(await inputValue(driver, By.css("input[aria-label='Model']")), "acme/needle-omega",
    "choosing a discovered model must fill the Model input");
  assert.equal(await inputValue(driver, By.css("input[aria-label='Context window (tokens)']")), "1000000",
    "choosing a discovered model must fill the context window");

  // Filter in one control, empty state, reopen clears the query.
  await openCombobox(driver, modelTrigger, "model Combobox did not reopen", 10000);
  await setComboboxQuery(driver, "needle", "model filter");
  await waitFor(async () => (await comboboxOptionValues(driver)).length === 2,
    5000, "filter did not narrow the models to the two needle entries");
  assert.deepEqual((await comboboxOptionValues(driver)).sort(), ["acme/needle-beta", "acme/needle-omega"]);
  await setComboboxQuery(driver, "zzzz-no-model", "model filter");
  await waitFor(async () => (await comboboxOptionValues(driver)).length === 0,
    5000, "empty filter should show no model options");
  assert.equal(normalizedText(await (await driver.findElement(
    By.xpath("//*[normalize-space()='No models match this filter']"))).getText()),
  "No models match this filter",
  "empty model filter must show its empty message");
  await driver.actions().sendKeys(Key.ESCAPE).perform();
  await waitFor(async () => await driver.executeScript(
    "const input = document.querySelector('input[cmdk-input]'); return !input;"),
  5000, "Escape did not close the model Combobox");
  await openCombobox(driver, modelTrigger, "model Combobox did not reopen after Escape", 10000);
  const reopenedQuery = await (await comboboxQueryInput(driver, "model search input missing")).getAttribute("value");
  assert.equal(normalizedText(reopenedQuery), "", "reopening the Combobox must clear the previous filter");
  assert.equal((await comboboxOptionValues(driver)).length, 62,
    "reopening without a filter must show all discovered models");

  // Filter and pointer-select another model; the context window follows it.
  await openCombobox(driver, modelTrigger, "model Combobox did not reopen for pointer selection", 10000);
  await setComboboxQuery(driver, "model-42", "model filter");
  await waitFor(async () => (await comboboxOptionValues(driver)).includes("lab-42/model-42"),
    5000, "filter did not expose lab-42/model-42");
  await clickComboboxValue(driver, "lab-42/model-42");
  await waitForSelectedLabel(driver, modelTrigger, "lab-42/model-42", "filtered pointer selection failed");
  assert.equal(await inputValue(driver, By.css("input[aria-label='Model']")), "lab-42/model-42");
  assert.equal(await inputValue(driver, By.css("input[aria-label='Context window (tokens)']")), "47104",
    "the context window should follow the second chosen model (4096 + 42*1024)");

  // Filter to one distinctive model and select it with the keyboard (ArrowDown + Enter).
  await openCombobox(driver, modelTrigger, "model Combobox did not reopen for keyboard selection", 10000);
  await setComboboxQuery(driver, "omega", "model filter");
  await waitFor(async () => {
    const values = await comboboxOptionValues(driver);
    return values.length === 1 && values[0] === "acme/needle-omega";
  }, 5000, "filter did not narrow to acme/needle-omega");
  await driver.actions().sendKeys(Key.ARROW_DOWN).perform();
  await driver.actions().sendKeys(Key.ENTER).perform();
  await waitForSelectedLabel(driver, modelTrigger, "acme/needle-omega", "keyboard filter selection failed");
  assert.equal(await inputValue(driver, By.css("input[aria-label='Model']")), "acme/needle-omega");
  assert.equal(await inputValue(driver, By.css("input[aria-label='Context window (tokens)']")), "1000000");
  const [nameInput] = await visibleElements(driver, By.css("input[aria-label='Name']"));
  assert.ok(nameInput, "connection name input missing");
  await nameInput.sendKeys("Discovery lab");
  await clickVisible(driver, By.xpath("//button[normalize-space()='Save connection']"),
    10000, "Save connection button missing");
  await waitFor(() => {
    if (!existsSync(connectionsFile)) return false;
    const settings = JSON.parse(readFileSync(connectionsFile, "utf8"));
    const saved = settings.connections.find(connection => connection.name === "Discovery lab");
    return saved && saved.kind === "open_ai_compatible" && saved.model === "acme/needle-omega"
      && saved.context_window === 1000000 && saved.reasoning_effort === "high"
      && saved.base_url === endpoint;
  }, 15000, "the discovered-model connection was not persisted with its model/window/settings");
  const savedConnection = JSON.parse(readFileSync(connectionsFile, "utf8"))
    .connections.find(connection => connection.name === "Discovery lab");
  console.log("PASS 4: model Combobox filters, selects by pointer and keyboard, fills model/window and saves");

  // Role select uses the standard Select; empty-value option is distinct.
  const translatorTrigger = comboboxByLabel("Translator");
  await chooseSelectOption(driver, translatorTrigger, "Discovery lab", "translator role select missing");
  await waitFor(() => JSON.parse(readFileSync(connectionsFile, "utf8")).roles.translator === savedConnection.id,
    10000, "translator role was not recorded");
  await waitForSelectedLabel(driver, translatorTrigger, "Discovery lab", "translator role label");
  await chooseSelectOption(driver, translatorTrigger, "Not assigned", "translator role select missing");
  await waitFor(() => JSON.parse(readFileSync(connectionsFile, "utf8")).roles.translator === null,
    10000, "clearing the translator role was not recorded");
  await waitForSelectedLabel(driver, translatorTrigger, "Not assigned", "translator role cleared label");
  await chooseSelectOption(driver, translatorTrigger, "Discovery lab", "translator role select missing");
  await waitFor(() => JSON.parse(readFileSync(connectionsFile, "utf8")).roles.translator === savedConnection.id,
    10000, "translator role reassignment was not recorded");

  // Appearance selects share the same control inside the dialog.
  await clickVisible(driver, By.xpath("//button[@role='tab' and normalize-space()='Appearance']"),
    10000, "Appearance tab missing");
  const sizeTrigger = comboboxByLabel("Text size");
  const themeTrigger = comboboxByLabel("Editor theme");
  await driver.wait(until.elementLocated(sizeTrigger), 10000, "Text size select missing");
  await chooseSelectOption(driver, sizeTrigger, "18 px", "Text size select missing");
  await chooseSelectOption(driver, themeTrigger, "Old Book", "Editor theme select missing");
  await waitForSelectedLabel(driver, sizeTrigger, "18 px", "Text size select did not commit");
  await waitForSelectedLabel(driver, themeTrigger, "Old Book", "Editor theme did not commit");
  const appearance = await driver.executeScript(`
    return {
      nativeSelects: document.querySelectorAll("[role='dialog'] select").length,
      fontSize: localStorage.getItem("iriebook.manuscript-font-size"),
      theme: localStorage.getItem("iriebook.manuscript-theme"),
    };
  `);
  assert.equal(appearance.nativeSelects, 0, "appearance settings must render no native select");
  assert.equal(appearance.fontSize, "18", "Text size preference was not stored");
  assert.equal(appearance.theme, "old-book", "Editor theme preference was not stored");
  console.log("PASS 5: role empty-value option and dialog appearance selects persist correctly");
  console.log(`PASS: native select controls acceptance; fixtures retained at ${scratch}`);
} finally {
  await stopApp(app);
  await stopApp(phase2);
  try { if (vite) vite.kill("SIGTERM"); } catch { /* gone */ }
  for (const child of owned.reverse()) {
    try { child.kill("SIGTERM"); } catch { /* gone */ }
  }
}
