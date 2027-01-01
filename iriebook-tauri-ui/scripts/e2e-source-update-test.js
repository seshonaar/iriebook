#!/usr/bin/env node
// Native M5.8 source-freshness and narrow-update journey (scoped handoff scope).
//
// SCOPE. Slice evidence at the revision it runs on; not the M5.10 matrix and not a seal.
//
// The model endpoint is substituted with a local OpenAI-compatible stub because the runner needs
// an `{"edits":[...]}` answer and the shipped deterministic provider echoes the prompt. Prompt
// assembly, the operation spine, lease ownership, cancellation, resume, acknowledgement, proposal
// publication and retirement all run unmodified. See fake-source-update-api.js.
//
// Asserts:
// 1. After a source edit, Refresh and explicit adoption, the projection is truthful: the changed
//    chapter is stale with its unresolved change rows, an untouched chapter is current and offers
//    no update, and the deleted chapter is retained but published.
// 2. Planning persists exactly one planned attempt; starting schedules it and progress is visible;
//    stopping settles it; a clean reopen keeps the operation but does not run it; resume reuses the
//    same operation (no second record) and reaches completion after an unknown batch is acknowledged.
// 3. A retained chapter can be retired: it leaves publication and its wording/history survive; restore
//    brings it back with the same working snapshot and acceptance.
// 4. While an unresolved Refresh review is open, retirement is unavailable and publication is unchanged.
//    Pending-wording refusal is pinned headlessly (translation_source_update.rs); it is not asserted
//    here because the editor autosaves too fast to observe the pending window reliably.
//
// NOT covered here, stated rather than implied: in-place coverage reload after adoption (a separate
// product finding; this journey reads coverage on a fresh mount), model wording quality, and M5.9
// proposal review/apply.

import assert from "node:assert/strict";
import { createWriteStream, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, Key, until } from "selenium-webdriver";
import { closeSettings, openConnections as openSettingsConnections } from "./e2e-translation-settings.js";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition } from "./e2e-translation-creation.js";
import { openManuscript, openTool, refreshExternalChanges } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), "Native source-update E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH.");

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-source-update-e2e-"));
const library = path.join(scratch, "library");
const originalDir = path.join(library, "original");
const original = path.join(originalDir, "novel.md");
mkdirSync(originalDir, { recursive: true });
writeFileSync(path.join(originalDir, "metadata.yaml"), "title: Source update title\nauthor: Test Author\nlanguage: ro\n");

const editionDir = path.join(originalDir, "translations", "en");
const editionBookPath = path.join(editionDir, "manuscript.md");
const stateDir = path.join(editionDir, ".iriebook", "translation");
const chaptersJson = path.join(stateDir, "chapters.json");
const operationsDir = path.join(editionDir, ".iriebook", "local", "translation", "operations");
const proposalsDir = path.join(stateDir, "source-updates");
const connectionsFile = path.join(scratch, "data", "iriebook", "connections", "connections.json");

const port = Number(process.env.SOURCE_UPDATE_DRIVER_PORT || 9861);
const stubPort = Number(process.env.SOURCE_UPDATE_STUB_PORT || 9799);
const env = { ...process.env, IRIEBOOK_WORKSPACE: library, TMPDIR: scratch,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };

// ---- Fixture prose --------------------------------------------------------
// Seven changed paragraphs separated by untouched paragraphs: the paragraph diff must report seven
// changes and the planner must need more than one batch at this budget, so stop/resume has a planned
// tail to reuse.
const CHANGED = [
  ["The harbour master counted the lanterns twice before dawn and still distrusted the total. He walked the pier again, lantern by lantern, until the gulls began to complain.",
   "The harbour master counted the lanterns three times before dawn and still distrusted the total. He walked the pier again, lamp by lamp, until the gulls began to complain."],
  ["Mara waited by the warehouse door with the ledger under her coat. She had learned not to trust a count made in the dark, and the rain had not helped.",
   "Mara waited by the customs door with the ledger under her arm. She had learned not to trust a count made in the dark, and the rain had not helped her mood."],
  ["The ferry was late, as it always was when the tide ran high. Sailors said the captain kept his own clock, and nobody had ever asked to see it.",
   "The ferry was very late, as it always was when the tide ran fast. Sailors said the captain kept his own clock, and nobody had ever dared ask to see it."],
  ["By noon the market smelled of salt and frying oil. A boy sold oranges from a cart with one crooked wheel that squeaked in time with the gulls.",
   "By midday the market smelled of tar and frying oil. A boy sold oranges from a barrow with one crooked wheel that squeaked in time with the gulls."],
  ["The customs clerk wrote every name in a hand so small it looked like rain on glass. He never looked up, not once, not even for the harbour master.",
   "The customs clerk wrote every name in a hand so cramped it looked like rain on glass. He never looked up, not once, not even for the harbour master himself."],
  ["At the end of the pier a woman mended nets and pretended not to listen. Her fingers moved faster whenever the talk turned to the missing boat.",
   "At the end of the pier a woman mended sails and pretended not to listen. Her fingers moved faster whenever the talk turned to the missing boat."],
  ["When the bell rang, everyone stopped. The harbour master looked at the water, then at his list, and crossed out a name he had written twice.",
   "When the bell rang, everyone stood still. The harbour master looked at the water, then at his list, and crossed out a name he had written twice already."],
];
const UNCHANGED = [
  "The clock above the door was wrong, and everyone preferred it.",
  "Nobody mentioned the missing boat.",
  "The ledger stayed closed until sunset.",
  "A gull took the bread and left the crust.",
  "The tide turned without asking anyone.",
  "Two lanterns went out, and nobody relit them.",
  "By evening the pier was empty again.",
];

function sourceOne(version) { return CHANGED.map(pair => pair[version]).flatMap((text, index) => index < UNCHANGED.length ? [text, UNCHANGED[index]] : [text]).join("\n\n"); }
// The fixture translation mirrors the old source paragraph for paragraph. Wording quality is not
// asserted anywhere in this journey; the working text exists so the model has an exact target to
// quote and the proposal has a baseline to address.
const workingOne = sourceOne(0);
const initialSource = `## One\n${sourceOne(0)}\n\n## Two\nBeta source paragraph.\n\n## Three\nGamma source paragraph.\n`;
const revisedSource = `## One\n${sourceOne(1)}\n\n## Three\nGamma source paragraph.\n`;
writeFileSync(original, initialSource);

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}
async function ready(url, child) {
  for (let i = 0; i < 200; i++) {
    if (child.exitCode !== null) throw new Error(`Test process exited: ${child.exitCode}`);
    try { if ((await fetch(url)).ok) return; } catch { /* Still starting. */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw new Error(`Test service did not start: ${url}`);
}

// ---- Locators -------------------------------------------------------------
const workspaceSection = By.css("section[aria-label='Bilingual editorial workspace']");
const panel = By.css("[data-testid='source-update-section']");
const counts = By.css("[data-testid='source-coverage-counts'] dd");
const adoption = By.css("section[data-testid='editor-source-adoption']");
const planSummary = By.css("[data-testid='source-plan-summary']");
const statusFact = By.css("[data-testid='source-update-status']");
const progressFact = By.css("[data-testid='source-update-progress']");
const attemptFact = By.css("[data-testid='source-update-attempt']");
const outcomeFact = By.css("[data-testid='source-update-outcome']");
const savedFact = By.css("[data-testid='editor-saved']");
const acceptedFact = By.css("[data-testid='editor-accepted']");
const retiredFact = By.css("[data-testid='editor-retired']");
const nameInput = By.xpath("//input[@aria-label='Name']");
const kindSelect = By.xpath("//select[@aria-label='Kind']");
const modelInput = By.xpath("//input[@aria-label='Model']");
const endpointInput = By.xpath("//input[@aria-label='Endpoint']");
const contextWindowInput = By.xpath("//input[@aria-label='Context window (tokens)']");
const saveConnection = By.xpath("//button[normalize-space()='Save connection']");
const translatorRole = By.xpath("//select[@aria-label='Translator']");
const button = text => By.xpath(`//button[normalize-space()='${text}']`);
const chapterButton = text => By.xpath(`//nav[@aria-label='Chapters in publication order']//button[@aria-label='${text}']`);
const coverageRow = id => By.css(`[data-testid='source-coverage-${id}']`);
const retireControl = id => By.css(`[data-testid='source-retire-${id}']`);
const restoreControl = id => By.css(`[data-testid='source-restore-${id}']`);

let driver;
async function locate(locator, timeout = 20000, message) {
  return driver.wait(until.elementLocated(locator), timeout, message ?? `Element not found: ${locator}`);
}
async function press(locator, timeout = 20000, message) {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      await settleToasts();
      const element = await locate(locator, Math.max(1000, deadline - Date.now()), message);
      await driver.executeScript("arguments[0].scrollIntoView({block:'center'})", element);
      await driver.wait(until.elementIsVisible(element), 5000, `control never became visible: ${message}`);
      await driver.wait(until.elementIsEnabled(element), 30000, `control never became enabled: ${message}`);
      await element.click();
      return element;
    } catch (error) {
      lastError = error;
      const name = String(error.name);
      if (name.includes("ElementClickIntercepted") || name.includes("ElementNotInteractable")) {
        try {
          await settleToasts();
          const element = await locate(locator, 2000, message);
          await driver.executeScript("arguments[0].scrollIntoView({block:'center'}); arguments[0].click();", element);
          return element;
        } catch (fallbackError) {
          lastError = fallbackError;
        }
      }
      if (!name.includes("StaleElementReference") && !name.includes("ElementClickIntercepted")
        && !name.includes("ElementNotInteractable") && name !== "TimeoutError") throw error;
      await new Promise(resolve => setTimeout(resolve, 150));
    }
  }
  throw lastError ?? new Error(message ?? `Element not found: ${locator}`);
}
async function text(locator) {
  const elements = await driver.findElements(locator);
  return elements.length ? (await elements[0].getText()).trim() : null;
}
async function settleToasts() {
  for (let i = 0; i < 100; i++) {
    if ((await driver.findElements(By.css("li[data-sonner-toast]"))).length === 0) return;
    await new Promise(resolve => setTimeout(resolve, 100));
  }
}
async function setSelectValue(locator, value, message) {
  const element = await locate(locator, 10000, message);
  await driver.executeScript(
    "const s=arguments[0]; s.value=arguments[1];"
    + "s.dispatchEvent(new Event('input',{bubbles:true}));"
    + "s.dispatchEvent(new Event('change',{bubbles:true}));", element, value);
  await driver.wait(async () => (await element.getAttribute("value")) === value, 5000, `${message} never took ${value}`);
}
async function openTranslations() {
  await settleToasts();
  const active = await driver.executeScript("return document.querySelector(\"[role='tab'][aria-selected='true']\")?.textContent;");
  if (active !== "Translations") await press(By.xpath("//button[@role='tab' and normalize-space()='Translations']"));
  await driver.wait(async () => driver.executeScript(
    "const sections = document.querySelectorAll(\"section[aria-label='Bilingual editorial workspace']\"); return [...sections].some(s => !!s.offsetParent);"),
    30000, "editorial workspace never became visible");
}
async function openEditionRow() {
  await settleToasts();
  const result = await driver.executeScript(
    "const rows=[...document.querySelectorAll('li[data-book-path]')];"
    + "const row=rows.find(r=>r.getAttribute('data-book-path')===arguments[0]);"
    + "if(!row) return rows.map(r=>r.getAttribute('data-book-path'));"
    + "const target=row.querySelector('.font-medium');"
    + "if(!target) return 'no-target';"
    + "target.click(); return 'clicked';", editionBookPath);
  if (result !== "clicked") throw new Error(`edition row unavailable: ${JSON.stringify(result)}`);
}
async function openEditor() {
  await settleToasts();
  await press(By.xpath("//button[@role='tab' and normalize-space()='Books']"));
  await openEditionRow();
  await openTranslations();
  await press(chapterButton("One"));
  await openTool(driver, "Source freshness");
  await locate(panel, 30000, "source freshness panel missing");
}
async function typeChapter(heading, body) {
  await press(chapterButton(heading));
  const contents = await driver.findElements(By.css(".cm-content[aria-label='Translation Markdown']"));
  let content = null;
  for (const item of contents) { try { if (await item.isDisplayed()) { content = item; break; } } catch { /* re-render */ } }
  assert.ok(content, `translation editor for ${heading} never became visible`);
  await content.click();
  await driver.actions().sendKeys(body).perform();
  await driver.wait(async () => (await text(savedFact)) === "Saved", 30000, `autosave never settled for ${heading}`);
}
async function acceptChapter() {
  await press(button("Accept chapter"));
  await driver.wait(async () => (await text(acceptedFact)) === "Accepted", 30000, "acceptance never settled");
}
async function appendToChapter(heading, suffix) {
  await openManuscript(driver);
  await press(chapterButton(heading));
  let content = null;
  for (const item of await driver.findElements(By.css(".cm-content[aria-label='Translation Markdown']"))) {
    try {
      const visible = await driver.executeScript(
        "const r=arguments[0].getBoundingClientRect(); return r.width > 0 && r.height > 0;", item);
      if (visible) { content = item; break; }
    } catch { /* re-render */ }
  }
  assert.ok(content, `translation editor for ${heading} never became visible`);
  await content.click();
  await driver.actions().keyDown(Key.CONTROL).sendKeys(Key.END).keyUp(Key.CONTROL).sendKeys(suffix).perform();
  await driver.wait(async () => (await text(savedFact)) === "Saved", 30000,
    `autosave never settled after editing ${heading}`);
}
async function coverage() {
  const rows = await driver.findElements(By.css("[data-testid^='source-coverage-']"));
  const chapters = [];
  for (const row of rows) {
    chapters.push({
      testid: await row.getAttribute("data-testid"),
      status: await row.getAttribute("data-status"),
      retained: await row.getAttribute("data-retained"),
      retired: await row.getAttribute("data-retired"),
      text: (await row.getText()).replace(/\s+/g, " ").trim(),
    });
  }
  return { counts: await Promise.all((await driver.findElements(counts)).map(item => item.getText())), chapters };
}
async function attribute(locator, name) {
  const elements = await driver.findElements(locator);
  return elements.length ? elements[0].getAttribute(name) : null;
}
async function waitAttribute(locator, name, value, timeout, message) {
  let last = null;
  try {
    await driver.wait(async () => { last = await attribute(locator, name); return last === value; }, timeout);
  } catch {
    throw new Error(`${message} (last ${name}=${last}; rows=${JSON.stringify(await coverage())})`);
  }
}
const state = () => JSON.parse(readFileSync(chaptersJson, "utf8"));
const chapterIds = () => state().chapters.map(chapter => chapter.id);
const snapshot = hash => {
  for (const dir of [path.join(stateDir, "snapshots"), path.join(editionDir, ".iriebook", "local", "translation", "snapshots")]) {
    const file = path.join(dir, `${hash}.md`);
    if (existsSync(file)) return readFileSync(file, "utf8");
  }
  throw new Error(`snapshot missing: ${hash}`);
};
function operations() {
  if (!existsSync(operationsDir)) return [];
  return readdirSync(operationsDir, { withFileTypes: true }).filter(entry => entry.isDirectory())
    .map(entry => {
      const file = path.join(operationsDir, entry.name, "operation.json");
      return existsSync(file) ? { id: entry.name, record: JSON.parse(readFileSync(file, "utf8")) } : null;
    }).filter(Boolean);
}
const operationStatus = () => {
  const all = operations();
  return all.length === 1 ? all[0].record.status : all.map(item => item.record.status);
};
async function waitStatus(expected, timeout = 30000) {
  await driver.wait(async () => (await text(statusFact)) === expected, timeout,
    `update status never became ${expected} (last: ${await text(statusFact)})`);
}
async function summaryValues() {
  const dl = await locate(planSummary);
  const labels = await dl.findElements(By.css("dt"));
  const values = await dl.findElements(By.css("dd"));
  const out = {};
  for (let i = 0; i < labels.length; i++) out[(await labels[i].getText()).trim()] = Number((await values[i].getText()).trim());
  return out;
}
async function adoptSections(values) {
  await refreshExternalChanges(press);
  await locate(adoption, 25000, "source adoption region did not appear");
  await press(button("Preview refreshed source structure"));
  for (let index = 0; index < values.length; index++) {
    await locate(By.css(`[data-testid='editor-source-assignment-${index}']`), 20000, `assignment ${index} missing`);
  }
  // A native <select> popup is unreliable under WebKitWebDriver; drive the change event and verify.
  for (let index = 0; index < values.length; index++) {
    await setSelectValue(By.css(`[data-testid='editor-source-assignment-${index}']`), values[index], `assignment ${index}`);
  }
  await press(button("Preview publication order"));
  await locate(By.css("[data-testid='editor-source-publication-order']"), 20000, "publication order plan did not appear");
  await (await locate(By.xpath("//label[normalize-space()='I confirm both the active and retained publication order']//input[@type='checkbox']"))).click();
  await press(button("Adopt explicitly assigned source structure"));
  await driver.wait(async () => (await driver.findElements(adoption)).length === 0, 25000, "adoption region did not close");
}
async function bootSession(label) {
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(port), "--native-port", String(port + 1)]);
  await ready(`http://127.0.0.1:${port}/status`, server);
  const session = await new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({ browserName: "wry", "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
  session.__label = label;
  return session;
}
async function restart(label) {
  try { await driver.quit(); } catch { /* the session may already be gone */ }
  driver = await bootSession(label);
}
async function addStubConnection() {
  await openSettingsConnections(driver, press, locate);
  await (await locate(nameInput, 15000, "connection name input missing")).sendKeys("Stub updater");
  await setSelectValue(kindSelect, "open_ai_compatible", "connection kind select missing");
  await (await locate(modelInput, 15000, "connection model input missing")).sendKeys("stub-updater");
  const advanced = await locate(By.css("[data-testid='advanced-settings']"), 10000, "advanced settings missing");
  if ((await driver.executeScript("return arguments[0].open", advanced)) !== true) await press(By.css("[data-testid='advanced-settings'] > summary"));
  await (await locate(endpointInput, 15000, "endpoint input missing")).sendKeys(`http://127.0.0.1:${stubPort}/v1`);
  await (await locate(contextWindowInput, 15000, "context window input missing")).sendKeys("8192");
  await settleToasts();
  await press(saveConnection, 15000, "save connection missing");
  await driver.wait(async () => (await driver.findElements(By.xpath("//strong[normalize-space()='Stub updater']"))).length === 1,
    20000, "saved connection never appeared");
  await driver.wait(() => {
    if (!existsSync(connectionsFile)) return false;
    const settings = JSON.parse(readFileSync(connectionsFile, "utf8"));
    return settings.connections.some(item => item.name === "Stub updater" && item.kind === "open_ai_compatible");
  }, 15000, "the stub connection was not persisted");
  const settings = JSON.parse(readFileSync(connectionsFile, "utf8"));
  const connection = settings.connections.find(item => item.name === "Stub updater");
  await setSelectValue(translatorRole, connection.id, "translator role select missing");
  await driver.wait(() => JSON.parse(readFileSync(connectionsFile, "utf8")).roles.translator === connection.id,
    15000, "the backend never recorded the translator role");
  await closeSettings(driver, press);
  return connection.id;
}

try {
  for (const candidate of [1420, port, stubPort]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
  for (let i = 0; i < 100; i++) { try { if ((await fetch("http://127.0.0.1:1420")).ok) break; } catch { /* starting */ } await new Promise(resolve => setTimeout(resolve, 100)); }

  const stub = start(process.execPath, [path.join(ui, "scripts/fake-source-update-api.js")],
    { env: { ...env, SOURCE_UPDATE_STUB_PORT: String(stubPort) }, stdio: ["ignore", "ignore", "pipe"] });
  stub.stderr.pipe(createWriteStream(path.join(scratch, "stub.log"), { flags: "a" }));
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`http://127.0.0.1:${stubPort}/v1/models`)).ok) break; } catch { /* starting */ } await new Promise(resolve => setTimeout(resolve, 100)); }

  driver = await bootSession("setup");
  await createTranslationEdition(driver, { name: "Source update", folder: "en", returnToBooks: false });
  await openTranslations();

  const ids = chapterIds();
  assert.equal(ids.length, 3, "the edition must start with three chapters");
  const [one, two, three] = ids;
  await typeChapter("One", workingOne);
  await acceptChapter();
  await typeChapter("Two", "Beta translation paragraph.");
  await acceptChapter();
  await typeChapter("Three", "Gamma translation paragraph.");
  await acceptChapter();
  const twoWorking = state().chapters.find(chapter => chapter.id === two).working;
  console.log("PASS 1: edition translated and accepted");

  // ---- Source edit + Refresh + explicit adoption ---------------------------
  writeFileSync(original, revisedSource);
  await adoptSections([one, three]);
  console.log("PASS 2: source edit, Refresh and explicit adoption completed");
  await openTool(driver, "Source freshness");

  // ---- Scenario 1: truthful projection, read in place ---------------------
  // The panel reloads coverage when the editor revision settles, so no restart is needed.
  await driver.wait(async () => (await coverage()).counts[1] === "1", 30000,
    "coverage never reloaded in place after adoption");
  const projection = await coverage();
  assert.deepEqual(projection.counts, ["2", "1", "0", "1", "1", "0"],
    `coverage counts wrong: ${JSON.stringify(projection.counts)}`);
  const oneRow = projection.chapters.find(row => row.testid === `source-coverage-${one}`);
  const threeRow = projection.chapters.find(row => row.testid === `source-coverage-${three}`);
  const twoRow = projection.chapters.find(row => row.testid === `source-coverage-${two}`);
  assert.equal(oneRow.status, "stale", "the changed chapter must be stale");
  assert.match(oneRow.text, /7 unresolved changes/, `expected seven unresolved changes, saw: ${oneRow.text}`);
  assert.equal(threeRow.status, "current", "the untouched chapter must stay current");
  assert.ok(!/Plan update/.test(threeRow.text), "a current chapter must not offer an update");
  assert.equal(twoRow.retained, "true", "the deleted chapter must stay retained");
  assert.equal(twoRow.retired, "false", "the deleted chapter is published until retired");
  const changeRows = await driver.findElements(By.css("li[data-testid^='source-change-']"));
  assert.equal(changeRows.length, 7, "the affected detail must list every unresolved change");
  for (const row of changeRows) {
    assert.equal(await row.getAttribute("data-kind"), "replace", "every fixture change is a replacement");
    assert.equal(await row.getAttribute("data-resolved"), "false", "no change may start resolved");
  }
  console.log("PASS 3: stale chapter lists its changes; current chapter offers no update; retained chapter stays published");

  // ---- Scenario 2: plan, start, stop, reopen, acknowledge, resume ---------
  await addStubConnection();
  await press(By.xpath("//button[@aria-label='Plan update for One']"));
  await locate(planSummary, 30000, "plan summary missing");
  const summary = await summaryValues();
  assert.equal(summary.Changes, 7, `plan must cover seven changes, saw ${JSON.stringify(summary)}`);
  assert.ok(summary.Batches >= 2, `this fixture must span at least two batches, saw ${summary.Batches}`);
  await waitStatus("Planned");
  let records = operations();
  assert.equal(records.length, 1, "planning must persist exactly one operation");
  const operationId = records[0].id;
  assert.equal(records[0].record.status, "planned", "the persisted attempt must be planned");
  assert.equal(records[0].record.chapter, one, "the planned attempt must name the affected chapter");
  console.log(`PASS 4: one planned attempt persisted (${summary.Batches} batches); nothing dispatched yet`);

  await press(By.xpath("//button[@aria-label='Start update']"));
  await waitStatus("Updating", 20000);
  const progress = await text(progressFact);
  assert.match(progress, /^\d+ of \d+ batches completed$/, `progress was not visible: ${progress}`);
  await driver.wait(() => operationStatus() === "running", 15000, "the durable operation never became running");
  await driver.wait(() => /"dispatched"/.test(readFileSync(path.join(operationsDir, operationId, "operation.json"), "utf8")),
    15000, "no batch was dispatched");
  console.log(`PASS 5: start scheduled the attempt and progress is visible (${progress})`);

  await press(By.xpath("//button[@aria-label='Stop update']"));
  await waitStatus("Incomplete", 30000);
  await driver.wait(() => operationStatus() === "incomplete", 20000, "stopping never settled the durable operation");
  await new Promise(resolve => setTimeout(resolve, 1500));
  assert.equal(await text(statusFact), "Incomplete", "a settled operation must not look running");
  console.log("PASS 6: stop settled the attempt as incomplete");

  await restart("after-stop");
  await openEditor();
  assert.equal(await text(statusFact), "Incomplete", "reopening must show the settled attempt, not restart it");
  await new Promise(resolve => setTimeout(resolve, 2000));
  assert.equal(await text(statusFact), "Incomplete", "a clean reopen must not auto-resume the operation");
  assert.equal(await text(attemptFact), "Attempt 1", "reopening must keep the same attempt");
  records = operations();
  assert.equal(records.length, 1, "reopening must not create a second operation");
  assert.equal(records[0].id, operationId, "reopening must keep the same operation identity");
  console.log("PASS 7: clear reopen preserves coverage and the attempt, without resuming it");

  await press(By.xpath("//button[@aria-label='Resume update']"));
  const acknowledge = By.xpath("//button[normalize-space()='I understand these may have been billed']");
  const resumed = await driver.wait(async () => {
    if ((await driver.findElements(acknowledge)).length) return "acknowledge";
    if ((await text(statusFact)) === "Completed") return "completed";
    return false;
  }, 30000, "the resumed run neither asked for acknowledgement nor completed").catch(() => false);
  if (resumed === "acknowledge") {
    await press(acknowledge);
    await driver.wait(() => {
      const file = path.join(operationsDir, operationId, "operation.json");
      if (!existsSync(file)) return false;
      return (JSON.parse(readFileSync(file, "utf8")).acknowledged_unknown ?? []).length > 0;
    }, 20000, "acknowledgement was not persisted");
    if ((await driver.findElements(By.xpath("//button[@aria-label='Resume update']"))).length) {
      await press(By.xpath("//button[@aria-label='Resume update']"));
    }
  }
  await driver.wait(async () => (await text(statusFact)) === "Completed", 90000,
    `the resumed run never completed (last: ${await text(statusFact)})`);
  await driver.wait(() => operationStatus() === "completed", 30000, "the durable operation never completed");
  records = operations();
  assert.equal(records.length, 1, "resume must reuse the operation, not create a second one");
  assert.equal(records[0].id, operationId, "resume must keep the operation identity");
  assert.ok(existsSync(path.join(proposalsDir, `${operationId}.json`)), "the completed run must publish a proposal");
  const proposal = JSON.parse(readFileSync(path.join(proposalsDir, `${operationId}.json`), "utf8"));
  assert.equal(proposal.edits.length, 7, "the proposal must carry one edit per change");
  console.log("PASS 8: resume reused the same operation and completed it; one proposal published");

  // ---- Scenario 3: retire and restore a retained chapter -----------------
  const canonicalBefore = readFileSync(editionBookPath, "utf8");
  assert.ok(canonicalBefore.includes("Beta translation paragraph."), "retained wording must publish before retirement");
  const twoBefore = state().chapters.find(chapter => chapter.id === two);
  await press(retireControl(two));
  await waitAttribute(coverageRow(two), "data-retired", "true", 20000, "the retained chapter never showed as retired");
  const canonicalRetired = readFileSync(editionBookPath, "utf8");
  assert.ok(!canonicalRetired.includes("Beta translation paragraph."), "retirement must remove the chapter from publication");
  assert.equal(state().chapters.find(chapter => chapter.id === two).retired, true, "retirement must be durable");
  await locate(restoreControl(two), 10000, "restore control missing for a retired chapter");
  await press(restoreControl(two));
  await waitAttribute(coverageRow(two), "data-retired", "false", 20000, "restore never cleared retirement");
  const canonicalRestored = readFileSync(editionBookPath, "utf8");
  assert.ok(canonicalRestored.includes("Beta translation paragraph."), "restore must republish the preserved wording");
  const twoAfter = state().chapters.find(chapter => chapter.id === two);
  assert.equal(twoAfter.working, twoBefore.working, "restore must keep the unchanged working snapshot");
  assert.equal(snapshot(twoAfter.working), "Beta translation paragraph.", "restore must keep the exact wording");
  assert.equal(twoAfter.acceptances.length, twoBefore.acceptances.length, "restore must keep acceptance history");
  assert.ok(!twoAfter.retired, "restore must clear the durable retirement flag");
  console.log("PASS 9: retire removed the retained chapter from publication; restore kept wording and history");

  // ---- Scenario 4: retirement unavailable during an unresolved review ----
  // The retirement transition must persist its checkpoint, so the next Refresh runs in the same
  // open editor without a reopen.
  const publicationBefore = readFileSync(editionBookPath, "utf8");
  // A structural change (a new section) is what opens an unresolved Refresh review; a text-only
  // edit is observed by the ordinary freshness fact instead.
  writeFileSync(original, `${revisedSource}\n## Four\nDelta source paragraph.\n`);
  await refreshExternalChanges(press);
  await locate(adoption, 25000, "source adoption region did not appear for the refusal check");
  const retireDuringReview = await locate(retireControl(two), 10000, "retire control missing during review");
  assert.equal(await retireDuringReview.isEnabled(), false,
    "retirement must be unavailable while an unresolved Refresh review is open");
  assert.equal((await driver.findElements(restoreControl(two))).length, 0, "a published chapter must not offer restore");
  assert.equal(readFileSync(editionBookPath, "utf8"), publicationBefore, "the refused control must not change publication");
  assert.ok(!state().chapters.find(chapter => chapter.id === two).retired, "the refusal must not change the durable flag");
  console.log("PASS 10: retirement is unavailable during an unresolved review and publication is unchanged");

  // ---- Scenario 5: a separator-only delta is stale but not offered --------
  // Adopt the new section, accept the middle chapter while it is not last (so its covered
  // snapshot keeps the separator), then delete the new last section. The neighbour's snapshot
  // now differs only by that separator: the coverage policy may keep it stale, but it must not
  // offer a narrow update over an empty change list.
  await adoptSections([one, three, "new"]);
  const acceptancesBefore = state().chapters.find(chapter => chapter.id === three).acceptances.length;
  await appendToChapter("Three", " ");
  await press(By.xpath("//button[normalize-space()='Accept chapter' or normalize-space()='Accept changes']"));
  await driver.wait(() => state().chapters.find(chapter => chapter.id === three).acceptances.length
    === acceptancesBefore + 1, 20000, "re-acceptance never settled");
  writeFileSync(original, revisedSource);
  await adoptSections([one, three]);
  await openTool(driver, "Source freshness");
  await driver.wait(async () => /0 unresolved changes/.test(
    (await coverage()).chapters.find(row => row.testid === `source-coverage-${three}`)?.text ?? ""),
    30000, "the separator-only chapter never settled to zero unresolved changes");
  const separatorState = await coverage();
  const separatorRow = separatorState.chapters.find(row => row.testid === `source-coverage-${three}`);
  assert.equal(separatorRow.retained, "false", "the untouched chapter must not be retained");
  assert.ok(!/Plan update/.test(separatorRow.text),
    `a chapter without unresolved changes must not offer an update: ${separatorRow.text}`);
  assert.equal(separatorState.counts[3], "1", `only the changed chapter may be affected: ${JSON.stringify(separatorState.counts)}`);
  const planButtons = await driver.findElements(By.xpath("//button[starts-with(@aria-label,'Plan update for')]"));
  assert.equal(planButtons.length, 1, "only the affected chapter may carry a Plan control");
  console.log("PASS 11: a separator-only snapshot delta is not offered as a source update");

  console.log(`PASS: native source-freshness/update journey; fixtures retained at ${scratch}`);
} finally {
  try { if (driver) await driver.quit(); }
  finally { for (const child of owned.reverse()) child.kill("SIGTERM"); }
}
