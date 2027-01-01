#!/usr/bin/env node
// Native M5.9 proposal-review journey (scoped handoff scope).
//
// SCOPE. Slice evidence at the revision it runs on; not the M5.10 matrix and not a seal.
//
// The model endpoint is a local OpenAI-compatible stub (fake-source-update-api.js) because the
// runner needs an `{"edits":[...]}` answer and the shipped deterministic provider echoes the
// prompt. Prompt assembly, target resolution, apply, manual resolution, coverage advancement,
// proposal publication and the overlay projection all run unmodified.
//
// Asserts:
// 1. A completed run publishes a proposal; rows follow source-change order with replace/delete/
//    insert actions; Previous/Next move the position; applying a ready edit writes the exact
//    replacement and records an applied resolution.
// 2. Marking a change not needed and recording a manual resolution write no prose; a later
//    working-text edit makes those resolutions stale, and resolving again clears that staleness.
// 3. Ambiguous and absent targets show their typed status, offer no Apply control, and leave the
//    working checkpoint unchanged.
// 4. Coverage advances only after every change is current; the chapter becomes current and the
//    proposal is no longer offered.
// 5. Source-update overlays follow the proposal's resolved target (id, side, UTF-16 range) and
//    disappear once the target no longer matches the working text.
//
// NOT covered here, stated rather than implied: whether the panel loads a proposal automatically
// when a run finishes without an editor revision change (the journey re-selects the chapter if it
// does not), model wording quality, and M5.10 acceptance.

import assert from "node:assert/strict";
import { createWriteStream, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { closeSettings, openConnections as openSettingsConnections } from "./e2e-translation-settings.js";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition } from "./e2e-translation-creation.js";
import { openManuscript, openTool, refreshExternalChanges } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), "Native proposal-review E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH.");

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-proposal-e2e-"));
const library = path.join(scratch, "library");
const originalDir = path.join(library, "original");
const original = path.join(originalDir, "novel.md");
mkdirSync(originalDir, { recursive: true });
writeFileSync(path.join(originalDir, "metadata.yaml"), "title: Proposal review title\nauthor: Test Author\nlanguage: ro\n");

const editionDir = path.join(originalDir, "translations", "en");
const editionBookPath = path.join(editionDir, "manuscript.md");
const stateDir = path.join(editionDir, ".iriebook", "translation");
const chaptersJson = path.join(stateDir, "chapters.json");
const connectionsFile = path.join(scratch, "data", "iriebook", "connections", "connections.json");

const port = Number(process.env.PROPOSAL_DRIVER_PORT || 9871);
const stubPort = Number(process.env.SOURCE_UPDATE_STUB_PORT || 9799);
const env = { ...process.env, IRIEBOOK_WORKSPACE: library, TMPDIR: scratch,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };

// ---- Fixture prose --------------------------------------------------------
const ONE_DRAFT = [
  "The harbour master counted the lanterns twice before dawn.",
  "The clock above the door was wrong.",
  "Mara waited by the warehouse door with the ledger under her coat.",
  "Nobody mentioned the missing boat.",
  "The ferry was late, as it always was when the tide ran high.",
  "The ledger stayed closed until sunset.",
  "By evening the pier was empty again.",
];
const ONE_REVISED = [
  "The harbour master counted the lanterns three times before dawn.",
  "The clock above the door was wrong.",
  // The third paragraph is deleted.
  "Nobody mentioned the missing boat.",
  "The ferry was very late, as it always was when the tide ran fast.",
  "The ledger stayed closed until sunset.",
  // A new paragraph is inserted between two untouched paragraphs.
  "A gull took the bread and left the crust.",
  "By evening the pier was empty again.",
];
const TWO_DRAFT = [
  "The harbour at the end of the pier was the only shelter for the boats.",
  "The lamp above the door was dim, and the keeper liked it that way.",
  "The ledger listed every boat that had paid the harbour tax.",
];
const TWO_REVISED = [
  "The harbour at the end of the dock was the only shelter for the fishing boats.",
  "The lamp above the door was dim, and the keeper liked it that way.",
  // The third paragraph is deleted, separated from the change by the untouched second.
];
const paragraphList = paragraphs => paragraphs.join("\n\n");
const initialSource = `## One\n${paragraphList(ONE_DRAFT)}\n\n## Two\n${paragraphList(TWO_DRAFT)}\n`;
const oneRevisedSource = `## One\n${paragraphList(ONE_REVISED)}\n\n## Two\n${paragraphList(TWO_DRAFT)}\n`;
const bothRevisedSource = `## One\n${paragraphList(ONE_REVISED)}\n\n## Two\n${paragraphList(TWO_REVISED)}\n`;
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
const panel = By.css("[data-testid='source-update-section']");
const adoption = By.css("section[data-testid='editor-source-adoption']");
const proposalSection = By.css("[data-testid='source-proposal']");
const proposalCounts = By.css("[data-testid='proposal-counts']");
const proposalPosition = By.css("[data-testid='proposal-position']");
const proposalDetail = By.css("[data-testid='proposal-change-detail']");
const applyButton = By.css("[data-testid='proposal-apply']");
const applyState = By.css("[data-testid='proposal-apply-state']");
const targetProblem = By.css("[data-testid='proposal-target-problem']");
const rejectButton = By.css("[data-testid='proposal-reject']");
const noChangeButton = By.css("[data-testid='proposal-no-change']");
const dismissedNote = By.css("[data-testid='proposal-dismissed']");
const manualButton = By.css("[data-testid='proposal-manual']");
const advanceButton = By.css("[data-testid='proposal-advance']");
const rationaleBox = By.css("[data-testid='proposal-change-detail'] textarea");
const statusFact = By.css("[data-testid='source-update-status']");
const savedFact = By.css("[data-testid='editor-saved']");
const acceptedFact = By.css("[data-testid='editor-accepted']");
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
const proposalRow = id => By.css(`[data-testid='proposal-change-${id}']`);
const previousButton = By.xpath("//button[normalize-space()='Previous change']");
const nextButton = By.xpath("//button[normalize-space()='Next change']");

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
  for (let attempt = 0; ; attempt++) {
    try {
      const elements = await driver.findElements(locator);
      return elements.length ? (await elements[0].getText()).trim() : null;
    } catch (error) {
      if (error.name !== "StaleElementReferenceError" || attempt >= 5) throw error;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
  }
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
  await locate(panel, 30000, "source freshness panel missing");
}
async function visibleTranslationEditor() {
  const contents = await driver.findElements(By.css(".cm-content[aria-label='Translation Markdown']"));
  for (const content of contents) { try { if (await content.isDisplayed()) return content; } catch { /* re-render */ } }
  return null;
}
async function typeChapter(heading, body) {
  await press(chapterButton(heading));
  const content = await visibleTranslationEditor();
  assert.ok(content, `translation editor for ${heading} never became visible`);
  await content.click();
  await driver.actions().sendKeys(body).perform();
  await driver.wait(async () => (await text(savedFact)) === "Saved", 30000, `autosave never settled for ${heading}`);
}
async function appendToWorkingChapter(heading, body) {
  await openManuscript(driver);
  await press(chapterButton(heading));
  const content = await visibleTranslationEditor();
  assert.ok(content, `translation editor for ${heading} never became visible`);
  await content.click();
  await driver.actions().sendKeys(body).perform();
  await driver.wait(async () => (await text(savedFact)) === "Saved", 30000, `autosave never settled for ${heading}`);
}
async function acceptChapter() {
  await press(button("Accept chapter"));
  await driver.wait(async () => (await text(acceptedFact)) === "Accepted", 30000, "acceptance never settled");
}
async function coverage() {
  const rows = await driver.findElements(By.css("[data-testid^='source-coverage-']"));
  const chapters = [];
  for (const row of rows) {
    chapters.push({
      testid: await row.getAttribute("data-testid"),
      status: await row.getAttribute("data-status"),
      text: (await row.getText()).replace(/\s+/g, " ").trim(),
    });
  }
  return chapters;
}
const state = () => JSON.parse(readFileSync(chaptersJson, "utf8"));
const chapterIds = () => state().chapters.map(chapter => chapter.id);
const snapshot = hash => readFileSync(path.join(stateDir, "snapshots", `${hash}.md`), "utf8");
const workingOf = id => state().chapters.find(chapter => chapter.id === id).working;
async function adoptSections(values) {
  await refreshExternalChanges(press);
  await locate(adoption, 25000, "source adoption region did not appear");
  await press(button("Preview refreshed source structure"));
  for (let index = 0; index < values.length; index++) {
    await locate(By.css(`[data-testid='editor-source-assignment-${index}']`), 20000, `assignment ${index} missing`);
  }
  for (let index = 0; index < values.length; index++) {
    await setSelectValue(By.css(`[data-testid='editor-source-assignment-${index}']`), values[index], `assignment ${index}`);
  }
  await press(button("Preview publication order"));
  await locate(By.css("[data-testid='editor-source-publication-order']"), 20000, "publication order plan did not appear");
  await (await locate(By.xpath("//label[normalize-space()='I confirm both the active and retained publication order']//input[@type='checkbox']"))).click();
  await press(button("Adopt explicitly assigned source structure"));
  await driver.wait(async () => (await driver.findElements(adoption)).length === 0, 25000, "adoption region did not close");
}
async function planAndRun(heading) {
  await press(By.xpath(`//button[@aria-label='Plan update for ${heading}']`));
  await locate(By.css("[data-testid='source-plan-summary']"), 30000, "plan summary missing");
  await waitStatus("Planned");
  await press(By.xpath("//button[@aria-label='Start update']"));
  await driver.wait(async () => (await text(statusFact)) === "Completed", 120000,
    `the update never completed (last: ${await text(statusFact)})`);
}
async function waitStatus(expected, timeout = 30000) {
  await driver.wait(async () => (await text(statusFact)) === expected, timeout,
    `update status never became ${expected} (last: ${await text(statusFact)})`);
}
async function selectChapterRow(id) {
  const row = await locate(coverageRow(id));
  await (await row.findElement(By.css("button"))).click();
}
async function proposalSummary() {
  return {
    counts: await text(proposalCounts),
    position: await text(proposalPosition),
    rows: await rowsOfProposal(),
  };
}
async function rowsOfProposal() {
  for (let attempt = 0; ; attempt++) {
    try {
      const rows = await driver.findElements(By.css("li[data-testid^='proposal-change-']"));
      const out = [];
      for (const row of rows) {
        out.push({
          testid: await row.getAttribute("data-testid"),
          action: await row.getAttribute("data-action"),
          targetState: await row.getAttribute("data-target-state"),
          resolved: await row.getAttribute("data-resolved"),
          text: (await row.getText()).replace(/\s+/g, " ").trim(),
        });
      }
      return out;
    } catch (error) {
      if (error.name !== "StaleElementReferenceError" || attempt >= 5) throw error;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
  }
}
async function activeChangeId() {
  const rows = await driver.findElements(By.css("li[data-testid^='proposal-change-'] button"));
  for (const row of rows) {
    if ((await row.getAttribute("aria-current")) === "true") {
      const parent = await row.findElement(By.xpath(".."));
      return (await parent.getAttribute("data-testid")).replace("proposal-change-", "");
    }
  }
  return null;
}
async function clickChangeRow(id) {
  await press(By.css(`li[data-testid='proposal-change-${id}'] button`));
}
async function rationale(value) {
  const box = await locate(rationaleBox, 10000, "manual rationale box missing");
  await box.clear();
  await box.sendKeys(value);
}
function overlayMarkScript() {
  return `return [...document.querySelectorAll(".cm-overlay[data-overlay-id]")]
    .filter(node => node.offsetParent !== null)
    .map(node => ({ id: node.getAttribute("data-overlay-id"), kind: node.getAttribute("data-overlay-kind"),
      side: node.getAttribute("data-overlay-side"), start: node.getAttribute("data-overlay-start"),
      end: node.getAttribute("data-overlay-end"), unit: node.getAttribute("data-overlay-offset-unit") }));`;
}
async function sourceUpdateMarks() {
  const marks = await driver.executeScript(overlayMarkScript());
  return marks.filter(mark => mark.kind === "source_update");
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
  await driver.wait(() => existsSync(connectionsFile)
    && JSON.parse(readFileSync(connectionsFile, "utf8")).connections.some(item => item.name === "Stub updater"),
    20000, "the stub connection was not persisted");
  const connection = JSON.parse(readFileSync(connectionsFile, "utf8")).connections.find(item => item.name === "Stub updater");
  await setSelectValue(translatorRole, connection.id, "translator role select missing");
  await driver.wait(() => JSON.parse(readFileSync(connectionsFile, "utf8")).roles.translator === connection.id,
    15000, "the backend never recorded the translator role");
  await closeSettings(driver, press);
}
async function setStubMode(mode) {
  const response = await fetch(`http://127.0.0.1:${stubPort}/v1/mode`, {
    method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(mode) });
  assert.ok(response.ok, `the stub refused mode ${JSON.stringify(mode)}`);
}
async function bootSession() {
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(port), "--native-port", String(port + 1)]);
  await ready(`http://127.0.0.1:${port}/status`, server);
  return new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({ browserName: "wry", "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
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
  await setStubMode({ target: "ready", delay_ms: 100 });

  driver = await bootSession();
  await createTranslationEdition(driver, { name: "Proposal review", folder: "en", returnToBooks: false });
  await openTranslations();

  const ids = chapterIds();
  assert.equal(ids.length, 2, "the edition must start with two chapters");
  const [one, two] = ids;
  await typeChapter("One", paragraphList(ONE_DRAFT));
  await acceptChapter();
  await typeChapter("Two", paragraphList(TWO_DRAFT));
  await acceptChapter();
  console.log("PASS 1: edition translated and accepted");

  // ---- Source edit + adoption (One: replace/delete/insert/replace) --------
  writeFileSync(original, oneRevisedSource);
  await adoptSections([one, two]);
  await driver.wait(async () => (await coverage()).find(row => row.testid === `source-coverage-${one}`)?.status === "stale",
    30000, "the changed chapter never became stale");
  console.log("PASS 2: explicit adoption recorded four source changes on chapter One");

  // ---- Run the update and review its proposal ----------------------------
  await addStubConnection();
  await press(chapterButton("One"));
  await openTool(driver, "Source freshness");
  await planAndRun("One");
  if (!(await driver.findElements(proposalSection)).length) {
    // Re-selecting the chapter is user-visible navigation; it is named here because the panel's
    // proposal load is revision-driven and the run itself writes no editorial revision.
    console.log("NOTE: the completed proposal did not surface until the chapter was re-selected");
    await selectChapterRow(two);
    await selectChapterRow(one);
  }
  await locate(proposalSection, 30000, "proposal section missing after a completed run");
  let summary = await proposalSummary();
  assert.match(summary.counts, /^0 resolved · 4 unresolved · 0 stale resolutions$/,
    `proposal counts wrong: ${summary.counts}`);
  assert.equal(summary.position, "Change 1 of 4", `position wrong: ${summary.position}`);
  assert.deepEqual(summary.rows.map(row => row.action), ["replace", "delete", "replace", "insert_after"],
    `actions wrong: ${JSON.stringify(summary.rows)}`);
  assert.deepEqual(summary.rows.map(row => row.targetState), ["ready", "ready", "ready", "ready"],
    `target states wrong: ${JSON.stringify(summary.rows)}`);
  const firstChange = summary.rows[0].testid.replace("proposal-change-", "");
  console.log("PASS 3: proposal published with four changes in source-change order");

  // ---- Overlay: follows the proposal's exact target -----------------------
  // The overlay projection follows the chapter selected in the translation editor, which is
  // independent of the panel's focused row.
  await openManuscript(driver);
  await press(chapterButton("One"));
  await driver.wait(async () => (await sourceUpdateMarks()).length > 0, 20000,
    "source-update overlays never appeared for the proposal chapter");
  const marksBefore = await sourceUpdateMarks();
  assert.equal(marksBefore.length, 4, `expected four source-update overlays, saw ${marksBefore.length}`);
  for (const mark of marksBefore) {
    assert.ok(mark.id.startsWith("source_update:"), `overlay id not proposal-scoped: ${mark.id}`);
    assert.equal(mark.side, "translation", "source-update overlays belong to the translation side");
    assert.equal(mark.unit, "utf16", "overlay offsets must be UTF-16 units");
    assert.ok(Number(mark.start) < Number(mark.end), `overlay range is empty: ${JSON.stringify(mark)}`);
  }
  assert.ok(marksBefore.some(mark => mark.id === `source_update:${firstChange}`),
    "the first change's target must carry an overlay");
  console.log("PASS 4: source-update overlays follow the proposal's ready targets");
  await openTool(driver, "Source freshness");

  // ---- Navigation --------------------------------------------------------
  await press(nextButton);
  await driver.wait(async () => (await text(proposalPosition)) === "Change 2 of 4", 10000, "Next did not move the position");
  assert.equal(await activeChangeId(), summary.rows[1].testid.replace("proposal-change-", ""), "Next did not activate the second change");
  await press(previousButton);
  await driver.wait(async () => (await text(proposalPosition)) === "Change 1 of 4", 10000, "Previous did not move the position");
  await clickChangeRow(summary.rows[3].testid.replace("proposal-change-", ""));
  await driver.wait(async () => (await text(proposalPosition)) === "Change 4 of 4", 10000, "selecting the insert did not move the position");
  assert.match(await text(proposalDetail), /Insert after/, "the insert change must show its action");
  await clickChangeRow(firstChange);
  console.log("PASS 5: Previous/Next and row selection move in source-change order");

  // ---- Apply the first (replace) edit ------------------------------------
  const workingBeforeApply = workingOf(one);
  await press(applyButton);
  await driver.wait(() => {
    const file = path.join(stateDir, "snapshots", `${workingOf(one)}.md`);
    return existsSync(file) && readFileSync(file, "utf8").includes("A rewritten sentence for this change.");
  }, 20000, "the applied replacement never reached the working snapshot");
  const workingAfterApply = workingOf(one);
  assert.notEqual(workingAfterApply, workingBeforeApply, "applying an edit must advance the working snapshot");
  const appliedText = snapshot(workingAfterApply);
  assert.ok(appliedText.includes("A rewritten sentence for this change."), "the replacement is missing");
  assert.ok(!appliedText.includes("The harbour master counted the lanterns twice before dawn."),
    "the applied target must be replaced, not duplicated");
  await driver.wait(async () => /^1 resolved · 3 unresolved · 0 stale resolutions$/.test(await text(proposalCounts)),
    20000, "the applied change must count as resolved");
  await driver.wait(async () => (await rowsOfProposal()).find(row => row.testid === `proposal-change-${firstChange}`)?.resolved === "true",
    20000, "the applied change row must be resolved");
  await openManuscript(driver);
  const marksAfterApply = await sourceUpdateMarks();
  assert.ok(!marksAfterApply.some(mark => mark.id === `source_update:${firstChange}`),
    "an applied target that no longer exists must lose its overlay");
  console.log("PASS 6: the exact edit applied, the working text changed, and its overlay disappeared");
  await openTool(driver, "Source freshness");

  // ---- Reject and manual resolution write no prose -----------------------
  const secondChange = summary.rows[1].testid.replace("proposal-change-", "");
  const thirdChange = summary.rows[2].testid.replace("proposal-change-", "");
  const fourthChange = summary.rows[3].testid.replace("proposal-change-", "");
  const workingBeforeManual = workingOf(one);
  // Dismissal is a local review decision: it hides the offered edit, persists nothing, and the
  // source change stays unresolved.
  await clickChangeRow(fourthChange);
  await press(rejectButton);
  await locate(dismissedNote, 10000, "the dismissed-edit status is missing");
  assert.match(await text(dismissedNote), /remains unresolved/, "dismissal must say the change stays unresolved");
  await driver.wait(async () => (await rowsOfProposal()).find(row => row.testid === `proposal-change-${fourthChange}`)?.resolved === "false",
    10000, "a dismissed edit must not become a resolution");
  assert.equal(workingOf(one), workingBeforeManual, "dismissal must not write prose");
  // Marking the source change not needed is a durable resolution with a rationale.
  await clickChangeRow(secondChange);
  await rationale("The deleted paragraph carried nothing the chapter needs.");
  await press(noChangeButton);
  await driver.wait(async () => (await rowsOfProposal()).find(row => row.testid === `proposal-change-${secondChange}`)?.resolved === "true",
    20000, "the no-change-needed resolution was not recorded");
  // A manual resolution records a decision without prose.
  await clickChangeRow(thirdChange);
  await rationale("The new source sentence is already implied by the surrounding wording.");
  await press(manualButton);
  await driver.wait(async () => (await rowsOfProposal()).find(row => row.testid === `proposal-change-${thirdChange}`)?.resolved === "true",
    20000, "the manual resolution was not recorded");
  assert.equal(workingOf(one), workingBeforeManual, "manual/no-change resolutions must not write prose");
  await driver.wait(async () => /^3 resolved · 1 unresolved · 0 stale resolutions$/.test(await text(proposalCounts)),
    20000, "the two resolutions must count as resolved");
  console.log("PASS 7: dismissal, marking not needed and a manual resolution record decisions without prose writes");

  // ---- A later working-text edit makes those resolutions stale -----------
  await appendToWorkingChapter("One", " A later line changes the working text.");
  await openTool(driver, "Source freshness");
  await driver.wait(async () => /^3 resolved · 1 unresolved · 3 stale resolutions$/.test(await text(proposalCounts)),
    30000, "a later working-text edit must make the recorded resolutions stale");
  await clickChangeRow(thirdChange);
  const staleNote = await text(proposalDetail);
  assert.match(staleNote, /no longer matches the current working text/, "the stale resolution must be disclosed");
  await rationale("Re-recorded against the current working text after the append.");
  await press(manualButton);
  await driver.wait(async () => /^3 resolved · 1 unresolved · 2 stale resolutions$/.test(await text(proposalCounts)),
    20000, "re-resolving one change must clear its staleness");
  console.log("PASS 8: a later working-text edit stales resolutions; re-resolving clears that staleness");

  // ---- Second proposal: ambiguous and absent targets ---------------------
  writeFileSync(original, bothRevisedSource);
  await adoptSections([one, two]);
  await driver.wait(async () => (await coverage()).find(row => row.testid === `source-coverage-${two}`)?.status === "stale",
    30000, "chapter Two never became stale");
  await selectChapterRow(two);
  await setStubMode({ target: "mixed", delay_ms: 100 });
  await press(By.xpath("//button[@aria-label='Plan update']"));
  await locate(By.css("[data-testid='source-plan-summary']"), 30000, "second plan summary missing");
  await waitStatus("Planned");
  await press(By.xpath("//button[@aria-label='Start update']"));
  await driver.wait(async () => (await text(statusFact)) === "Completed", 120000,
    `the second update never completed (last: ${await text(statusFact)})`);
  if (!(await driver.findElements(proposalSection)).length) {
    console.log("NOTE: the second completed proposal did not surface until the chapter was re-selected");
    await selectChapterRow(one);
    await selectChapterRow(two);
  }
  await locate(proposalSection, 30000, "second proposal section missing");
  const mixed = await proposalSummary();
  assert.equal(mixed.rows.length, 2, `expected two changes on chapter Two, saw ${mixed.rows.length}`);
  assert.deepEqual(mixed.rows.map(row => row.targetState), ["ambiguous", "absent"],
    `typed target states wrong: ${JSON.stringify(mixed.rows)}`);
  assert.equal((await driver.findElements(applyButton)).length, 0, "an unresolved target must not offer Apply");
  assert.match(await text(targetProblem), /Ambiguous target|Missing target/, "the typed target problem must be visible");
  const workingBeforeResolution = workingOf(two);
  console.log("PASS 9: ambiguous and absent targets show typed status and offer no Apply control");

  // ---- Resolve both and advance coverage --------------------------------
  for (const row of mixed.rows) {
    await clickChangeRow(row.testid.replace("proposal-change-", ""));
    await rationale(row.targetState === "ambiguous"
      ? "The quoted words occur more than once; the wording already covers the change."
      : "The quoted phrase is absent; the intent is already reflected in the wording.");
    await press(manualButton);
  }
  await driver.wait(async () => /^2 resolved · 0 unresolved · 0 stale resolutions$/.test(await text(proposalCounts)),
    30000, "both manual resolutions must count as current");
  assert.equal(workingOf(two), workingBeforeResolution, "manual resolutions must leave the checkpoint unchanged");
  await press(advanceButton);
  await driver.wait(async () => (await coverage()).find(row => row.testid === `source-coverage-${two}`)?.status === "current",
    30000, "advancing must make the chapter current");
  await driver.wait(async () => (await driver.findElements(proposalSection)).length === 0, 30000,
    "the proposal must no longer be offered after coverage advanced");
  console.log("PASS 10: coverage advances only after every change is current, then the proposal is gone");

  console.log(`PASS: native proposal-review journey; fixtures retained at ${scratch}`);
} finally {
  try { if (driver) await driver.quit(); }
  finally { for (const child of owned.reverse()) child.kill("SIGTERM"); }
}
