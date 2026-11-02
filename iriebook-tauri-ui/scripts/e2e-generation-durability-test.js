#!/usr/bin/env node
// Native M3.8 readiness journey: one honest durable-record journey, not a seal.
//
// The deterministic connection echoes the prompt, and that echo happens to parse as
// valid frames, so a completed run contains the SOURCE text. This journey therefore
// asserts plumbing, durability, provenance and reuse behaviour ONLY - never that any
// wording was translated.
//
// 1. A translation edition opens and exposes the per-chapter generation section and
//    the once-per-tab connections disclosure with accessible names.
// 2. Planning before a translator role exists is refused with a visible alert.
// 3. A deterministic connection is added, its credential state is reported as absent
//    rather than unavailable, and it is assigned as Translator.
// 4. Plan shows the bounded summary (provider, model, batches) and a durable
//    operation record appears under the edition's .iriebook/translation/operations.
// 5. Translate completes every batch; the attempt record on disk reports completed
//    with deterministic provenance and keeps each output snapshot.
// 6. A fresh process reopens the edition and shows the SAME attempt, completed count
//    and batch states from disk, without rewriting or re-running the record.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, Select, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native generation E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH. Missing: ${nativeDriver}`);

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-generation-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.GENERATION_DRIVER_PORT || 9741);
const env = { ...process.env, TMPDIR: tmpDir,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}

/** A library with one source novel; no repository work is needed for this journey. */
function makeLibrary(name) {
  const library = path.join(scratch, name);
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  writeFileSync(path.join(originalDir, "novel.md"),
    "## Chapter One\nFirst source paragraph.\n\nSecond source paragraph.\n\n## Chapter Two\nThird source paragraph.\n");
  writeFileSync(path.join(originalDir, "metadata.yaml"), `title: ${name} title\nauthor: Test Author\nlanguage: ro\n`);
  const editionDir = path.join(originalDir, "translations", `${name}-en`);
  return { library, editionDir,
    editionBookPath: path.join(editionDir, "manuscript.md"),
    chaptersJson: path.join(editionDir, ".iriebook", "translation", "chapters.json"),
    operationsDir: path.join(editionDir, ".iriebook", "translation", "operations"),
    identity: path.join(library, ".iriebook", "identity.json") };
}

const workspaceSection = By.css("section[aria-label='Bilingual editorial workspace']");
const generationSection = By.css("section[aria-label='Translation generation']");
const planButton = By.xpath("//button[@aria-label='Plan this chapter']");
const startButton = By.xpath("//button[@aria-label='Translate this chapter']");
const connectionsSummary = By.xpath("//summary[normalize-space()='Translation connections']");
const nameInput = By.xpath("//input[@aria-label='Name']");
const kindSelect = By.xpath("//select[@aria-label='Kind']");
const modelInput = By.xpath("//input[@aria-label='Model']");
const saveConnection = By.xpath("//button[normalize-space()='Save connection']");
const translatorRole = By.xpath("//select[@aria-label='Translator']");
const planSummary = By.css("dl[aria-label='Plan summary']");
const generationStatus = By.css("[data-testid='generation-status']");
const generationOutcome = By.css("[data-testid='generation-outcome']");

function locatorHelpers(driver) {
  const locate = (loc, t = 15000, m) => driver.wait(until.elementLocated(loc), t, m ?? `Element not found: ${loc}`);
  // A toast or a scrolled edge can make a located control momentarily
  // uninteractable; scroll it into view and fall back to a synthetic click
  // rather than failing the journey on presentation timing.
  const press = async (loc, t = 15000, m) => {
    const element = await locate(loc, t, m);
    await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
    try {
      await driver.wait(until.elementIsVisible(element), 5000);
      await element.click();
    } catch (error) {
      if (error.name !== "ElementNotInteractableError") throw error;
      await driver.executeScript("arguments[0].click();", element);
    }
  };
  const rows = async () => {
    try { return (await driver.findElements(By.css("li[data-testid='book-item']"))).length; } catch { return -1; }
  };
  const settleToasts = async () => {
    for (let i = 0; i < 100; i++) {
      if ((await driver.findElements(By.css("li[data-sonner-toast]"))).length === 0) return;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
  };
  const waitWorkspaceVisible = () => driver.wait(async () => driver.executeScript(
    "const s = document.querySelector(\"section[aria-label='Bilingual editorial workspace']\"); return !!(s && s.offsetParent);"),
    15000, "workspace never became visible");
  const openTranslations = async () => {
    await settleToasts();
    const active = await driver.executeScript(
      "return document.querySelector(\"[role='tab'][aria-selected='true']\")?.textContent;");
    if (active !== "Translations") {
      await press(By.xpath("//button[@role='tab' and normalize-space()='Translations']"));
      await settleToasts();
    }
    await waitWorkspaceVisible();
  };
  const summaryValues = async () => {
    const dl = await locate(planSummary);
    const pairs = await dl.findElements(By.css("dt"));
    const values = await dl.findElements(By.css("dd"));
    const out = {};
    for (let i = 0; i < pairs.length; i++) out[(await pairs[i].getText()).trim()] = (await values[i].getText()).trim();
    return out;
  };
  const batchStates = async () => {
    const items = await driver.findElements(By.css("section[aria-label='Translation generation'] li[data-testid^='batch-']"));
    const states = [];
    for (const item of items) states.push((await item.getText()).trim());
    return states;
  };
  const createEdition = async (workspace, folderName) => {
    await driver.wait(async () => (await rows()) === 1, 20000, "Initial book list did not load");
    await (await locate(By.xpath("(//li[@data-book-path])[1]//div[contains(@class,'font-medium')]"))).click();
    await (await locate(By.xpath("//button[normalize-space()='Create translation edition']"))).click();
    await (await locate(By.css("input[id$='-name']"))).sendKeys("Generation");
    await (await locate(By.css("input[id$='-folder']"))).sendKeys(folderName);
    await (await locate(By.css("input[id$='-target']"))).sendKeys("en");
    await (await locate(By.xpath("//button[normalize-space()='Create edition']"))).click();
    await (await locate(By.css("li[data-sonner-toast][data-type='success']"), 10000, "Edition creation toast not shown"));
    await settleToasts();
    await driver.wait(async () => (await rows()) === 2, 20000, "Edition row did not appear");
    await (await locate(By.xpath(`//li[@data-book-path='${workspace.editionBookPath}']//div[contains(@class,'font-medium')]`))).click();
    await openTranslations();
    await driver.wait(async () => existsSync(workspace.chaptersJson), 10000, "editorial state not initialized");
  };
  const openEdition = async workspace => {
    await settleToasts();
    await press(By.xpath("//button[@role='tab' and normalize-space()='Books']"));
    await press(By.xpath(`//li[@data-book-path='${workspace.editionBookPath}']//div[contains(@class,'font-medium')]`));
    await openTranslations();
  };
  const configureDeterministic = async () => {
    const summary = await locate(connectionsSummary, 15000, "connections disclosure missing");
    if ((await driver.executeScript("return arguments[0].parentElement.open", summary)) !== true) {
      await press(connectionsSummary);
    }
    await (await locate(nameInput, 10000, "connection name input missing")).sendKeys("Offline deterministic");
    const kind = new Select(await locate(kindSelect, 10000, "connection kind select missing"));
    await kind.selectByValue("deterministic");
    await (await locate(modelInput, 10000, "connection model input missing")).sendKeys("deterministic/echo");
    await settleToasts();
    await press(saveConnection, 10000, "Save connection button missing");
    await driver.wait(async () => (await driver.findElements(By.xpath("//strong[normalize-space()='Offline deterministic']"))).length === 1,
      15000, "saved connection never appeared in the list");
    const credential = (await (await locate(By.css("[data-testid^='credential-']"), 10000)).getText()).trim();
    const role = new Select(await locate(translatorRole, 10000, "translator role select missing"));
    await role.selectByVisibleText("Offline deterministic");
    await driver.wait(async () => (await role.getFirstSelectedOption()).getText().then(text => text.trim() === "Offline deterministic"),
      10000, "translator role was not assigned to the deterministic connection");
    return credential;
  };
  return { locate, press, rows, settleToasts, waitWorkspaceVisible, openTranslations, summaryValues, batchStates,
    createEdition, openEdition, configureDeterministic };
}

async function bootSession(driverPort, workspacePath, sessionName) {
  const sessionEnv = { ...env,
    XDG_CONFIG_HOME: path.join(scratch, `config-${sessionName}`),
    XDG_DATA_HOME: path.join(scratch, `data-${sessionName}`),
    IRIEBOOK_WORKSPACE: workspacePath };
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(driverPort), "--native-port", String(driverPort + 1)],
    { env: sessionEnv });
  for (let i = 0; i < 150; i++) {
    if (server.exitCode !== null) throw new Error(`tauri-driver exited: ${server.exitCode}`);
    try { if ((await fetch(`http://127.0.0.1:${driverPort}/status`)).ok) break; } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  return new Builder().usingServer(`http://127.0.0.1:${driverPort}`)
    .withCapabilities({ browserName: "wry", "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
}

const operationsOf = workspace => {
  if (!existsSync(workspace.operationsDir)) return [];
  return readdirSync(workspace.operationsDir, { withFileTypes: true })
    .filter(entry => entry.isDirectory())
    .map(entry => {
      const file = path.join(workspace.operationsDir, entry.name, "operation.json");
      return existsSync(file) ? { id: entry.name, file, raw: readFileSync(file, "utf8"), record: JSON.parse(readFileSync(file, "utf8")) } : null;
    })
    .filter(Boolean);
};
const snapshotCount = workspace => {
  const dir = path.join(workspace.editionDir, ".iriebook", "translation", "snapshots");
  return existsSync(dir) ? readdirSync(dir).length : 0;
};

try {
  for (const candidate of [1420, port, port + 1, port + 2, port + 3]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
  for (let i = 0; i < 100; i++) { try { if ((await fetch("http://127.0.0.1:1420")).ok) break; } catch {} await new Promise(r => setTimeout(r, 100)); }

  const w = makeLibrary("generation-a");
  let driver = await bootSession(port, w.library, "gen-a");
  let helpers = locatorHelpers(driver);
  let recordedRaw;
  let recordedId;
  let completedText;
  try {
    await helpers.createEdition(w, "generation-a-en");

    // ---- Surfaces are locatable --------------------------------------------
    await helpers.locate(generationSection, 15000, "per-chapter generation section missing");
    assert.ok(await (await helpers.locate(planButton)).isEnabled(), "Plan must start enabled for a loaded chapter");
    assert.ok(!(await (await helpers.locate(startButton)).isEnabled()), "Translate must stay disabled before a plan exists");
    await helpers.locate(connectionsSummary, 10000, "connections disclosure missing");
    console.log("SURFACES ok: generation section and connections disclosure are reachable by name");

    // ---- Planning without a translator connection is refused ---------------
    await helpers.press(planButton);
    const refusal = await helpers.locate(By.css("section[aria-label='Translation generation'] p[role='alert']"), 15000,
      "planning without a translator connection must surface an alert");
    const refusalText = (await refusal.getText()).trim();
    assert.ok(refusalText.toLowerCase().includes("translator connection"),
      `the pre-connection refusal must name the missing role; saw: ${refusalText}`);
    assert.equal(operationsOf(w).length, 0, "a refused plan must persist no operation record");
    console.log("REFUSAL ok: planning before a translator role exists is refused and persists nothing");

    // ---- Configure the deterministic connection ---------------------------
    const credential = await helpers.configureDeterministic();
    assert.equal(credential, "No credential stored",
      "the deterministic kind needs no credential, so absence must be reported as absence");
    console.log("CONNECTION ok: deterministic connection saved, credential reported absent, translator role assigned");

    // ---- Plan -------------------------------------------------------------
    await helpers.press(planButton);
    const summary = await helpers.summaryValues();
    assert.equal(summary.Provider, "deterministic", "the plan must name the deterministic provider");
    assert.equal(summary.Model, "deterministic/echo", "the plan must name the configured model");
    assert.ok(Number(summary.Batches) >= 1, `the plan must bound the chapter into batches; saw ${summary.Batches}`);
    const statusAfterPlan = (await (await helpers.locate(generationStatus)).getText()).trim();
    assert.ok(statusAfterPlan.includes("Planned"), `planned status expected; saw: ${statusAfterPlan}`);
    assert.ok(statusAfterPlan.includes(`0 of ${summary.Batches}`), `progress must start empty; saw: ${statusAfterPlan}`);
    const planned = operationsOf(w);
    assert.equal(planned.length, 1, "planning must persist exactly one durable operation");
    recordedId = planned[0].id;
    assert.equal(planned[0].record.status, "planned", "the durable record must be planned");
    assert.equal(planned[0].record.attempt, 1, "the first plan must be attempt 1");
    assert.equal(planned[0].record.batches.length, Number(summary.Batches),
      "the durable batch count must match the preview");
    assert.equal(planned[0].record.model.provider, "deterministic", "provenance must name the deterministic provider");
    console.log(`PLAN ok: ${summary.Batches} batch(es) planned, durable record ${recordedId} persisted as attempt 1`);

    // ---- Translate --------------------------------------------------------
    const snapshotsBefore = snapshotCount(w);
    await helpers.press(startButton);
    await helpers.locate(generationOutcome, 90000, "the run never reported an outcome");
    await driver.wait(async () => (await (await helpers.locate(generationOutcome)).getText()).trim() === "Completed",
      90000, "the run never completed");
    completedText = (await (await helpers.locate(generationStatus)).getText()).trim();
    assert.ok(completedText.includes("Completed"), `completed status expected; saw: ${completedText}`);
    assert.ok(completedText.includes(`${summary.Batches} of ${summary.Batches}`),
      `every batch must be counted as completed; saw: ${completedText}`);
    const states = await helpers.batchStates();
    assert.equal(states.length, Number(summary.Batches), "every batch must be listed");
    assert.ok(states.every(state => state.includes("completed")), `every batch must be completed; saw ${JSON.stringify(states)}`);

    const finished = operationsOf(w);
    assert.equal(finished.length, 1, "completing must not create another operation");
    assert.equal(finished[0].id, recordedId, "the same attempt must be completed");
    assert.equal(finished[0].record.status, "completed", "the durable record must be completed");
    assert.equal(finished[0].record.model.provider, "deterministic", "provenance must survive the run");
    assert.ok(finished[0].record.batches.every(batch => batch.outcome.state === "completed" && batch.outcome.output),
      "every durable batch must hold a completed outcome with its output");
    assert.ok(snapshotCount(w) >= snapshotsBefore + Number(summary.Batches),
      "each completed batch must leave its captured output snapshot on disk");
    recordedRaw = finished[0].raw;
    console.log(`RUN ok: ${summary.Batches} batch(es) completed; durable record reports completed with deterministic provenance`);
    console.log("NOTE: the deterministic provider echoes the prompt, so this output is SOURCE text, not a translation.");
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
    await new Promise(resolve => setTimeout(resolve, 1000));
  }

  // ---- A fresh process reopens: the same attempt comes back from disk ------
  driver = await bootSession(port + 2, w.library, "gen-b");
  helpers = locatorHelpers(driver);
  try {
    await helpers.openEdition(w);
    await helpers.locate(generationSection, 20000, "generation section missing after reopen");
    await driver.wait(async () => (await driver.findElements(generationStatus)).length === 1, 20000,
      "the reopened panel never reported a durable status");
    const reopenedStatus = (await (await helpers.locate(generationStatus)).getText()).trim();
    assert.equal(reopenedStatus, completedText,
      "the reopened panel must show the same attempt and completed count from disk");
    const reopenedBatches = await helpers.batchStates();
    assert.ok(reopenedBatches.length > 0 && reopenedBatches.every(state => state.includes("completed")),
      `reopened batch states must come from the durable record; saw ${JSON.stringify(reopenedBatches)}`);
    assert.ok(!(await (await helpers.locate(startButton)).isEnabled()),
      "a completed attempt must not offer an implicit re-run after reopen");
    const reopened = operationsOf(w);
    assert.equal(reopened.length, 1, "reopening must not create or duplicate an operation");
    assert.equal(reopened[0].id, recordedId, "reopening must surface the same attempt");
    assert.equal(reopened[0].raw, recordedRaw,
      "reopening must not rewrite the completed record (no silent re-run)");
    console.log("REOPEN ok: same attempt, completed count and batch states restored from disk; record untouched");
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
  }

  console.log(`PASS: native generation durability journey; fixtures retained at ${scratch}`);
} finally {
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
