#!/usr/bin/env node
// Native M3.8 readiness journey at 30693b0: one durable-record journey plus the two
// cheap assertions the handoff asked for (per-chapter isolation and Stop under a live
// run). This is not a milestone seal.
//
// The deterministic connection echoes the prompt, and that echo happens to parse as
// valid frames, so a completed run contains the SOURCE text. This journey therefore
// asserts plumbing, durability, provenance, isolation and stoppability ONLY - never
// that any wording was translated.
//
// 1. Surfaces: the per-chapter generation section, the once-per-tab connections
//    disclosure and the accessible control names are reachable and enabled/disabled
//    as documented.
// 2. Planning before a translator role exists is refused with a visible alert and
//    persists no record.
// 3. A deterministic/echo connection saves, reports its credential as absent (not
//    unavailable), and is assigned as Translator.
// 4. Plan shows the bounded summary with deterministic provenance; Translate
//    completes every batch and each leaves its output snapshot on disk.
// 5. Isolation: a chapter-two panel shows no attempt while only chapter one was
//    planned, and the record's chapter id is the join key.
// 6. Stop: with a deterministic/slow run in flight, Stop stays enabled while Plan,
//    Translate and Regenerate are disabled, and stopping settles the record without
//    ever claiming completion.
// 7. A fresh process reopens the edition and shows both attempts from disk with the
//    same states, counts and batch states, and both records byte-identical.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, Select, until } from "selenium-webdriver";
import { closeSettings, openConnections as openSettingsConnections } from "./e2e-translation-settings.js";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition } from "./e2e-translation-creation.js";
import { openTool } from "./e2e-translation-layout.js";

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

/** A library with two source chapters; no repository work is needed for this journey. */
function makeLibrary(name) {
  const library = path.join(scratch, name);
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  writeFileSync(path.join(originalDir, "novel.md"),
    "## Chapter One\nFirst source paragraph.\n\nSecond source paragraph.\n\n## Chapter Two\nThird source paragraph.\n\n## Chapter Three\nFourth source paragraph.\n\n## Chapter Four\nFifth source paragraph.\n");
  writeFileSync(path.join(originalDir, "metadata.yaml"), `title: ${name} title\nauthor: Test Author\nlanguage: ro\n`);
  const editionDir = path.join(originalDir, "translations", "en");
  return { library, editionDir,
    editionBookPath: path.join(editionDir, "manuscript.md"),
    chaptersJson: path.join(editionDir, ".iriebook", "translation", "chapters.json"),
    operationsDir: path.join(editionDir, ".iriebook", "local", "translation", "operations") };
}

const workspaceSection = By.css("section[aria-label='Bilingual editorial workspace']");
const generationSection = By.css("[data-testid='generation-section']");
const planButton = By.xpath("//button[@aria-label='Prepare translation']");
const startButton = By.xpath("//button[@aria-label='Translate this chapter']");
const stopButton = By.xpath("//button[@aria-label='Stop']");
const regenerateButton = By.xpath("//button[@aria-label='Start a new translation attempt']");
const nameInput = By.xpath("//input[@aria-label='Name']");
const kindSelect = By.xpath("//select[@aria-label='Kind']");
const modelInput = By.xpath("//input[@aria-label='Model']");
const contextWindowInput = By.xpath("//input[@aria-label='Context window (tokens)']");
const saveConnection = By.xpath("//button[normalize-space()='Save connection']");
const translatorRole = By.xpath("//select[@aria-label='Translator']");
const planSummary = By.css("[data-testid='plan-summary']");
const generationStatus = By.css("[data-testid='generation-status']");
const generationProgress = By.css("[data-testid='generation-progress']");
const generationAttempt = By.css("[data-testid='generation-attempt']");
const generationOutcome = By.css("[data-testid='generation-outcome']");

function locatorHelpers(driver, connectionsFile) {
  const locate = (loc, t = 15000, m) => driver.wait(until.elementLocated(loc), t, m ?? `Element not found: ${loc}`);
  // A toast or a scrolled edge can make a located control momentarily
  // uninteractable; scroll it into view and fall back to a synthetic click
  // rather than failing the journey on presentation timing.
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
      await new Promise(resolve => setTimeout(resolve, 100));
    }
  };
  const waitWorkspaceVisible = () => driver.wait(async () => driver.executeScript(
    "const sections = document.querySelectorAll(\"section[aria-label='Bilingual editorial workspace']\"); return [...sections].some(s => !!s.offsetParent);"),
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
  /** Batch rows carry their exact durable state, so no substring matching is needed. */
  const batches = async () => {
    const items = await driver.findElements(By.css("li[data-testid^='batch-']"));
    const out = [];
    for (const item of items) {
      out.push({ index: (await item.getAttribute("data-testid")).replace("batch-", ""),
        state: await item.getAttribute("data-batch-state"), label: (await item.getText()).trim() });
    }
    return out;
  };
  const createEdition = async (workspace, folderName) => {
    await createTranslationEdition(driver, { name: "Generation", folder: folderName });
    await driver.wait(async () => (await rows()) === 2, 20000, "Edition row did not appear");
    await press(By.xpath(`//li[@data-book-path='${workspace.editionBookPath}']//div[contains(@class,'font-medium')]`));
    await openTranslations();
    await press(By.xpath("//button[starts-with(@data-testid,'chapter-') and @aria-label='Chapter One']"), 20000, "Chapter One button missing");
    await openTool(driver, "Translate");
    await driver.wait(async () => existsSync(workspace.chaptersJson), 10000, "editorial state not initialized");
  };
  const openEdition = async workspace => {
    await settleToasts();
    await press(By.xpath("//button[@role='tab' and normalize-space()='Books']"));
    await press(By.xpath(`//li[@data-book-path='${workspace.editionBookPath}']//div[contains(@class,'font-medium')]`));
    await openTranslations();
    await press(By.xpath("//button[starts-with(@data-testid,'chapter-') and @aria-label='Chapter One']"), 20000, "Chapter One button missing");
    await openTool(driver, "Translate");
    await locate(generationSection, 20000, "generation section missing");
  };
  const chapterIds = workspace => JSON.parse(readFileSync(workspace.chaptersJson, "utf8")).chapters.map(chapter => chapter.id);
  const selectChapter = async id => {
    await press(By.css(`[data-testid='chapter-${id}']`));
    await locate(generationSection, 15000);
  };
  // A native <select> popup is not operable through WebKitWebDriver: clicking an
  // option sometimes never fires the change event, so the controlled draft keeps the
  // previous value. Drive the element's own change event instead, then verify the
  // committed value. This is an environment limit, not a product bypass.
  const setSelectValue = async (loc, value, m) => {
    const element = await locate(loc, 10000, m);
    await driver.executeScript(
      "const s=arguments[0]; s.value=arguments[1];"
      + "s.dispatchEvent(new Event('input',{bubbles:true}));"
      + "s.dispatchEvent(new Event('change',{bubbles:true}));", element, value);
    await driver.wait(async () => (await element.getAttribute("value")) === value, 5000,
      `${m ?? "select"} never took ${value}`);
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
  /** Add a deterministic connection; returns its row testid and credential text. */
  const addConnection = async (name, model, expectedModel = model) => {
    await openConnections();
    await (await locate(nameInput, 10000, "connection name input missing")).sendKeys(name);
    await setSelectValue(kindSelect, "deterministic", "connection kind select missing");
    if (model) await (await locate(modelInput, 10000, "connection model input missing")).sendKeys(model);
    await openAdvanced();
    await (await locate(contextWindowInput, 10000, "context window input missing")).sendKeys("8192");
    await settleToasts();
    await press(saveConnection, 10000, "Save connection button missing");
    await driver.wait(async () => (await driver.findElements(By.xpath(`//strong[normalize-space()='${name}']`))).length === 1,
      15000, `saved connection ${name} never appeared in the list`);
    await driver.wait(async () => {
      const settings = JSON.parse(readFileSync(connectionsFile(), "utf8"));
      const saved = settings.connections.find(item => item.name === name);
      return saved && saved.kind === "deterministic" && saved.model === model && saved.context_window === 8192;
    }, 10000, `the saved connection ${name} was not persisted as a deterministic ${model}`);
    const row = await locate(By.xpath(`//li[.//strong[normalize-space()='${name}']]`), 10000, `connection row ${name} missing`);
    const rowTestId = await row.getAttribute("data-testid");
    const credential = (await (await row.findElement(By.css("[data-testid^='credential-']"))).getText()).trim();
    return { rowTestId, credential };
  };
  const assignTranslator = async name => {
    const role = await locate(translatorRole, 10000, "translator role select missing");
    const options = await role.findElements(By.css("option"));
    let id = null;
    for (const option of options) if ((await option.getText()).trim() === name) id = await option.getAttribute("value");
    assert.ok(id, `the translator role must offer ${name}`);
    await setSelectValue(translatorRole, id, "translator role select missing");
    await driver.wait(async () => (await driver.executeScript(
      "return arguments[0].selectedOptions[0]?.textContent?.trim()", await locate(translatorRole))) === name,
      10000, `translator role was not assigned to ${name}`);
    // The role select reflects the backend's view, so this is durable state, not local state.
    await driver.wait(async () => {
      const settings = JSON.parse(readFileSync(connectionsFile(), "utf8"));
      const connection = settings.connections.find(item => item.name === name);
      return connection && settings.roles.translator === connection.id;
    }, 10000, `the backend never recorded ${name} as the translator role`);
    await closeConnections();
  };
  return { locate, press, text, rows, settleToasts, waitWorkspaceVisible, openTranslations, planChapter, summaryValues, batches,
    createEdition, openEdition, chapterIds, selectChapter, openConnections, addConnection, assignTranslator,
    setSelectValue };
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
      const marker = path.join(workspace.operationsDir, entry.name, "pending-dispatch.json");
      return existsSync(file)
        ? { id: entry.name, file, marker, raw: readFileSync(file, "utf8"), record: JSON.parse(readFileSync(file, "utf8")) }
        : null;
    })
    .filter(Boolean);
};
const forChapter = (records, chapterId) => records.find(record => record.record.chapter === chapterId) ?? null;
const checkpointRevision = workspace => {
  const dir = path.join(path.dirname(workspace.chaptersJson), "drafts");
  const [name] = readdirSync(dir).filter(file => file.endsWith(".json"));
  return JSON.parse(readFileSync(path.join(dir, name), "utf8")).revision;
};
const snapshotCount = workspace => {
  const dirs = [
    path.join(workspace.editionDir, ".iriebook", "translation", "snapshots"),
    path.join(workspace.editionDir, ".iriebook", "local", "translation", "snapshots"),
  ];
  return dirs.reduce((total, dir) => total + (existsSync(dir) ? readdirSync(dir).length : 0), 0);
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
  const otherLibrary = path.join(scratch, "generation-other");
  mkdirSync(path.join(otherLibrary, "original"), { recursive: true });
  writeFileSync(path.join(otherLibrary, "original", "novel.md"), "## Other One\nOther source paragraph.\n");
  writeFileSync(path.join(otherLibrary, "original", "metadata.yaml"), "title: other title\nauthor: Test Author\nlanguage: ro\n");
  let driver = await bootSession(port, w.library, "gen-a");
  let helpers = locatorHelpers(driver, () => path.join(scratch, "data-gen-a", "iriebook", "connections", "connections.json"));
  let chapterOne;
  let chapterTwo;
  let chapterThree;
  let chapterFour;
  let detachedRaw;
  let detachedProgress;
  let switchRaw;
  let switchProgress;
  let completedState;
  let completedProgress;
  let stoppedState = null;
  let stoppedProgress = null;
  let completedRaw;
  let stoppedRaw;
  try {
    await helpers.createEdition(w, "generation-a-en");
    [chapterOne, chapterTwo, chapterThree, chapterFour] = helpers.chapterIds(w);
    assert.ok(chapterOne && chapterTwo && chapterThree && chapterFour, "the edition must expose four chapters");

    // ---- Surfaces are locatable --------------------------------------------
    await helpers.locate(generationSection, 15000, "per-chapter generation section missing");
    assert.ok(await (await helpers.locate(planButton)).isEnabled(), "Plan must start enabled for a loaded chapter");
    assert.ok(!(await (await helpers.locate(startButton)).isEnabled()), "Translate must stay disabled before a plan exists");
    await helpers.locate(By.css("[aria-label='Translation settings']"), 10000, "translation settings trigger missing");
    console.log("SURFACES ok: generation section and connections disclosure are reachable by testid");

    // ---- Planning without a translator connection is refused ---------------
    await helpers.press(planButton);
    const refusal = await helpers.locate(By.css("[data-testid='generation-section'] p[role='alert']"), 15000,
      "planning without a translator connection must surface an alert");
    const refusalText = (await refusal.getText()).trim();
    assert.ok(refusalText.toLowerCase().includes("translator connection"),
      `the pre-connection refusal must name the missing role; saw: ${refusalText}`);
    assert.equal(operationsOf(w).length, 0, "a refused plan must persist no operation record");
    console.log("REFUSAL ok: planning before a translator role exists is refused and persists nothing");

    // ---- Configure the deterministic connection ---------------------------
    const echo = await helpers.addConnection("Offline echo", "deterministic/echo");
    assert.ok(/^connection-/.test(echo.rowTestId ?? ""), `connection rows must carry a stable testid; saw ${echo.rowTestId}`);
    assert.equal(echo.credential, "No credential stored",
      "the deterministic kind needs no credential, so absence must be reported as absence");
    await helpers.assignTranslator("Offline echo");
    console.log("CONNECTION ok: deterministic connection saved with an addressable row, credential absent, translator assigned");

    // ---- Plan and run chapter one -----------------------------------------
    await helpers.planChapter();
    const summary = await helpers.summaryValues();
    assert.equal(summary.Provider, "deterministic", "the plan must name the deterministic provider");
    assert.equal(summary.Model, "deterministic/echo", "the plan must name the configured model");
    assert.ok(Number(summary.Batches) >= 1, `the plan must bound the chapter into batches; saw ${summary.Batches}`);
    assert.equal(await helpers.text(generationStatus), "Planned", "the planned state must be shown alone");
    assert.equal(await helpers.text(generationProgress), `0 of ${summary.Batches} batches completed`,
      "progress must start empty and live in its own element");
    assert.equal(await helpers.text(generationAttempt), "Attempt 1", "the attempt number must be addressable");

    const planned = operationsOf(w);
    assert.equal(planned.length, 1, "planning must persist exactly one durable operation");
    assert.equal(planned[0].record.status, "planned", "the durable record must be planned");
    assert.equal(planned[0].record.chapter, chapterOne, "the record must name the chapter it belongs to");
    assert.equal(planned[0].record.attempt, 1, "the first plan must be attempt 1");
    assert.equal(planned[0].record.batches.length, Number(summary.Batches), "the durable batch count must match the preview");
    assert.equal(planned[0].record.model.provider, "deterministic", "provenance must name the deterministic provider");
    console.log(`PLAN ok: ${summary.Batches} batch(es) planned, durable record ${planned[0].id} persisted as attempt 1`);

    const snapshotsBefore = snapshotCount(w);
    await helpers.press(startButton);
    await helpers.locate(generationOutcome, 90000, "the run never reported an outcome");
    await driver.wait(async () => (await helpers.text(generationOutcome)) === "Completed", 90000, "the run never completed");
    completedState = await helpers.text(generationStatus);
    completedProgress = await helpers.text(generationProgress);
    assert.equal(completedState, "Completed", `completed state expected; saw: ${completedState}`);
    assert.equal(completedProgress, `${summary.Batches} of ${summary.Batches} batches completed`,
      `every batch must be counted as completed; saw: ${completedProgress}`);
    const completedBatches = await helpers.batches();
    assert.equal(completedBatches.length, Number(summary.Batches), "every batch must be listed");
    assert.ok(completedBatches.every(batch => batch.state === "completed"),
      `every batch must be completed; saw ${JSON.stringify(completedBatches)}`);

    const finished = operationsOf(w);
    assert.equal(finished.length, 1, "completing must not create another operation");
    assert.equal(finished[0].record.status, "completed", "the durable record must be completed");
    assert.ok(finished[0].record.batches.every(batch => batch.outcome.state === "completed" && batch.outcome.output),
      "every durable batch must hold a completed outcome with its output");
    assert.ok(snapshotCount(w) >= snapshotsBefore + Number(summary.Batches),
      "each completed batch must leave its captured output snapshot on disk");
    completedRaw = finished[0].raw;
    console.log(`RUN ok: ${summary.Batches} batch(es) completed; durable record reports completed with deterministic provenance`);
    console.log("NOTE: the deterministic provider echoes the prompt, so this output is SOURCE text, not a translation.");

    // ---- Per-chapter isolation --------------------------------------------
    await helpers.selectChapter(chapterTwo);
    assert.equal(await helpers.text(generationStatus), null,
      "a chapter with no attempt must show no status at all");
    assert.equal(await helpers.text(generationAttempt), null, "a chapter with no attempt must show no attempt number");
    assert.ok(await (await helpers.locate(planButton)).isEnabled(), "the idle chapter must still be plannable");
    assert.equal(operationsOf(w).length, 1, "selecting another chapter must not create a record");
    assert.equal(forChapter(operationsOf(w), chapterTwo), null, "chapter one's record must not be joined to chapter two");
    console.log("ISOLATION ok: chapter two shows no attempt while chapter one's record names chapter one");

    const slow = await helpers.addConnection("Offline slow", "deterministic/slow");
    assert.equal(slow.credential, "No credential stored", "the slow deterministic model needs no credential either");
    await helpers.assignTranslator("Offline slow");

    // ---- The run survives the panel going inactive -------------------------
    // Detachment exists so a dispatched batch is not lost when the surface that asked
    // for it goes away. The panel is deliberately kept mounted when the tab changes, so
    // this is the strongest surface-level unmount reachable without a process boundary.
    await helpers.selectChapter(chapterTwo);
    await helpers.planChapter();
    const detachSummary = await helpers.summaryValues();
    assert.equal(detachSummary.Model, "deterministic/slow", "the detached run must use the slow model");
    await helpers.press(startButton);
    await driver.wait(async () => (await helpers.text(generationStatus)) === "Translating", 30000,
      "the slow run never reported a live state");
    const detachBefore = forChapter(operationsOf(w), chapterTwo);
    assert.ok(detachBefore, "the run must be recorded before the panel goes inactive");
    await helpers.press(By.xpath("//button[@role='tab' and normalize-space()='Books']"));
    await new Promise(resolve => setTimeout(resolve, 2600));
    await helpers.press(By.xpath("//button[@role='tab' and normalize-space()='Translations']"));
    await helpers.locate(generationSection, 15000);
    const detachAfter = forChapter(operationsOf(w), chapterTwo);
    assert.equal(detachAfter.id, detachBefore.id, "an inactive panel must not restart or duplicate the run");
    assert.equal(detachAfter.record.attempt, 1, "the attempt identity must be unchanged by the panel going inactive");
    assert.equal(detachAfter.record.created_at, detachBefore.record.created_at,
      "the settled record must be the same attempt, not a replacement");
    assert.equal(detachAfter.record.status, "completed", "the detached run must settle normally while the panel is inactive");
    assert.ok(detachAfter.record.batches.every(batch => batch.outcome.state === "completed"),
      "every batch must complete while the panel is inactive");
    const detachedPanelState = await helpers.text(generationStatus);
    console.log(`OBSERVATION: returning to the tab showed '${detachedPanelState}' while the durable record was '${detachAfter.record.status}'`);
    // A re-read must surface the durable completion rather than the last live event.
    await helpers.selectChapter(chapterOne);
    await helpers.selectChapter(chapterTwo);
    assert.equal(await helpers.text(generationStatus), "Completed", "a re-read must show the detached run as completed");
    detachedProgress = await helpers.text(generationProgress);
    assert.equal(detachedProgress, `${detachSummary.Batches} of ${detachSummary.Batches} batches completed`,
      "a re-read must show every batch completed");
    detachedRaw = detachAfter.raw;
    console.log("DETACH ok: the run settled while the panel was inactive, same attempt, same record, no restart or duplication");

    // ---- The run survives a library switch (second-class) ------------------
    // A library switch is the only surface action that can drop the edition's component,
    // so it is the strongest unmount reachable without a process restart. If the owner
    // flow's own machinery proves flaky here, this phase is dropped rather than fought.
    await helpers.selectChapter(chapterFour);
    await helpers.planChapter();
    const switchSummary = await helpers.summaryValues();
    await helpers.press(startButton);
    await driver.wait(async () => (await helpers.text(generationStatus)) === "Translating", 30000,
      "the switch run never reported a live state");
    const switchBefore = forChapter(operationsOf(w), chapterFour);
    const checkpoint = { revision: checkpointRevision(w) };
    const invokeSwitch = (from, to, editors) => driver.executeScript(
      "return window.__TAURI_INTERNALS__.invoke('editorial_switch_library', { request: arguments[0] })"
      + ".then(v => JSON.stringify(v)).catch(e => 'ERR:' + e);",
      { workspace_path: from, destination: to, editors });
    const departure = await invokeSwitch(w.library, otherLibrary,
      [{ edition_id: switchBefore.record.edition_id, expected_revision: checkpoint.revision, edit: null }]);
    console.log("SWITCH departure:", String(departure).slice(0, 160));
    await new Promise(resolve => setTimeout(resolve, 2600));
    const switchAfter = forChapter(operationsOf(w), chapterFour);
    assert.equal(switchAfter.id, switchBefore.id, "a library switch must not restart or duplicate the run");
    assert.equal(switchAfter.record.created_at, switchBefore.record.created_at,
      "the settled record must be the same attempt");
    assert.equal(switchAfter.record.status, "completed", "the run must settle normally while the library is switched away");
    const back = await invokeSwitch(otherLibrary, w.library, []);
    console.log("SWITCH return:", String(back).slice(0, 160));
    await helpers.openTranslations();
    await helpers.selectChapter(chapterFour);
    assert.equal(await helpers.text(generationStatus), "Completed",
      "returning to the library must show the settled attempt");
    switchProgress = await helpers.text(generationProgress);
    assert.equal(switchProgress, `${switchSummary.Batches} of ${switchSummary.Batches} batches completed`,
      "returning to the library must show every batch completed");
    switchRaw = switchAfter.raw;
    console.log("SWITCH ok: the run settled while another library was active; same attempt, same record, no restart");

    // ---- Stop under a live run --------------------------------------------
    await helpers.selectChapter(chapterThree);
    await helpers.planChapter();
    const slowSummary = await helpers.summaryValues();
    assert.equal(slowSummary.Model, "deterministic/slow", "the slow model must be recorded as the plan's model");

    const observedStates = [];
    await helpers.press(startButton);
    await driver.wait(async () => {
      const state = await helpers.text(generationStatus);
      if (state) observedStates.push(state);
      return state === "Translating";
    }, 30000, "the slow run never reported a live state");
    // One snapshot, taken while the run is live: the panel no longer offers Regenerate
    // during a run, so absence is the expected shape and a disabled-but-present control
    // is the tolerant alternative.
    const live = await driver.executeScript(`
      const buttons = [...document.querySelectorAll("button")];
      const byLabel = label => buttons.find(button => (button.getAttribute("aria-label") || button.textContent).trim() === label);
      const regen = byLabel("Start a new translation attempt");
      return {
        state: document.querySelector("[data-testid='generation-status']")?.textContent?.trim(),
        stopDisabled: byLabel("Stop")?.disabled ?? null,
        planDisabled: byLabel("Prepare translation")?.disabled ?? null,
        translateDisabled: byLabel("Translate this chapter")?.disabled ?? null,
        regeneratePresent: !!regen,
        regenerateDisabled: regen?.disabled ?? null,
      };`);
    assert.ok(live.state === "Translating", `the snapshot must be taken during the run; saw ${live.state}`);
    assert.equal(live.stopDisabled, false, "Stop must stay enabled while a run is in flight");
    assert.equal(live.planDisabled, true, "Plan must be disabled while a run is in flight");
    assert.equal(live.translateDisabled, true, "Translate must be disabled while a run is in flight");
    assert.ok(live.regeneratePresent === false || live.regenerateDisabled === true,
      `Regenerate must not be offered while a run is in flight; saw present=${live.regeneratePresent} disabled=${live.regenerateDisabled}`);
    await helpers.press(stopButton);
    await driver.wait(async () => {
      const state = await helpers.text(generationStatus);
      if (state) observedStates.push(state);
      return state !== null && state !== "Translating";
    }, 30000, "the stopped run never settled its record");
    await helpers.locate(generationOutcome, 30000, "the stopped run never reported an outcome");
    stoppedState = await helpers.text(generationStatus);
    stoppedProgress = await helpers.text(generationProgress);
    assert.ok(!observedStates.includes("Completed"), `a stopped run must never claim completion; saw ${JSON.stringify(observedStates)}`);
    assert.equal(stoppedState, "Incomplete", `a stopped run must settle as incomplete; saw: ${stoppedState}`);
    assert.equal(await helpers.text(generationOutcome), "Stopped", "the finished event must report the stop");
    assert.equal(stoppedProgress, `0 of ${slowSummary.Batches} batches completed`,
      `a stopped run must not claim completed batches; saw: ${stoppedProgress}`);

    // The in-flight dispatch is deliberately not assumed unbilled. The panel re-reads the
    // record through the backend when the run settles, so the recovered unknown state and
    // its acknowledgement control must be visible WITHOUT any manual reload.
    const acknowledgeButton = By.xpath("//button[normalize-space()='I understand these may have been billed']");
    await helpers.locate(acknowledgeButton, 20000, "the recovered unknown state must appear without a reload");
    const stoppedBatchUi = (await helpers.batches())[0];
    assert.equal(stoppedBatchUi?.state, "outcome_unknown",
      `the panel must show the recovered unknown batch without a reload; saw ${JSON.stringify(stoppedBatchUi)}`);
    let stoppedRecord = null;
    for (let attempt = 0; attempt < 150; attempt++) {
      stoppedRecord = forChapter(operationsOf(w), chapterThree);
      if (stoppedRecord && stoppedRecord.record.batches[0].outcome.state === "outcome_unknown") break;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
    assert.ok(stoppedRecord, "the stopped attempt must be recorded for chapter three");
    assert.equal(stoppedRecord.record.status, "incomplete", "the stopped record must be incomplete");
    const stoppedBatch = stoppedRecord.record.batches[0];
    assert.equal(stoppedBatch.outcome.state, "outcome_unknown",
      `a stopped in-flight batch must be recovered as an unknown outcome; saw ${JSON.stringify(stoppedBatch.outcome)}`);
    assert.ok(!existsSync(stoppedRecord.marker),
      "recovery must consume the write-ahead marker once it records the unknown outcome");
    const unchangedRaw = stoppedRecord.raw;
    // The offered control must trip the acknowledgement gate instead of resending the
    // unknown batch: no acknowledgement, no dispatch.
    await helpers.press(startButton);
    await helpers.locate(generationOutcome, 30000, "re-dispatching an unknown batch must report a verdict");
    await driver.wait(async () => (await helpers.text(generationOutcome)) === "Waiting for acknowledgement",
      30000, "an unacknowledged unknown batch must demand acknowledgement instead of running");
    await helpers.locate(acknowledgeButton, 15000, "the acknowledgement control must stay offered");
    assert.equal(forChapter(operationsOf(w), chapterThree).raw, unchangedRaw,
      "an unacknowledged attempt must not dispatch anything or rewrite its record");
    stoppedRaw = stoppedRecord.raw;
    console.log(`STOP ok: Stop stayed enabled while Plan and Translate were disabled and Regenerate was not offered; the run settled as ${stoppedState}, never claimed completion, and its in-flight batch recovered as ${stoppedBatch.outcome.state}`);
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
    await new Promise(resolve => setTimeout(resolve, 1000));
  }

  // ---- A fresh process reopens: both attempts come back from disk ----------
  driver = await bootSession(port + 2, w.library, "gen-b");
  helpers = locatorHelpers(driver, () => path.join(scratch, "data-gen-a", "iriebook", "connections", "connections.json"));
  try {
    await helpers.openEdition(w);
    // Chapter one: the completed attempt.
    await helpers.selectChapter(chapterOne);
    assert.equal(await helpers.text(generationStatus), completedState,
      "the reopened panel must show the same completed state from disk");
    assert.equal(await helpers.text(generationProgress), completedProgress,
      "the reopened panel must show the same completed count from disk");
    assert.equal(await helpers.text(generationAttempt), "Attempt 1", "the reopened attempt number must come from disk");
    const reopenedBatches = await helpers.batches();
    assert.ok(reopenedBatches.length > 0 && reopenedBatches.every(batch => batch.state === "completed"),
      `reopened batch states must come from the durable record; saw ${JSON.stringify(reopenedBatches)}`);
    assert.ok(!(await (await helpers.locate(startButton)).isEnabled()),
      "a completed attempt must not offer an implicit re-run after reopen");

    // Chapter two: the run that settled while the panel was inactive.
    await helpers.selectChapter(chapterTwo);
    assert.equal(await helpers.text(generationStatus), "Completed",
      "the detached run must still be completed after a reopen");
    assert.equal(await helpers.text(generationProgress), detachedProgress,
      "the detached run must still show every batch completed");

    // Chapter three: the stopped attempt, also from disk. A reloaded panel now shows
    // the recovered unknown outcome and demands acknowledgement before any retry.
    await helpers.selectChapter(chapterThree);
    assert.equal(await helpers.text(generationStatus), stoppedState,
      "the reopened panel must show the same stopped state from disk");
    assert.equal(await helpers.text(generationProgress), stoppedProgress,
      "the reopened panel must show the same stopped progress from disk");
    const reopenedStopped = (await helpers.batches())[0];
    assert.equal(reopenedStopped?.state, "outcome_unknown",
      `the reloaded panel must show the recovered unknown outcome; saw ${JSON.stringify(reopenedStopped)}`);
    assert.equal(await (await helpers.locate(By.xpath("//button[normalize-space()='I understand these may have been billed']"), 15000,
      "a recovered in-flight batch must demand acknowledgement")).isEnabled(), true,
      "the acknowledgement control must be reachable after a reload");

    await helpers.selectChapter(chapterFour);
    assert.equal(await helpers.text(generationStatus), "Completed", "the switched-away attempt must still be completed after a reopen");
    assert.equal(await helpers.text(generationProgress), switchProgress, "the switched-away attempt must keep its progress");

    const reopened = operationsOf(w);
    assert.equal(reopened.length, 4, "reopening must not create or duplicate an operation");
    assert.equal(forChapter(reopened, chapterOne).raw, completedRaw,
      "reopening must not rewrite the completed record (no silent re-run)");
    assert.equal(forChapter(reopened, chapterTwo).raw, detachedRaw,
      "reopening must not rewrite the detached record");
    assert.equal(forChapter(reopened, chapterThree).raw, stoppedRaw,
      "reopening must not rewrite the stopped record either");
    assert.equal(forChapter(reopened, chapterFour).raw, switchRaw,
      "reopening must not rewrite the switched-away record");
    console.log("REOPEN ok: all four attempts, states, counts and batch states restored from disk; records untouched");
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
  }

  console.log(`PASS: native generation durability journey; fixtures retained at ${scratch}`);
} finally {
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
