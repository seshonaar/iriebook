#!/usr/bin/env node
// Native M3 regenerate/supersede journey at 293cfee. Bounded evidence, not a seal.
//
// "Retained by identity" is the property the durable store was cleared on, so this
// journey is mostly about what must NOT change:
//
// 1. A deterministic/echo attempt completes and keeps its outputs.
// 2. Regenerate creates attempt 2 for the same chapter and supersedes attempt 1.
// 3. Attempt 1's record is untouched apart from the fields a transition must own - its
//    status, its durability revision and its updated_at - and every output snapshot it
//    produced is byte-identical on disk.
// 4. Attempt 2 is a separate record with its own identity, names attempt 1 in
//    `supersedes`, records the active connection's provenance, and can be run to completion.
// 5. A fresh process shows attempt 2 as the live attempt and attempt 1 still retained as
//    superseded, byte-identically.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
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

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-generation-regenerate-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.GENERATION_REGENERATE_DRIVER_PORT || 9771);
const env = { ...process.env, TMPDIR: tmpDir,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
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
    operationsDir: path.join(editionDir, ".iriebook", "local", "translation", "operations"),
    snapshotsDir: path.join(editionDir, ".iriebook", "translation", "snapshots") };
}

const generationSection = By.css("[data-testid='generation-section']");
const planButton = By.xpath("//button[@aria-label='Prepare translation']");
const startButton = By.xpath("//button[@aria-label='Translate this chapter']");
const regenerateButton = By.xpath("//button[@aria-label='Start a new translation attempt']");
const nameInput = By.xpath("//input[@aria-label='Name']");
const kindSelect = By.xpath("//select[@aria-label='Kind']");
const modelInput = By.xpath("//input[@aria-label='Model']");
const contextWindowInput = By.xpath("//input[@aria-label='Context window (tokens)']");
const saveConnection = By.xpath("//button[normalize-space()='Save connection']");
const translatorRole = By.xpath("//select[@aria-label='Translator']");
const generationStatus = By.css("[data-testid='generation-status']");
const generationProgress = By.css("[data-testid='generation-progress']");
const generationAttempt = By.css("[data-testid='generation-attempt']");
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
const snapshotFiles = workspace => {
  const out = {};
  for (const dir of [
    workspace.snapshotsDir,
    path.join(workspace.editionDir, ".iriebook", "local", "translation", "snapshots"),
  ]) {
    if (!existsSync(dir)) continue;
    for (const name of readdirSync(dir)) out[name] = readFileSync(path.join(dir, name), "utf8");
  }
  return out;
};
/** The fields a transition legitimately owns: status, durability revision, timestamp. */
const contentOf = record => {
  const copy = { ...record, status: "<transition>", revision: "<transition>", updated_at: "<transition>" };
  return JSON.parse(JSON.stringify(copy));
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

  const w = makeLibrary("generation-regenerate", 30);
  const connectionsFile = () => path.join(scratch, "data-gen", "iriebook", "connections", "connections.json");
  let driver = await bootSession(port, w.library, "gen");
  let helpers = locatorHelpers(driver, w, connectionsFile);
  let firstRaw;
  let firstOutputs;
  let secondId;
  let secondRaw;
  let thirdRaw;
  let thirdId;
  let secondContent;
  try {
    await helpers.createEdition("generation-regenerate-en");
    await helpers.addConnection("Offline echo", "deterministic/echo");
    // A blank model must persist the kind's recommended model, asserted on the durable
    // settings rather than on the form.
    const defaulted = await helpers.addConnection("Offline default model", "", "deterministic/echo");
    assert.equal(defaulted, "deterministic/echo", "a blank model must persist the kind's recommendation");
    await helpers.assignTranslator("Offline echo");

    // ---- Attempt 1 completes ----------------------------------------------
    await helpers.planChapter();
    const summary = await helpers.summaryValues();
    await helpers.press(startButton);
    await helpers.locate(generationOutcome, 90000, "attempt 1 never reported an outcome");
    await driver.wait(async () => (await helpers.text(generationOutcome)) === "Completed", 90000,
      "attempt 1 must complete");
    assert.equal(await helpers.text(generationAttempt), "Attempt 1", "the first attempt must be numbered one");

    const first = operationsOf(w);
    assert.equal(first.length, 1, "the first run must persist exactly one attempt");
    assert.equal(first[0].record.attempt, 1, "the first attempt must be numbered one");
    assert.equal(first[0].record.status, "completed", "attempt 1 must be completed");
    assert.equal(first[0].record.supersedes, null, "the first attempt cannot supersede anything");
    firstRaw = first[0].record;
    firstOutputs = snapshotFiles(w);
    const firstOutputIds = first[0].record.batches.map(batch => batch.outcome.output);
    assert.ok(firstOutputIds.every(id => id && firstOutputs[`${id}.md`] !== undefined),
      "every completed batch's output must be on disk before regenerating");

    // ---- Regenerate creates attempt 2 and supersedes attempt 1 -------------
    await helpers.press(regenerateButton, 15000, "a completed attempt must offer Regenerate");
    await driver.wait(async () => (await helpers.text(generationAttempt)) === "Attempt 2", 30000,
      "regenerating must show the new attempt");
    assert.equal(await helpers.text(generationStatus), "Planned", "the new attempt must be planned, not run");
    const regenerated = operationsOf(w);
    assert.equal(regenerated.length, 2, "regenerating must retain attempt 1 and add attempt 2");
    const second = regenerated.find(entry => entry.id !== first[0].id);
    const retained = regenerated.find(entry => entry.id === first[0].id);
    assert.ok(second, "attempt 2 must exist as its own record");
    secondId = second.id;
    assert.equal(second.record.attempt, 2, "the new record must be attempt 2");
    assert.equal(second.record.supersedes, first[0].id, "the new attempt must name the attempt it supersedes");
    assert.equal(second.record.status, "planned", "the new attempt must not start by itself");
    assert.equal(second.record.model.provider, "deterministic", "the new attempt records the deterministic provider provenance");
    assert.equal(second.record.model.model, "deterministic/echo", "the new attempt records the active connection's configured model");
    assert.deepEqual(second.record.model, first[0].record.model, "the unchanged connection keeps the same provenance");
    assert.equal(second.record.batches.length, first[0].record.batches.length,
      "regenerating the same chapter must plan the same batches");

    // ---- "Retained by identity": nothing but the transition's own fields --
    assert.equal(retained.record.status, "superseded", "the prior attempt must be retained as superseded");
    assert.deepEqual(contentOf(retained.record), contentOf(firstRaw),
      "the superseded attempt may change only its status, revision and updated_at");
    const outputsAfter = snapshotFiles(w);
    for (const [name, text] of Object.entries(firstOutputs)) {
      assert.equal(outputsAfter[name], text, `the output snapshot ${name} must be byte-identical after superseding`);
    }
    assert.deepEqual(retained.record.batches, firstRaw.batches,
      "the superseded attempt's batches must be untouched");
    console.log("SUPERSEDE ok: attempt 1 is retained with only the transition's own fields changed, and its outputs are untouched");

    // ---- Attempt 2 runs to completion -------------------------------------
    await helpers.press(startButton);
    await helpers.locate(generationOutcome, 90000, "attempt 2 never reported an outcome");
    await driver.wait(async () => (await helpers.text(generationOutcome)) === "Completed", 90000,
      "attempt 2 must complete");
    assert.equal(await helpers.text(generationAttempt), "Attempt 2", "the panel must stay on attempt 2");
    assert.equal(await helpers.text(generationProgress), `${summary.Batches} of ${summary.Batches} batches completed`,
      "attempt 2 must complete every batch");
    const finished = operationsOf(w);
    assert.equal(finished.length, 2, "running attempt 2 must not add a record");
    const done = finished.find(entry => entry.id === secondId);
    assert.equal(done.record.status, "completed", "attempt 2 must be durably complete");
    assert.deepEqual(done.record.batches.map(batch => batch.outcome.state),
      Array(Number(summary.Batches)).fill("completed"), "every batch of attempt 2 must be completed");
    secondRaw = only(finished.filter(entry => entry.id === secondId), "attempt 2 is missing").raw;
    secondContent = contentOf(only(finished.filter(entry => entry.id === secondId), "attempt 2 is missing").record);
    const retainedAgain = finished.find(entry => entry.id === first[0].id);
    assert.equal(retainedAgain.record.status, "superseded", "attempt 1 must stay superseded after attempt 2 runs");
    assert.deepEqual(contentOf(retainedAgain.record), contentOf(firstRaw),
      "attempt 2 running must not rewrite attempt 1");
    console.log("ATTEMPT 2 ok: the regenerated attempt ran to completion without touching the retained attempt");

    // ---- The fix for regenerating a LIVE attempt ---------------------------
    // The panel must not invite the act, and the backend must refuse it on ownership
    // instead of recovering the live dispatch. The command is called directly at its shipped
    // boundary and the refusal is matched by its ownership message, so this check fails if
    // the guard is removed rather than merely failing to deserialise. The manager half is
    // also pinned by a Rust test.
    await helpers.addConnection("Offline slow", "deterministic/slow");
    await helpers.assignTranslator("Offline slow");
    await helpers.press(regenerateButton, 15000, "a completed attempt must offer Regenerate");
    await driver.wait(async () => (await helpers.text(generationAttempt)) === "Attempt 3", 30000,
      "regenerating must show the third attempt");
    const third = only(operationsOf(w).filter(entry => entry.record.attempt === 3), "attempt 3 is missing");
    thirdId = third.id;
    await helpers.press(startButton);
    await driver.wait(async () => (await helpers.text(generationStatus)) === "Translating", 30000,
      "the slow attempt never reported a live state");
    assert.equal((await driver.findElements(regenerateButton)).length, 0,
      "Regenerate must not be offered while an attempt is running");
    const chapterOne = JSON.parse(readFileSync(w.chaptersJson, "utf8")).chapters[0].id;
    // The request shape is the contract the command deserialises: `deny_unknown_fields` plus a
    // required library_path. Sending the old shape would fail during deserialisation, before the
    // ownership guard runs, and a bare "it errored" assertion would pass while proving nothing.
    const liveRegenerate = await driver.executeScript(
      "return window.__TAURI_INTERNALS__.invoke('translation_generation_regenerate', { bookPath: arguments[0], superseded: arguments[1],"
      + " request: { chapter: arguments[2], connection: null, library_path: arguments[3] } })"
      + ".then(v => 'OK:' + JSON.stringify(v)).catch(e => 'ERR:' + e);",
      w.editionBookPath, third.id, chapterOne, w.library);
    assert.ok(String(liveRegenerate).startsWith("ERR"),
      `regenerating a live attempt must be refused; saw ${String(liveRegenerate).slice(0, 200)}`);
    // It must be the OWNERSHIP refusal specifically: a deserialisation failure or a lineage
    // failure would also start with ERR, and only ownership proves the guard ran before recovery.
    assert.ok(String(liveRegenerate).includes(
      "This chapter is already being generated; wait for it to finish or cancel it"),
      `regenerating a live attempt must be refused on ownership; saw ${String(liveRegenerate).slice(0, 300)}`);
    console.log(`LIVE REGENERATE refusal: ${String(liveRegenerate).slice(0, 400)}`);
    assert.equal(operationsOf(w).length, 3, "a refused regeneration must not write a record");
    await driver.wait(async () => (await helpers.text(generationOutcome)) === "Completed", 60000,
      "the live run must still settle normally after the refused regeneration");
    assert.equal((await driver.findElements(regenerateButton)).length, 1,
      "Regenerate must return once the attempt is complete");
    const thirdFinished = only(operationsOf(w).filter(entry => entry.id === third.id), "attempt 3 is missing");
    assert.equal(thirdFinished.record.status, "completed", "the live run must complete durably");
    assert.ok(thirdFinished.record.batches.every(batch => batch.outcome.state === "completed"),
      "every batch of the live run must be completed");
    console.log("LIVE REGENERATE ok: the control was absent mid-run, the backend refused it on ownership, nothing was written and the run settled");
    thirdRaw = thirdFinished.raw;
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
    await new Promise(resolve => setTimeout(resolve, 1000));
  }

  // ---- A fresh process keeps both attempts, correctly labelled ------------
  driver = await bootSession(port + 2, w.library, "gen");
  helpers = locatorHelpers(driver, w, connectionsFile);
  try {
    await helpers.openEdition();
    assert.equal(await helpers.text(generationAttempt), "Attempt 3", "the reopened panel must show the live attempt");
    assert.equal(await helpers.text(generationStatus), "Completed", "the live attempt must be completed");
    const reopened = operationsOf(w);
    assert.equal(reopened.length, 3, "reopening must not create or drop an attempt");
    assert.equal(reopened.find(entry => entry.id === thirdId).raw, thirdRaw,
      "reopening must not rewrite the live attempt");
    const first = reopened.find(entry => entry.id === firstRaw.id);
    const second = reopened.find(entry => entry.id === secondId);
    assert.equal(first.record.status, "superseded", "attempt 1 must stay superseded");
    assert.equal(second.record.status, "superseded", "attempt 2 must stay superseded");
    assert.deepEqual(contentOf(first.record), contentOf(firstRaw), "attempt 1 must be untouched by a reopen");
    assert.deepEqual(contentOf(second.record), secondContent, "attempt 2 must keep its content across supersession");
    console.log("REOPEN ok: the live attempt is attempt 3, and both retained attempts keep their content");
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
  }

  console.log(`PASS: native generation regenerate/supersede journey; fixtures retained at ${scratch}`);
} finally {
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}

function only(records, message) { assert.equal(records.length, 1, message); return records[0]; }
