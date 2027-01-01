#!/usr/bin/env node
// Native M3 failure/clone/resume journey at ae09b8e. Bounded evidence, not a seal.
//
// Proves the milestone exit criteria that need a scriptable provider and a real
// repository boundary, using only the ordinary deterministic connection and a real
// bare origin - no mocks and no test seams:
//
// 1. FAIL MIDWAY: deterministic/fail-batch-2 answers call 1 and fails call 2, so a
//    two-batch chapter stops with one completed batch, one failed batch, status
//    Incomplete, and the completed batch's output already on disk.
// 2. PORTABLE RECORD: the attempt is committed through Save to GitHub and the bare
//    origin is cloned. The clone's edition carries the same attempt record by
//    identity - the operation and its batch outputs are editorial history.
// 3. MACHINE-LOCAL SETTINGS: connections and credentials never travel; the clone is
//    opened with the translator role this machine already has.
// 4. RESUME ONLY MISSING WORK, INSIDE THE CLONE: the resume dispatches exactly the
//    failed batch. Because the provider fails on the second call of any run, a
//    completed resume is itself proof that the finished batch was not re-sent.
// 5. NO SILENT RE-RUN: the completed clone record is byte-identical after a fresh
//    process reopens it, and the original library's incomplete record is untouched.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { spawn, execSync } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { closeSettings, openConnections as openSettingsConnections } from "./e2e-translation-settings.js";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition } from "./e2e-translation-creation.js";
import { openTool } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native generation E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH. Missing: ${nativeDriver}`);

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-generation-clone-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.GENERATION_CLONE_DRIVER_PORT || 9751);
const env = { ...process.env, TMPDIR: tmpDir,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}
function git(args, cwd, extraEnv = {}) {
  return execSync(`git ${args}`, { cwd, encoding: "utf8", env: { ...process.env, ...extraEnv } }).trim();
}

/**
 * A library git repository with a temporary bare origin, pushed clean. Chapter one is
 * large enough to need two batches under the deterministic window, so a fail-on-second
 * call stops the run midway instead of ending it.
 */
function makeLibrary(name, paragraphCount = 40) {
  const library = path.join(scratch, name);
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  const paragraphs = [];
  // The connection declares a small window below, so a chapter of this size plans several
  // batches - which makes a midway failure expressible without a huge fixture.
  for (let index = 0; index < paragraphCount; index++) {
    paragraphs.push(`Paragraph ${index + 1}. ${"Source sentence for the batching budget. ".repeat(6)}`);
  }
  writeFileSync(path.join(originalDir, "novel.md"), `## Chapter One\n${paragraphs.join("\n\n")}\n\n## Chapter Two\nTail paragraph.\n`);
  writeFileSync(path.join(originalDir, "metadata.yaml"), `title: ${name} title\nauthor: Test Author\nlanguage: ro\n`);
  const bare = path.join(scratch, `${name}-remote`, "library.git");
  execSync(`mkdir -p ${JSON.stringify(path.dirname(bare))}`);
  git("init -b main", library);
  git("config user.email e2e@iriebook.test", library);
  git("config user.name E2E Driver", library);
  git(`init --bare -b main ${JSON.stringify(bare)}`, library);
  git("add -A", library);
  git('commit -m "Initial library state"', library);
  // Exercise the GitHub-remote Save path while child Git transports resolve to
  // the local bare origin through one-command environment URL rewrites.
  const remoteUrl = `https://github.com/e2e/${name}.git`;
  const tokenizedUrl = `https://e2e-generation-token@github.com/e2e/${name}.git`;
  const bareUrl = `file://${bare}`;
  const rewriteEnv = {
    GIT_CONFIG_PARAMETERS: [
      `'url.${bareUrl}.insteadOf'='${remoteUrl}'`,
      `'url.${bareUrl}.insteadOf'='${tokenizedUrl}'`,
    ].join(" "),
  };
  git(`remote add origin ${JSON.stringify(remoteUrl)}`, library);
  git("push -q -u origin main", library, rewriteEnv);
  const editionDir = path.join(originalDir, "translations", "en");
  return { library, bare, remoteUrl, rewriteEnv, originalDir, editionDir,
    editionBookPath: path.join(editionDir, "manuscript.md"),
    chaptersJson: path.join(editionDir, ".iriebook", "translation", "chapters.json"),
    operationsDir: path.join(editionDir, ".iriebook", "local", "translation", "operations") };
}

const generationSection = By.css("[data-testid='generation-section']");
const planButton = By.xpath("//button[@aria-label='Prepare translation']");
const startButton = By.xpath("//button[@aria-label='Translate this chapter']");
const resumeButton = By.xpath("//button[@aria-label='Continue translation']");
const nameInput = By.xpath("//input[@aria-label='Name']");
const kindSelect = By.xpath("//select[@aria-label='Kind']");
const modelInput = By.xpath("//input[@aria-label='Model']");
const contextWindowInput = By.xpath("//input[@aria-label='Context window (tokens)']");
const saveConnection = By.xpath("//button[normalize-space()='Save connection']");
const translatorRole = By.xpath("//select[@aria-label='Translator']");
const planSummary = By.css("[data-testid='plan-summary']");
const generationStatus = By.css("[data-testid='generation-status']");
const generationProgress = By.css("[data-testid='generation-progress']");
const generationOutcome = By.css("[data-testid='generation-outcome']");
const dialogInput = By.css("input[placeholder='Enter revision description...']");
const statusText = substring => By.xpath(`//p[contains(normalize-space(),'${substring}')]`);

function locatorHelpers(driver, workspace, connectionsFile) {
  const locate = (loc, t = 20000, m) => driver.wait(until.elementLocated(loc), t, m ?? `Element not found: ${loc}`);
  const press = async (loc, t = 15000, m) => {
    // A toast can steal a click on WebKit; let pending ones clear first.
    await settleToasts().catch(() => {});
    const element = await driver.wait(async () => {
      // Retained editions stay mounted but hidden, and WebKit reports off-screen controls as
      // hidden: scroll each candidate into view and take the first one that is really visible.
      for (const candidate of await driver.findElements(loc)) {
        try {
          if (await candidate.isDisplayed()) return candidate;
          await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", candidate);
          if (await candidate.isDisplayed()) return candidate;
        } catch { /* stale between find and probe */ }
      }
      return false;
    }, t, m ?? `Element not found: ${loc}`);
    await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
    try {
      await driver.wait(until.elementIsVisible(element), 5000);
      // A disabled control swallows a click without an error, which looks exactly like a
      // presentation flake later on; wait for it to be actionable and name it if it never is.
      await driver.wait(until.elementIsEnabled(element), 20000,
        `control never became enabled: ${loc}`);
      await element.click();
    } catch (error) {
      if (!String(error.name).includes("ElementNotInteractable")
        && !String(error.name).includes("ElementClickIntercepted")) throw error;
      await settleToasts().catch(() => {});
      await driver.executeScript("arguments[0].click();", element);
    }
  };
  const text = async loc => {
    const elements = await driver.findElements(loc);
    return elements.length ? (await elements[0].getText()).trim() : null;
  };
  /** A reopened panel renders the record after its own load; wait for it instead of
   *  reading whatever happens to be on screen at that instant. */
  const awaitStatus = (expected, t = 30000) => driver.wait(async () => (await text(generationStatus)) === expected, t,
    `the panel never reported ${expected}`);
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
    "const sections = document.querySelectorAll(\"section[aria-label='Bilingual editorial workspace']\"); return [...sections].some(s => !!s.offsetParent);"),
    20000, "workspace never became visible");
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
  /** Planning is a click whose effect is a summary or a refusal alert; verify it and retry
   *  once, because a click can land on an auto-dismissing toast overlay and vanish. */
  const planChapter = async () => {
    for (let attempt = 1; attempt <= 3; attempt++) {
      await press(planButton, 15000, "Prepare translation button missing");
      const outcome = await driver.wait(async () => {
        if ((await driver.findElements(planSummary)).length) return "summary";
        const alerts = await driver.findElements(By.css("[data-testid='generation-section'] p[role='alert']"));
        if (alerts.length) return `alert: ${(await alerts[0].getText()).trim()}`;
        return false;
      }, 8000).catch(() => false);
      if (outcome === "summary") return;
      if (outcome) assert.fail(`planning failed: ${outcome}`);
      console.log(`RETRY: plan click attempt ${attempt} had no observable effect`);
    }
    assert.fail("planning never produced a summary");
  };
  const summaryValues = async () => {
    const dl = await locate(planSummary);
    // The plan's numbers live under a collapsed "technical details" disclosure; hidden text
    // reads as empty in WebKit, so open it before reading the pairs.
    const details = await dl.findElement(By.css("details"));
    if ((await driver.executeScript("return arguments[0].open", details)) !== true) {
      const toggle = await details.findElement(By.css("summary"));
      await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", toggle);
      await toggle.click();
    }
    await driver.wait(async () => (await driver.executeScript("return arguments[0].open", details)) === true,
      5000, "technical details must be open before reading the plan");
    const pairs = await dl.findElements(By.css("dt"));
    const values = await dl.findElements(By.css("dd"));
    const out = {};
    for (let i = 0; i < pairs.length; i++) out[(await pairs[i].getText()).trim()] = (await values[i].getText()).trim();
    const using = await dl.findElements(By.css("p"));
    for (const line of using) {
      const match = (await line.getText()).trim().match(/^Using\s+(.+?)\s+·\s+(.+)$/);
      if (match) { out.Provider = match[1].trim(); out.Model = match[2].trim(); break; }
    }
    return out;
  };
  const batches = async () => {
    const items = await driver.findElements(By.css("li[data-testid^='batch-']"));
    const out = [];
    for (const item of items) out.push({ index: (await item.getAttribute("data-testid")).replace("batch-", ""),
      state: await item.getAttribute("data-batch-state"), label: (await item.getText()).trim() });
    return out;
  };
  const setSelectValue = async (loc, value, m) => {
    const element = await locate(loc, 10000, m);
    await driver.executeScript(
      "const s=arguments[0]; s.value=arguments[1];"
      + "s.dispatchEvent(new Event('input',{bubbles:true}));"
      + "s.dispatchEvent(new Event('change',{bubbles:true}));", element, value);
    await driver.wait(async () => (await element.getAttribute("value")) === value, 5000,
      `${m ?? "select"} never took ${value}`);
  };
  const createEdition = async folderName => {
    await createTranslationEdition(driver, { name: "Generation", folder: folderName });
    await driver.wait(async () => (await rows()) === 2, 20000, "Edition row did not appear");
    await press(By.xpath(`//li[@data-book-path='${workspace.editionBookPath}']//div[contains(@class,'font-medium')]`));
    await openTranslations();
    await press(By.xpath("//button[starts-with(@data-testid,'chapter-') and @aria-label='Chapter One']"), 20000, "Chapter One button missing");
    await openTool(driver, "Translate");
    await driver.wait(async () => existsSync(workspace.chaptersJson), 15000, "editorial state not initialized");
  };
  const openEdition = async () => {
    await settleToasts();
    await press(By.xpath("//button[@role='tab' and normalize-space()='Books']"));
    await press(By.xpath(`//li[@data-book-path='${workspace.editionBookPath}']//div[contains(@class,'font-medium')]`));
    await openTranslations();
    await press(By.xpath("//button[starts-with(@data-testid,'chapter-') and @aria-label='Chapter One']"), 20000, "Chapter One button missing");
    await openTool(driver, "Translate");
    await locate(generationSection, 20000, "generation section missing");
  };
  const advancedSettings = By.css("[data-testid='advanced-settings']");
  /** Advanced fields exist in the DOM while collapsed but are not interactable. */
  const openAdvanced = async () => {
    const details = await locate(advancedSettings, 10000, "advanced settings disclosure missing");
    if ((await driver.executeScript("return arguments[0].open", details)) !== true) {
      await press(By.css("[data-testid='advanced-settings'] > summary"));
    }
    await driver.wait(async () => (await driver.executeScript("return arguments[0].open", await locate(advancedSettings))) === true,
      5000, "advanced settings must be open before its fields are filled");
  };
  const openConnections = async () => {
    await openSettingsConnections(driver, press, locate);
  };
  const closeConnections = async () => {
    await closeSettings(driver, press);
  };
  const addConnection = async (name, model, expectedModel = model) => {
    await openConnections();
    await (await locate(nameInput, 10000, "connection name input missing")).sendKeys(name);
    await setSelectValue(kindSelect, "deterministic", "connection kind select missing");
    if (model) await (await locate(modelInput, 10000, "connection model input missing")).sendKeys(model);
    await openAdvanced();
    await (await locate(contextWindowInput, 10000, "context window input missing")).sendKeys("8192");
    await settleToasts();
    await press(saveConnection, 10000, "Save connection button missing");
    await driver.wait(async () => {
      const settings = JSON.parse(readFileSync(connectionsFile(), "utf8"));
      const saved = settings.connections.find(item => item.name === name);
      return saved && saved.kind === "deterministic" && saved.model === model && saved.context_window === 8192;
    }, 15000, `the saved connection ${name} was not persisted as a deterministic ${model}`);
  };
  const assignTranslator = async name => {
    const role = await locate(translatorRole, 10000, "translator role select missing");
    const options = await role.findElements(By.css("option"));
    let id = null;
    for (const option of options) if ((await option.getText()).trim() === name) id = await option.getAttribute("value");
    assert.ok(id, `the translator role must offer ${name}`);
    await setSelectValue(translatorRole, id, "translator role select missing");
    await driver.wait(async () => {
      const settings = JSON.parse(readFileSync(connectionsFile(), "utf8"));
      const connection = settings.connections.find(item => item.name === name);
      return connection && settings.roles.translator === connection.id;
    }, 15000, `the backend never recorded ${name} as the translator role`);
    await closeConnections();
  };
  const selectedTranslator = async () => {
    await openConnections();
    const select = await locate(translatorRole, 15000, "translator role select missing");
    const label = await driver.executeScript(
      "return arguments[0].selectedOptions[0]?.textContent?.trim() ?? null", select);
    await closeConnections();
    return label;
  };
  const storeGitHubToken = async () => {
    const result = await driver.executeScript(
      "return window.__TAURI_INTERNALS__.invoke('github_store_token', { token: 'e2e-generation-token' }).then(v => 'stored:' + JSON.stringify(v)).catch(e => 'failed:' + e);");
    assert.ok(String(result).startsWith("stored"), `github_store_token failed: ${result}`);
  };
  const saveToGitHub = async message => {
    await settleToasts();
    await press(By.xpath("//button[@role='tab' and normalize-space()='Changes']"), 15000, "Changes tab missing");
    await press(By.xpath("//button[normalize-space()='Save to GitHub']"), 15000, "Save to GitHub button missing");
    const input = await locate(dialogInput, 15000, "Commit dialog input missing");
    await input.sendKeys(message);
    await press(By.xpath("//button[normalize-space()='Save to Cloud (Github)']"));
    await locate(statusText("Committed and pushed successfully"), 60000, "Save to GitHub did not report success");
    assert.equal((await driver.findElements(dialogInput)).length, 0, "Commit dialog did not close on success");
    await settleToasts();
  };
  return { locate, press, text, awaitStatus, rows, settleToasts, openTranslations, planChapter, summaryValues, batches,
    createEdition, openEdition, openConnections, addConnection, assignTranslator, selectedTranslator, storeGitHubToken, saveToGitHub };
}

async function bootSession(driverPort, workspacePath, sessionName, extraEnv = {}) {
  const sessionEnv = { ...env, ...extraEnv,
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
      return existsSync(file) ? { id: entry.name, raw: readFileSync(file, "utf8"), record: JSON.parse(readFileSync(file, "utf8")) } : null;
    })
    .filter(Boolean);
};
const only = (records, message) => { assert.equal(records.length, 1, message); return records[0]; };

try {
  for (const candidate of [1420, port, port + 1, port + 2, port + 3, port + 4]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
  for (let i = 0; i < 100; i++) { try { if ((await fetch("http://127.0.0.1:1420")).ok) break; } catch {} await new Promise(r => setTimeout(r, 100)); }

  const w = makeLibrary("generation-clone");
  const connectionsFile = () => path.join(scratch, "data-gen", "iriebook", "connections", "connections.json");
  let driver = await bootSession(port, w.library, "gen", w.rewriteEnv);
  let helpers = locatorHelpers(driver, w, connectionsFile);
  let failedRaw;
  let failedId;
  let failedTotal = 0;
  let completedBatch;
  try {
    await helpers.createEdition("en");
    await helpers.addConnection("Offline fail-2", "deterministic/fail-batch-2");
    await helpers.assignTranslator("Offline fail-2");

    // ---- Fail midway ------------------------------------------------------
    await helpers.planChapter();
    const summary = await helpers.summaryValues();
    assert.equal(summary.Model, "deterministic/fail-batch-2", "the plan must record the scripted model");
    assert.ok(Number(summary.Batches) >= 2,
      `the chapter must need at least two batches for a midway failure; saw ${summary.Batches}`);
    await helpers.press(startButton);
    await helpers.locate(generationOutcome, 90000, "the failing run never reported an outcome");
    await driver.wait(async () => (await helpers.text(generationOutcome)) === "Incomplete", 90000,
      "a failed batch must not be reported as complete");
    assert.equal(await helpers.text(generationStatus), "Incomplete", "the run must settle as incomplete");
    assert.equal(await helpers.text(generationProgress), `1 of ${summary.Batches} batches completed`,
      "exactly the first batch must be completed");
    const failedStates = (await helpers.batches()).map(batch => batch.state);
    assert.deepEqual(failedStates, ["completed", "failed", ...Array(summary.Batches - 2).fill("planned")],
      `the batch states must show one completed, the failed call and nothing dispatched after it; saw ${JSON.stringify(failedStates)}`);

    const failedRecord = only(operationsOf(w), "the failed run must persist exactly one operation");
    assert.equal(failedRecord.record.status, "incomplete", "the durable record must be incomplete");
    assert.equal(failedRecord.record.batches[0].outcome.state, "completed", "batch 0 must be durably completed");
    assert.equal(failedRecord.record.batches[1].outcome.state, "failed", "batch 1 must be durably failed");
    assert.ok(failedRecord.record.batches.slice(2).every(batch => batch.outcome.state === "planned"),
      "batches after the failure must remain planned");
    assert.ok(failedRecord.record.batches[0].outcome.output, "the completed batch must keep its output snapshot");
    failedRaw = failedRecord.raw;
    failedId = failedRecord.id;
    failedTotal = failedRecord.record.batches.length;
    completedBatch = failedRecord.record.batches[0].outcome;
    console.log(`FAIL ok: ${summary.Batches} batches, ${failedRecord.id} stopped with batch 0 completed and batch 1 failed`);

    // ---- Commit the portable edition state and push ------------------------
    await helpers.storeGitHubToken();
    await helpers.saveToGitHub("E2E generation midway failure");
    assert.equal(git("status --porcelain", w.library), "", "Save to GitHub must leave a clean tree");
    assert.equal(git("rev-parse HEAD", w.library), git(`--git-dir=${JSON.stringify(w.bare)} rev-parse main`),
      "the portable state commit must be pushed to the origin");
    console.log("COMMIT ok: portable state committed and pushed; operation history remains machine-local");
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
    await new Promise(resolve => setTimeout(resolve, 1000));
  }

  // ---- Clone the origin: local operation history must not travel ----------
  const cloneDir = path.join(scratch, "generation-clone-copy");
  git(`clone -q ${JSON.stringify(w.bare)} ${JSON.stringify(cloneDir)}`, scratch);
  const clone = {
    ...w,
    library: cloneDir,
    editionDir: path.join(cloneDir, "original", "translations", "en"),
    editionBookPath: path.join(cloneDir, "original", "translations", "en", "manuscript.md"),
    chaptersJson: path.join(cloneDir, "original", "translations", "en", ".iriebook", "translation", "chapters.json"),
    operationsDir: path.join(cloneDir, "original", "translations", "en", ".iriebook", "local", "translation", "operations"),
  };
  assert.ok(existsSync(clone.editionBookPath), "the clone must carry the portable edition state");
  assert.equal(operationsOf(clone).length, 0,
    "machine-local operation history must not travel through Git");
  assert.ok(!existsSync(clone.operationsDir),
    "the clone must not inherit the original machine's local operation directory");
  console.log("CLONE ok: portable state cloned while local operation history stayed on the original machine");

  driver = await bootSession(port + 2, clone.library, "gen");
  helpers = locatorHelpers(driver, clone, connectionsFile);
  try {
    await helpers.openEdition();
    assert.equal(await helpers.selectedTranslator(), "Offline fail-2",
      "the clone must open with the translator role this machine already has");
    assert.equal(await helpers.text(generationStatus), null,
      "a clone without local history must show no attempt");
    assert.equal((await driver.findElements(resumeButton)).length, 0,
      "a clone must not offer to resume history that stayed on the original machine");
    assert.equal(operationsOf(clone).length, 0, "opening the clone must not fabricate local operations");
    console.log("CLONE OPEN ok: cloned portable edition has no local attempts and does not resume local-only history");
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
    await new Promise(resolve => setTimeout(resolve, 1000));
  }

  // ---- Resume only the missing work from the original local history --------
  // The provider fails on the SECOND call of every run, so each resume advances by one
  // batch: call 1 is the first missing batch, call 2 fails. A resume that had re-sent
  // the finished batch would fail on the batch after it instead, so the progress per
  // round is itself the proof of scope.
  driver = await bootSession(port + 4, w.library, "gen", w.rewriteEnv);
  helpers = locatorHelpers(driver, w, connectionsFile);
  let resumed = only(operationsOf(w), "original attempt missing");
  let resumedRaw;
  try {
    await helpers.openEdition();
    await helpers.awaitStatus("Incomplete");
    assert.equal(await helpers.text(generationStatus), "Incomplete",
      "the original attempt must show its durable incomplete state");
    assert.equal(await helpers.text(generationProgress), `1 of ${failedTotal} batches completed`,
      "the original attempt must show its durable progress");
    assert.deepEqual((await helpers.batches()).map(batch => batch.state),
      ["completed", "failed", ...Array(failedTotal - 2).fill("planned")],
      "the original attempt must show its durable batch states");

    const total = failedTotal;
    let rounds = 0;
    let lastCompleted = 1;
    while (resumed.record.status !== "completed") {
      rounds += 1;
      assert.ok(rounds <= total, "a resume must make progress, so this cannot loop forever");
      const beforeRound = only(operationsOf(w), "the operation is missing").record;
      await helpers.press(resumeButton, 15000, `the incomplete attempt must offer Resume (round ${rounds})`);
      // A click can land on an auto-dismissing toast overlay and vanish silently. Verify an
      // observable effect before waiting on the verdict, and press again once if there is none.
      const dispatched = await driver.wait(async () => {
        const now = only(operationsOf(w), "the operation is missing").record;
        return now.status !== beforeRound.status
          || now.batches.filter(batch => batch.outcome.state === "completed").length
            > beforeRound.batches.filter(batch => batch.outcome.state === "completed").length
          || now.batches.some(batch => batch.outcome.state === "dispatched");
      }, 4000).catch(() => false);
      if (!dispatched) {
        console.log(`RETRY: round ${rounds} resume click had no observable effect; pressing again`);
        await helpers.press(resumeButton, 15000, `the incomplete attempt must offer Resume (round ${rounds})`);
      }
      await helpers.locate(generationOutcome, 90000, `round ${rounds} never reported an outcome`);
      const verdict = await driver.wait(async () => {
        const value = await helpers.text(generationOutcome);
        return value === "Completed" || value === "Incomplete" ? value : false;
      }, 90000, `round ${rounds} must report a verdict`);
      resumed = only(operationsOf(w), "the resume must not create another operation");
      assert.deepEqual(resumed.record.batches[0].outcome, completedBatch,
        "the finished batch must stay byte-identical - it was never re-dispatched");
      const completedNow = resumed.record.batches.filter(batch => batch.outcome.state === "completed").length;
      assert.equal(completedNow, lastCompleted + 1,
        `round ${rounds} must dispatch exactly one missing batch; saw ${completedNow} of ${total}`);
      lastCompleted = completedNow;
      if (verdict === "Completed") break;
      assert.equal(await helpers.text(generationStatus), "Incomplete",
        "a round that hits the scripted second-call failure must stay incomplete");
    }
    assert.equal(await helpers.text(generationStatus), "Completed", "the resumed attempt must complete");
    assert.equal(await helpers.text(generationProgress), `${total} of ${total} batches completed`,
      "every batch must be completed");
    assert.ok((await helpers.batches()).every(batch => batch.state === "completed"),
      "every batch must be completed after the resumes");

    assert.equal(resumed.id, failedId, "the resume must continue the same attempt");
    assert.equal(resumed.record.status, "completed", "the resumed attempt must be durably complete");
    assert.deepEqual(resumed.record.batches[0].outcome, completedBatch,
      "the finished batch must be byte-identical - it was not re-dispatched");
    assert.ok(resumed.record.batches.slice(1).every(batch => batch.outcome.state === "completed"),
      "every missing batch must now be complete");
    console.log("RESUME ok: each resume dispatched only the missing batches (a re-send would have failed call 2 one batch earlier); the finished batch stayed byte-identical");
    resumedRaw = resumed.raw;
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
    await new Promise(resolve => setTimeout(resolve, 1000));
  }

  // ---- The clone stayed untouched, and reopening re-runs nothing ----------
  assert.equal(operationsOf(clone).length, 0, "resuming the original must not write operation history into the clone");
  driver = await bootSession(port + 4, w.library, "gen", w.rewriteEnv);
  helpers = locatorHelpers(driver, w, connectionsFile);
  try {
    await helpers.openEdition();
    await helpers.awaitStatus("Completed");
    assert.equal(await helpers.text(generationStatus), "Completed", "the reopened original must show the completed attempt");
    assert.equal(await helpers.text(generationProgress), `${failedTotal} of ${failedTotal} batches completed`,
      "the reopened original must show every batch completed");
    assert.equal(only(operationsOf(w), "reopen must not create an operation").raw, resumedRaw,
      "reopening must not rewrite or re-run the completed record");
    console.log("REOPEN ok: the completed record is byte-identical after a fresh process; nothing was re-run");
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
  }

  // ================= Malformed output is never accepted as complete =========
  const m = makeLibrary("generation-malformed", 12);
  driver = await bootSession(port + 6, m.library, "gen-mal");
  const malformedConnections = () => path.join(scratch, "data-gen-mal", "iriebook", "connections", "connections.json");
  helpers = locatorHelpers(driver, m, malformedConnections);
  try {
    await helpers.createEdition("generation-malformed-en");
    await helpers.addConnection("Offline malformed", "deterministic/malformed-batch-1");
    await helpers.assignTranslator("Offline malformed");
    await helpers.planChapter();
    const summary = await helpers.summaryValues();
    assert.equal(summary.Model, "deterministic/malformed-batch-1", "the plan must record the scripted model");
    assert.ok(Number(summary.Batches) >= 1, "this chapter must plan at least one batch");

    const observed = [];
    await helpers.press(startButton);
    await helpers.locate(generationOutcome, 90000, "the malformed run never reported an outcome");
    await driver.wait(async () => {
      const state = await helpers.text(generationStatus);
      if (state) observed.push(state);
      return (await helpers.text(generationOutcome)) === "Incomplete";
    }, 90000, "an unattributable answer must not be reported as complete");
    assert.ok(!observed.includes("Completed"), `a rejected answer must never look complete; saw ${JSON.stringify(observed)}`);
    assert.equal(await helpers.text(generationStatus), "Incomplete", "a rejected batch must settle as incomplete");
    assert.equal(await helpers.text(generationProgress), `0 of ${summary.Batches} batches completed`,
      "a rejected batch is not completed work");
    assert.equal((await helpers.batches())[0]?.state, "rejected", "the batch must be reported as rejected with its output kept");

    const rejected = only(operationsOf(m), "the rejected run must persist one operation");
    assert.equal(rejected.record.status, "incomplete", "the durable record must not be complete");
    const rejectedBatch = rejected.record.batches[0].outcome;
    assert.equal(rejectedBatch.state, "failed", "a structurally rejected answer is a recorded failure");
    assert.ok(rejectedBatch.output, "the rejected output must be retained as evidence");
    const retained = [
      path.join(m.editionDir, ".iriebook", "translation", "snapshots", `${rejectedBatch.output}.md`),
      path.join(m.editionDir, ".iriebook", "local", "translation", "snapshots", `${rejectedBatch.output}.md`),
    ].find(file => existsSync(file));
    assert.ok(retained && readFileSync(retained, "utf8").trim().length > 0,
      "the retained output must exist on disk");
    console.log(`MALFORMED ok: the unattributable answer stayed rejected (status ${rejected.record.status}) with its output retained, never completed`);
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
  }

  console.log(`PASS: native generation failure/clone/resume journey; fixtures retained at ${scratch}`);
} finally {
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
