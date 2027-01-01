#!/usr/bin/env node
// Native acceptance for the translation planning reasoning allowance.
//
// A 1M-window connection at Medium reasoning plans a ~42.8KB paragraph,
// shows the new technical-detail rows (output reservation per batch and
// reasoning allowance), and persists the total completion reservation with
// the reasoning allowance on top. A paragraph over the source allowance is
// refused with the new source-limit explanation and persists nothing.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition } from "./e2e-translation-creation.js";
import { chooseSelectOption, comboboxByLabel, KIND_LABEL, waitForSelectedLabel } from "./e2e-controls.js";
import { openTool } from "./e2e-translation-layout.js";
import { closeSettings, openConnections as openSettingsConnections } from "./e2e-translation-settings.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native reasoning allowance acceptance requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH. Missing: ${nativeDriver}`);

const scratch = mkdtempSync("/tmp/opencode/reasoning-allowance-e2e-");
const port = Number(process.env.REASONING_DRIVER_PORT || 9735);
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

const LARGE_BYTES = 42_822;
const OVER_BYTES = 61_441;

function makeLibrary(name) {
  const library = path.join(scratch, name);
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  writeFileSync(path.join(originalDir, "novel.md"),
    `## Chapter One\n${"x".repeat(LARGE_BYTES)}\n\n## Chapter Two\n${"y".repeat(OVER_BYTES)}\n`);
  writeFileSync(path.join(originalDir, "metadata.yaml"),
    `title: ${name} title\nauthor: Reasoning Acceptance\nlanguage: ro\n`);
  const editionDir = path.join(originalDir, "translations", "en");
  return {
    library,
    editionDir,
    editionBookPath: path.join(editionDir, "manuscript.md"),
    chaptersJson: path.join(editionDir, ".iriebook", "translation", "chapters.json"),
    operationsDir: path.join(editionDir, ".iriebook", "local", "translation", "operations"),
  };
}

function locatorHelpers(driver, connectionsFile) {
  const locate = (loc, timeout = 15000, message) =>
    driver.wait(until.elementLocated(loc), timeout, message ?? `Element not found: ${loc}`);
  const settleToasts = async () => {
    for (let i = 0; i < 100; i++) {
      if ((await driver.findElements(By.css("li[data-sonner-toast]"))).length === 0) return;
      await sleep(100);
    }
  };
  const press = async (loc, timeout = 15000, message) => {
    await settleToasts().catch(() => {});
    const element = await driver.wait(async () => {
      for (const candidate of await driver.findElements(loc)) {
        try {
          if (await candidate.isDisplayed()) return candidate;
          await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", candidate);
          if (await candidate.isDisplayed()) return candidate;
        } catch { /* stale between find and probe */ }
      }
      return false;
    }, timeout, message ?? `Element not found: ${loc}`);
    await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
    try {
      await driver.wait(until.elementIsVisible(element), 5000);
      await driver.wait(until.elementIsEnabled(element), 20000, `control never became enabled: ${loc}`);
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
  const rowCount = async () =>
    (await driver.findElements(By.css("li[data-testid='book-item']"))).length;
  const openTranslations = async () => {
    await settleToasts();
    const active = await driver.executeScript(
      "return document.querySelector(\"[role='tab'][aria-selected='true']\")?.textContent;");
    if (active !== "Translations") {
      await press(By.xpath("//button[@role='tab' and normalize-space()='Translations']"));
      await settleToasts();
    }
    await driver.wait(async () => driver.executeScript(
      "const sections = document.querySelectorAll(\"section[aria-label='Bilingual editorial workspace']\"); return [...sections].some(s => !!s.offsetParent);"),
    15000, "workspace never became visible");
  };
  const openConnections = async () => { await openSettingsConnections(driver, press, locate); };
  const closeConnections = async () => { await closeSettings(driver, press); };
  const openAdvanced = async () => {
    const details = await locate(By.css("[data-testid='advanced-settings']"), 10000,
      "advanced settings disclosure missing");
    if ((await driver.executeScript("return arguments[0].open", details)) !== true) {
      await press(By.css("[data-testid='advanced-settings'] > summary"), 10000,
        "advanced settings summary missing");
    }
    await driver.wait(async () =>
      (await driver.executeScript("return arguments[0].open", await locate(By.css("[data-testid='advanced-settings']"))) === true),
    5000, "advanced settings must be open before its fields are filled");
  };
  const addConnection = async ({ name, model, window, effort }) => {
    await openConnections();
    const nameInput = await locate(By.xpath("//input[@aria-label='Name']"), 10000, "connection name input missing");
    await nameInput.sendKeys(name);
    await chooseSelectOption(driver, comboboxByLabel("Kind"), KIND_LABEL.deterministic, "connection kind select missing");
    const modelInput = await locate(By.xpath("//input[@aria-label='Model']"), 10000, "connection model input missing");
    await modelInput.sendKeys(model);
    await openAdvanced();
    const windowInput = await locate(By.xpath("//input[@aria-label='Context window (tokens)']"), 10000,
      "context window input missing");
    await windowInput.sendKeys(String(window));
    await chooseSelectOption(driver, comboboxByLabel("Reasoning effort"), effort,
      "reasoning effort select missing");
    await settleToasts();
    await press(By.xpath("//button[normalize-space()='Save connection']"), 10000, "Save connection button missing");
    await driver.wait(async () => {
      const settings = JSON.parse(readFileSync(connectionsFile(), "utf8"));
      const saved = settings.connections.find(item => item.name === name);
      return saved && saved.kind === "deterministic" && saved.model === model
        && saved.context_window === window && saved.reasoning_effort === effort.toLowerCase();
    }, 10000, `the saved connection ${name} was not persisted with its window and effort`);
    const row = await locate(By.xpath(`//li[.//strong[normalize-space()='${name}']]`), 10000,
      `connection row ${name} missing`);
    assert.ok(/^connection-/.test(await row.getAttribute("data-testid") ?? ""),
      "saved connection row must carry a stable testid");
  };
  const assignTranslator = async name => {
    const translator = comboboxByLabel("Translator");
    await chooseSelectOption(driver, translator, name, "translator role select missing");
    await waitForSelectedLabel(driver, translator, name, `translator role was not assigned to ${name}`);
    await driver.wait(async () => {
      const settings = JSON.parse(readFileSync(connectionsFile(), "utf8"));
      const connection = settings.connections.find(item => item.name === name);
      return connection && settings.roles.translator === connection.id;
    }, 10000, `the backend never recorded ${name} as the translator role`);
    await closeConnections();
  };
  const summaryValues = async () => {
    const dl = await locate(By.css("[data-testid='plan-summary']"), 15000, "plan summary missing");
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
    assert.equal(pairs.length, values.length, "every technical detail label must have a value");
    const out = {};
    for (let i = 0; i < pairs.length; i++) {
      out[(await pairs[i].getText()).trim()] = (await values[i].getText()).trim();
    }
    return out;
  };
  const planChapter = async () => {
    for (let attempt = 1; attempt <= 3; attempt++) {
      await press(By.xpath("//button[@aria-label='Prepare translation']"), 15000,
        "Prepare translation button missing");
      const outcome = await driver.wait(async () => {
        if ((await driver.findElements(By.css("[data-testid='plan-summary']"))).length) return "summary";
        if ((await driver.findElements(By.css("[aria-label='Planning refused']"))).length) return "refusal";
        const alerts = await driver.findElements(By.css("[data-testid='generation-section'] p[role='alert']"));
        if (alerts.length) return `alert: ${(await alerts[0].getText()).trim()}`;
        return false;
      }, 8000).catch(() => false);
      if (outcome === "summary" || outcome === "refusal") return outcome;
      if (outcome) assert.fail(`planning failed: ${outcome}`);
      console.log(`RETRY: plan click attempt ${attempt} had no observable effect`);
    }
    assert.fail("planning never produced a summary or refusal");
  };
  const chapterIds = workspace =>
    JSON.parse(readFileSync(workspace.chaptersJson, "utf8")).chapters.map(chapter => chapter.id);
  const selectChapter = async id => {
    await press(By.css(`[data-testid='chapter-${id}']`), 15000, `chapter ${id} button missing`);
    await locate(By.css("[data-testid='generation-section']"), 15000, "generation section missing after chapter switch");
  };
  const operations = workspace => {
    if (!existsSync(workspace.operationsDir)) return [];
    return readdirSync(workspace.operationsDir, { withFileTypes: true })
      .filter(entry => entry.isDirectory())
      .map(entry => {
        const file = path.join(workspace.operationsDir, entry.name, "operation.json");
        return existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : null;
      })
      .filter(Boolean);
  };
  return {
    locate, press, text, rowCount, settleToasts, openTranslations, addConnection, assignTranslator,
    summaryValues, planChapter, chapterIds, selectChapter, operations,
  };
}

let app = null;
let vite = null;
try {
  for (const candidate of [1420, port, port + 1]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `test port already in use: ${candidate}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  vite = start(process.execPath,
    [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"],
    { cwd: ui });
  await ready("http://127.0.0.1:1420", vite, "vite dev server");

  const workspace = makeLibrary("reasoning-library");
  const workDir = path.join(scratch, "session");
  mkdirSync(workDir, { recursive: true });
  app = await bootApp(workDir, workspace.library, port);
  const driver = app.driver;
  const connectionsFile = path.join(workDir, "data", "iriebook", "connections", "connections.json");
  const helpers = locatorHelpers(driver, () => connectionsFile);

  await driver.wait(async () => (await helpers.rowCount()) === 1, 30000, "source book row did not load");
  await createTranslationEdition(driver, { name: "Reasoning", folder: "reasoning-en" });
  await driver.wait(async () => (await helpers.rowCount()) === 2, 20000, "edition row did not appear");
  await helpers.press(By.xpath(`//li[@data-book-path='${workspace.editionBookPath}']//div[contains(@class,'font-medium')]`), 15000,
    "edition row missing");
  await helpers.openTranslations();
  await driver.wait(async () => existsSync(workspace.chaptersJson), 15000, "editorial state not initialized");
  const [chapterOne, chapterTwo] = helpers.chapterIds(workspace);
  assert.ok(chapterOne && chapterTwo && chapterOne !== chapterTwo,
    "the edition must expose the two source chapters");
  await helpers.press(By.xpath("//button[starts-with(@data-testid,'chapter-') and @aria-label='Chapter One']"), 20000,
    "Chapter One button missing");
  await openTool(driver, "Translate");
  await helpers.locate(By.css("[data-testid='generation-section']"), 20000, "generation section missing");

  // Configure the exact scenario: 1M declared window at Medium reasoning.
  await helpers.addConnection({ name: "Reasoning echo", model: "deterministic/echo", window: 1_000_000, effort: "Medium" });
  await helpers.assignTranslator("Reasoning echo");

  // ---- Large paragraph plans and shows the new technical details ------------
  assert.equal(await helpers.planChapter(), "summary",
    "a 42.8KB paragraph must plan at 1M/Medium instead of refusing");
  const summary = await helpers.summaryValues();
  assert.equal(summary["Passages"], "1", "the chapter should be one passage");
  assert.equal(summary["Batches"], "1", "the large paragraph should fit one batch");
  assert.equal(summary["Available input tokens"], "937229",
    "available input is the 1M window minus the combined reservations");
  assert.equal(summary["Output reservation per batch"], "54067",
    "total completion reservation must include reasoning on top of the useful answer");
  assert.equal(summary["Reasoning allowance"], "21299",
    "reasoning allowance must be disclosed separately");
  assert.equal(summary["Estimator"], "utf8_bytes/3_round_up", "estimator must be disclosed");
  assert.equal(summary["Protocol overhead"], "512", "protocol overhead must be disclosed");
  console.log("PLAN ok: 1M/Medium plans the 42.8KB paragraph and shows reservation 54067 / allowance 21299");

  const planned = helpers.operations(workspace);
  assert.equal(planned.length, 1, "planning must persist exactly one operation");
  assert.equal(planned[0].chapter, chapterOne, "the operation must belong to chapter one");
  assert.equal(planned[0].budget.context_window, 1_000_000, "declared window must persist");
  assert.equal(planned[0].budget.reserved_output, 54_067, "total completion reservation must persist");
  assert.equal(planned[0].budget.reserved_reasoning, 21_299, "reasoning allowance must persist");
  assert.equal(planned[0].budget.reasoning_effort, "medium", "effort must persist");
  assert.equal(planned[0].batches.length, 1, "the durable plan must hold one batch");
  assert.equal(planned[0].batches[0].reserved_output_tokens, 54_067,
    "the durable batch must reserve the total completion allowance");
  console.log("DURABLE ok: operation.json records reserved_output 54067 and reserved_reasoning 21299 at Medium");

  // ---- Oversized paragraph refuses with the source-limit explanation --------
  await helpers.selectChapter(chapterTwo);
  await helpers.settleToasts();
  assert.equal(await helpers.planChapter(), "refusal",
    "a paragraph over the source allowance must be refused rather than split");
  const refusalText = (await helpers.text(By.css("[aria-label='Planning refused']"))) ?? "";
  assert.match(refusalText, /Passage 0 needs \d+ estimated tokens but a batch has only 20480 available for source text\./,
    `refusal must state the available source limit; saw: ${refusalText}`);
  assert.match(refusalText, /Nothing is split or dropped automatically: split the paragraph in the source\./,
    `refusal must direct the writer to split in the source; saw: ${refusalText}`);
  assert.match(refusalText, /The source limit is set by the reserved answer and output ratio; a larger model window does not raise it\./,
    `refusal must explain why a larger window does not raise the limit; saw: ${refusalText}`);
  assert.match(refusalText, /One paragraph cannot fit a single batch\. Split the paragraph in the source\./,
    `refusal must show the translated reason; saw: ${refusalText}`);
  assert.doesNotMatch(refusalText, /choose a model with a larger window/i,
    `the old larger-window advice must be gone; saw: ${refusalText}`);
  assert.equal(helpers.operations(workspace).length, 1,
    "a refused plan must persist no operation for chapter two");
  assert.equal(helpers.operations(workspace)[0].chapter, chapterOne,
    "the existing chapter-one plan must remain untouched");
  console.log("REFUSAL ok: oversized paragraph refuses at the 20480 source limit with the new explanation and persists nothing");
  console.log(`PASS: native translation reasoning allowance acceptance; fixtures retained at ${scratch}`);
} finally {
  await stopApp(app);
  try { if (vite) vite.kill("SIGTERM"); } catch { /* gone */ }
  for (const child of owned.reverse()) {
    try { child.kill("SIGTERM"); } catch { /* gone */ }
  }
}
