#!/usr/bin/env node
// Native M3 kill/acknowledgement journey at 84e8313 (production 4061e5d). Bounded
// evidence, not a seal.
//
// The only question this journey asks is the one a crash raises: when the process dies
// with a request in flight, what does the next process believe, and can a human be
// charged twice by resuming?
//
// 1. A slow run (deterministic/slow, 1.5s per call) is dispatched on a chapter planned
//    into several batches. While batch 1 is in flight the app is SIGKILLed.
// 2. The crash is durable: on disk the finished batch keeps its output, the in-flight
//    batch stays `dispatched`, its write-ahead marker survives, and no settle was
//    invented by the dead process.
// 3. A fresh process recovers on load: the batch is disclosed as `outcome_unknown`, the
//    marker is consumed, the status is Incomplete, and the acknowledgement control is
//    live WITHOUT a manual reload.
// 4. The unknown batch is not resendable: the run control reports Waiting for
//    acknowledgement and writes nothing.
// 5. After acknowledgement the resume dispatches only the missing batches. The
//    completed count is sampled throughout and never decreases, so a finished batch was
//    never re-dispatched; the first batch's outcome stays byte-identical and the
//    acknowledgement record is cleared by the retry.
// 6. A third process reopens the completed record byte-identically.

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

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-generation-kill-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.GENERATION_KILL_DRIVER_PORT || 9761);
const env = { ...process.env, TMPDIR: tmpDir,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

/** Kill the real app process the way a crash would, by pid, never by name guessing. */
function killApp() {
  const pids = execSync('pgrep -f "target/debug/iriebook-tauri-ui$" || true', { encoding: "utf8" })
    .trim().split("\n").filter(Boolean);
  assert.ok(pids.length > 0, "the app process was not found to kill");
  for (const pid of pids) process.kill(Number(pid), "SIGKILL");
  return pids;
}

function makeLibrary(name, paragraphCount) {
  const library = path.join(scratch, name);
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  const paragraphs = [];
  for (let index = 0; index < paragraphCount; index++) {
    paragraphs.push(`Paragraph ${index + 1}. ${"Source sentence for the batching budget. ".repeat(6)}`);
  }
  writeFileSync(path.join(originalDir, "novel.md"), `## Chapter One\n${paragraphs.join("\n\n")}\n`);
  writeFileSync(path.join(originalDir, "metadata.yaml"), `title: ${name} title\nauthor: Test Author\nlanguage: ro\n`);
  const editionDir = path.join(originalDir, "translations", "en");
  return { library, editionDir,
    editionBookPath: path.join(editionDir, "manuscript.md"),
    chaptersJson: path.join(editionDir, ".iriebook", "translation", "chapters.json"),
    operationsDir: path.join(editionDir, ".iriebook", "local", "translation", "operations") };
}

const generationSection = By.css("[data-testid='generation-section']");
const planButton = By.xpath("//button[@aria-label='Prepare translation']");
const startButton = By.xpath("//button[@aria-label='Translate this chapter']");
const resumeButton = By.xpath("//button[@aria-label='Continue translation']");
const acknowledgeButton = By.xpath("//button[normalize-space()='I understand these may have been billed']");
const nameInput = By.xpath("//input[@aria-label='Name']");
const kindSelect = By.xpath("//select[@aria-label='Kind']");
const modelInput = By.xpath("//input[@aria-label='Model']");
const contextWindowInput = By.xpath("//input[@aria-label='Context window (tokens)']");
const saveConnection = By.xpath("//button[normalize-space()='Save connection']");
const translatorRole = By.xpath("//select[@aria-label='Translator']");
const generationStatus = By.css("[data-testid='generation-status']");
const generationProgress = By.css("[data-testid='generation-progress']");
const generationOutcome = By.css("[data-testid='generation-outcome']");
const planSummary = By.css("[data-testid='plan-summary']");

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
  const rows = async () => {
    try { return (await driver.findElements(By.css("li[data-testid='book-item']"))).length; } catch { return -1; }
  };
  const settleToasts = async () => {
    for (let i = 0; i < 100; i++) {
      if ((await driver.findElements(By.css("li[data-sonner-toast]"))).length === 0) return;
      await sleep(100);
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
      state: await item.getAttribute("data-batch-state") });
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
      return saved && saved.kind === "deterministic" && saved.model === expectedModel && saved.context_window === 8192;
    }, 15000, `the saved connection ${name} was not persisted as a deterministic ${expectedModel} with a declared window`);
    return expectedModel;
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
  return { locate, press, text, rows, settleToasts, openTranslations, planChapter, summaryValues, batches,
    createEdition, openEdition, openConnections, openAdvanced, addConnection, assignTranslator };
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
    await sleep(100);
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
      const marker = path.join(workspace.operationsDir, entry.name, "pending-dispatch.json");
      return existsSync(file) ? { id: entry.name, marker, raw: readFileSync(file, "utf8"), record: JSON.parse(readFileSync(file, "utf8")) } : null;
    })
    .filter(Boolean);
};
const only = (records, message) => { assert.equal(records.length, 1, message); return records[0]; };
/** Nothing a journey produces may carry credential material. */
function assertNoCredentialFragments(label, text) {
  for (const pattern of [/Bearer\s/i, /Authorization:/i, /sk-[A-Za-z0-9]{8,}/, /api[_-]?key\s*[=:]/i]) {
    assert.ok(!pattern.test(text), `${label} must not contain credential-like text (matched ${pattern})`);
  }
}
const snapshotTexts = workspace => {
  const folders = [
    path.join(workspace.editionDir, ".iriebook", "translation", "snapshots"),
    path.join(workspace.editionDir, ".iriebook", "local", "translation", "snapshots"),
  ];
  return folders.flatMap(folder => existsSync(folder)
    ? readdirSync(folder).map(name => readFileSync(path.join(folder, name), "utf8")) : []);
};
const completedCount = record => record.batches.filter(batch => batch.outcome.state === "completed").length;
async function waitUntil(check, timeoutMs, message, interval = 100) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const value = await check();
    if (value) return value;
    await sleep(interval);
  }
  assert.fail(message);
}

try {
  for (const candidate of [1420, port, port + 1, port + 2, port + 3, port + 4]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
  for (let i = 0; i < 100; i++) { try { if ((await fetch("http://127.0.0.1:1420")).ok) break; } catch {} await sleep(100); }

  const w = makeLibrary("generation-kill", 40);
  const connectionsFile = () => path.join(scratch, "data-gen", "iriebook", "connections", "connections.json");
  let driver = await bootSession(port, w.library, "gen");
  let helpers = locatorHelpers(driver, w, connectionsFile);
  let total = 0;
  let batchOneOutcome;
  let crashRaw;
  let finishedRaw;
  try {
    await helpers.createEdition("generation-kill-en");
    await helpers.addConnection("Offline slow", "deterministic/slow");
    await helpers.addConnection("Offline fail-2", "deterministic/fail-batch-2");
    await helpers.assignTranslator("Offline slow");
    await helpers.planChapter();
    const summary = await helpers.summaryValues();
    total = Number(summary.Batches);
    assert.ok(total >= 3, `the kill slice needs at least three batches so one is in flight; saw ${total}`);

    // ---- Kill the process while a batch is in flight -----------------------
    await helpers.press(startButton);
    await waitUntil(() => {
      const record = only(operationsOf(w), "the running operation is missing").record;
      return record.batches[0].outcome.state === "completed" && record.batches[1].outcome.state === "dispatched";
    }, 30000, "the run never reached a completed batch with the next one in flight");
    const beforeKill = only(operationsOf(w), "the running operation is missing");
    assert.ok(existsSync(beforeKill.marker), "an in-flight dispatch must have its write-ahead marker on disk");
    killApp();
    await sleep(1500);

    // The dead process must not have invented a settle: the durable record still says
    // running, keeps the finished output, and keeps the in-flight dispatch + marker.
    const crashed = only(operationsOf(w), "the crashed operation is missing");
    assert.equal(crashed.raw, beforeKill.raw, "the killed process must not rewrite the record after the kill");
    assert.equal(crashed.record.status, "running", "a killed run must stay running on disk until a process recovers it");
    assert.equal(crashed.record.batches[0].outcome.state, "completed", "the finished batch must survive the crash");
    assert.equal(crashed.record.batches[1].outcome.state, "dispatched", "the in-flight batch must stay dispatched, not invented");
    assert.ok(existsSync(crashed.marker), "the in-flight write-ahead marker must survive the crash");
    batchOneOutcome = crashed.record.batches[0].outcome;
    crashRaw = crashed.raw;
    console.log(`KILL ok: SIGKILL during batch ${2} of ${total} left batch 1 completed, batch 2 dispatched and its marker intact`);
  } finally {
    try { await driver.quit(); } catch { /* session died with the app */ }
    driver = null;
    await sleep(1500);
  }

  // ---- A fresh process recovers the abandoned dispatch --------------------
  driver = await bootSession(port + 2, w.library, "gen");
  helpers = locatorHelpers(driver, w, connectionsFile);
  try {
    await helpers.openEdition();
    // Recovery belongs to the load: no reload, no extra click.
    await helpers.locate(acknowledgeButton, 30000, "the restarted panel must demand acknowledgement without a reload");
    assert.equal(await helpers.text(generationStatus), "Incomplete", "the recovered run must be incomplete");
    assert.equal(await helpers.text(generationProgress), `1 of ${total} batches completed`,
      "the recovered run must keep the finished batch's progress");
    const recoveredBatches = (await helpers.batches()).map(batch => batch.state);
    assert.equal(recoveredBatches[0], "completed", `batch 0 must stay completed; saw ${JSON.stringify(recoveredBatches)}`);
    assert.equal(recoveredBatches[1], "outcome_unknown",
      `the abandoned dispatch must be disclosed as unknown on load; saw ${JSON.stringify(recoveredBatches)}`);

    const recovered = only(operationsOf(w), "the recovered operation is missing");
    assert.equal(recovered.record.status, "incomplete", "recovery must settle the bulk status");
    assert.equal(recovered.record.batches[1].outcome.state, "outcome_unknown", "the durable batch must be unknown");
    assert.deepEqual(recovered.record.batches[0].outcome, batchOneOutcome,
      "the finished batch must be byte-identical after recovery");
    assert.ok(!existsSync(recovered.marker), "recovery must consume the marker it disclosed");
    assert.ok(recovered.raw !== crashRaw, "recovery must write the disclosure it just made");
    console.log("RECOVER ok: a fresh process disclosed the abandoned dispatch as outcome-unknown on load and kept the finished output");

    // ---- Not resendable before acknowledgement ----------------------------
    // A fresh process has no preview, so the offered control is Resume; it must trip the
    // gate rather than dispatch the unknown batch.
    const beforeGate = recovered.raw;
    await helpers.press(resumeButton, 15000, "the recovered attempt must offer Resume");
    const gateSeen = await driver.wait(async () => (await helpers.text(generationOutcome)) === "Waiting for acknowledgement",
      6000).catch(() => false);
    if (!gateSeen) {
      console.log("RETRY: the gate click had no observable effect; pressing again");
      await helpers.press(resumeButton, 15000, "the recovered attempt must offer Resume");
    }
    await helpers.locate(generationOutcome, 30000, "the run control must report a verdict");
    await driver.wait(async () => (await helpers.text(generationOutcome)) === "Waiting for acknowledgement",
      30000, "an unknown batch must demand acknowledgement instead of running");
    assert.equal(only(operationsOf(w), "the operation is missing").raw, beforeGate,
      "an unacknowledged attempt must not dispatch anything");
    console.log("GATE ok: the unknown batch is not resendable without acknowledgement");

    // ---- Acknowledge, then resume only the missing work -------------------
    await helpers.press(acknowledgeButton, 15000, "the acknowledgement control must be offered");
    await waitUntil(() => only(operationsOf(w), "the operation is missing").record.acknowledged_unknown.includes(1),
      15000, "the acknowledgement was not recorded");
    const acknowledged = only(operationsOf(w), "the operation is missing");
    assert.equal(acknowledged.record.batches[1].outcome.state, "outcome_unknown",
      "acknowledging must not dispatch or resolve the batch by itself");

    // The resume runs with a connection that fails on the SECOND call of any run, so the
    // dispatch scope is provable behaviourally: if the finished batch had been re-sent,
    // the second call would fail on the next batch and it could not complete.
    await helpers.openConnections();
    await helpers.assignTranslator("Offline fail-2");
    const samples = [completedCount(acknowledged.record)];
    let sampling = true;
    const sampler = (async () => {
      while (sampling) {
        try {
          const record = operationsOf(w)[0];
          if (record) samples.push(completedCount(record.record));
        } catch { /* a transient read during a write */ }
        await sleep(150);
      }
    })();
    let rounds = 0;
    let lastCompleted = 1;
    while (true) {
      rounds += 1;
      assert.ok(rounds <= total, "a resume must make progress, so this cannot loop forever");
      const beforeRound = only(operationsOf(w), "the operation is missing").record;
      await helpers.press(resumeButton, 15000, `an acknowledged attempt must offer Resume (round ${rounds})`);
      const dispatched = await driver.wait(async () => {
        const now = only(operationsOf(w), "the operation is missing").record;
        return now.status !== beforeRound.status
          || now.batches.filter(batch => batch.outcome.state === "completed").length
            > beforeRound.batches.filter(batch => batch.outcome.state === "completed").length
          || now.batches.some(batch => batch.outcome.state === "dispatched");
      }, 4000).catch(() => false);
      if (!dispatched) {
        console.log(`RETRY: round ${rounds} resume click had no observable effect; pressing again`);
        await helpers.press(resumeButton, 15000, `an acknowledged attempt must offer Resume (round ${rounds})`);
      }
      await helpers.locate(generationOutcome, 60000, `round ${rounds} must report a verdict`);
      const verdict = await driver.wait(async () => {
        const value = await helpers.text(generationOutcome);
        return value === "Completed" || value === "Incomplete" ? value : false;
      }, 60000, `round ${rounds} must report a verdict`);
      const record = only(operationsOf(w), "the operation is missing");
      assert.deepEqual(record.record.batches[0].outcome, batchOneOutcome,
        "the finished batch must stay byte-identical - it was never re-dispatched");
      const completedNow = completedCount(record.record);
      assert.equal(completedNow, lastCompleted + 1,
        `round ${rounds} must dispatch exactly one missing batch; saw ${completedNow} of ${total}`);
      lastCompleted = completedNow;
      if (verdict === "Completed") break;
      assert.equal(await helpers.text(generationStatus), "Incomplete",
        "a round that hits the scripted second-call failure must stay incomplete");
    }
    sampling = false;
    await sampler;

    for (let index = 1; index < samples.length; index++) {
      assert.ok(samples[index] >= samples[index - 1],
        `the completed count must never fall during a resume (a re-dispatch would); saw ${JSON.stringify(samples)}`);
    }
    assert.equal(await helpers.text(generationProgress), `${total} of ${total} batches completed`,
      "every batch must be completed after the acknowledged resume");
    const finished = only(operationsOf(w), "the finished operation is missing");
    assert.equal(finished.record.status, "completed", "the resumed attempt must be durably complete");
    assert.deepEqual(finished.record.batches[0].outcome, batchOneOutcome,
      "the finished batch must stay byte-identical - it was never re-dispatched");
    assert.deepEqual(finished.record.acknowledged_unknown, [],
      "the retry must clear the acknowledgement it consumed");
    finishedRaw = finished.raw;
    const settingsText = readFileSync(connectionsFile(), "utf8");
    const panelText = await driver.executeScript(
      "const s=document.querySelector(\"[data-testid='generation-section']\"); return s ? s.innerText : ''");
    assertNoCredentialFragments("the connection settings", settingsText);
    assertNoCredentialFragments("the operation record", finished.raw);
    assertNoCredentialFragments("the panel", panelText);
    for (const text of snapshotTexts(w)) assertNoCredentialFragments("a retained snapshot", text);
    assert.ok(!/"(secret|credential|token|api_?key)"\s*:\s*"[^"]+"/i.test(settingsText),
      "no stored credential may be present in the machine-local settings");
    await helpers.openConnections();
    const credentialTexts = await driver.findElements(By.css("[data-testid^='credential-']"));
    assert.ok(credentialTexts.length >= 1, "each connection must report its credential state");
    for (const element of credentialTexts) {
      assert.equal((await element.getText()).trim(), "No credential stored",
        "every connection must report its credential as absent");
    }
    console.log("RESUME ok: after acknowledgement only the missing batches were dispatched; the finished batch and its output never changed");
    console.log("CREDENTIALS ok: no credential was stored and no credential-like text appears in settings, records, snapshots or the panel");
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
    await sleep(1000);
  }

  // ---- Nothing is re-run by a third process -------------------------------
  driver = await bootSession(port + 4, w.library, "gen");
  helpers = locatorHelpers(driver, w, connectionsFile);
  try {
    await helpers.openEdition();
    assert.equal(await helpers.text(generationStatus), "Completed", "the reopened attempt must be completed");
    assert.equal(await helpers.text(generationProgress), `${total} of ${total} batches completed`,
      "the reopened attempt must show every batch completed");
    const reopened = only(operationsOf(w), "the reopened operation is missing");
    assert.equal(reopened.record.status, "completed", "the reopened record must stay completed");
    assert.equal(reopened.raw, finishedRaw,
      "a third process must not rewrite the completed record");
    console.log("REOPEN ok: a third process shows the completed attempt without rewriting or re-running it");
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
  }

  console.log(`PASS: native generation kill/acknowledgement journey; fixtures retained at ${scratch}`);
} finally {
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
