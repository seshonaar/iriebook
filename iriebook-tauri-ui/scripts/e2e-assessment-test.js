#!/usr/bin/env node
// Native M4.10 assessment-surface journey.
//
// SCOPE, stated plainly. This is a bounded slice at the revision it runs on, not the M4.13
// matrix and not a seal. It exists because every M4.10 state (findings, applicability, preview,
// apply, stale) needs a model answer in the strict findings JSON shape, and the shipped
// deterministic provider echoes the prompt instead. The journey therefore drives the REAL HTTP
// adapter at a local, credential-free stub (fake-assessment-api.js). The substitution is the
// model endpoint only: prompt assembly, response parsing, the verification gate, the range
// check and the editor save path are all the production path. Provenance in the record reads
// open_ai_compatible / stub-reviewer - not deterministic, and the record says so.
//
// What it asserts:
// 1. The panel mounts and starts with no report.
// 2. A run completes; the report names complete coverage, a verdict and two findings.
// 3. One row per finding, keyed by the durable finding id; the anchor exposes the current
//    snapshot id, byte offsets, target and context matches.
// 4. Applicability: `ready` (suggestion present, preview and apply offered) and
//    `no-suggestion` (navigable, no apply).
// 5. A fresh process shows the same finding ids, snapshot id and offsets.
// 6. THE STALE/APPLIED PAIR: an edit BEFORE the anchor turns apply into `stale` and writes
//    nothing; an edit AFTER the anchor still applies, at the correct range. The second is the
//    control that proves `stale` means range validity, not "the text changed".
// 7. After applying, the finding's target is gone, so its row reports `absent` with no range and
//    no apply control; duplicating the other target makes that row `ambiguous` with no candidate
//    ranges either.
// 8. The report is `outdated`, not invalid, once the working translation moved: findings stay
//    readable and are checked against the current text.
// 9. `refused` is never induced.

import assert from "node:assert/strict";
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, Key, until } from "selenium-webdriver";
import { closeSettings, openConnections as openSettingsConnections } from "./e2e-translation-settings.js";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition } from "./e2e-translation-creation.js";
import { openManuscript, openTool } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native assessment E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH. Missing: ${nativeDriver}`);

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-assessment-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.ASSESSMENT_DRIVER_PORT || 9781);
const stubPort = Number(process.env.ASSESSMENT_STUB_PORT || 9790);
const env = { ...process.env, TMPDIR: tmpDir,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}

// The fixture text is quoted verbatim by the stub's findings, so the targets resolve exactly
// once in the assessed batch.
const FIRST = "The lanterns were still burning when the ferry left the harbour.";
const SECOND = "Mara counted the coins twice and trusted neither the count nor the ferryman.";

function makeLibrary(name) {
  const library = path.join(scratch, name);
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  writeFileSync(path.join(originalDir, "novel.md"), `## Chapter One\n\n${FIRST}\n${SECOND}\n`);
  writeFileSync(path.join(originalDir, "metadata.yaml"),
    `title: ${name} title\nauthor: Test Author\nlanguage: ro\n`);
  const editionDir = path.join(originalDir, "translations", "en");
  return { library, editionDir,
    editionBookPath: path.join(editionDir, "manuscript.md"),
    chaptersJson: path.join(editionDir, ".iriebook", "translation", "chapters.json"),
    assessmentsDir: path.join(editionDir, ".iriebook", "local", "translation", "assessments"),
    operationsDir: path.join(editionDir, ".iriebook", "translation", "operations") };
}

const assessmentSection = By.css("[data-testid='assessment-section']");
const startButton = By.xpath("//button[normalize-space()='Assess this chapter']");
const statusState = By.css("[data-testid='assessment-status-state']");
const reportSection = By.css("[data-testid='assessment-report']");
const verdict = By.css("[data-testid='assessment-verdict']");
const outdatedBanner = By.css("[data-testid='assessment-outdated']");
const emptyState = By.css("[data-testid='assessment-empty']");
const connectionName = By.xpath("//input[@aria-label='Name']");
const kindSelect = By.xpath("//select[@aria-label='Kind']");
const modelInput = By.xpath("//input[@aria-label='Model']");
const endpointInput = By.xpath("//input[@aria-label='Endpoint']");
const contextWindowInput = By.xpath("//input[@aria-label='Context window (tokens)']");
const saveConnection = By.xpath("//button[normalize-space()='Save connection']");
const assessorRole = By.xpath("//select[@aria-label='Assessor']");
const savedFact = By.css("[data-testid='editor-saved']");
const rowSelector = By.css("li[data-testid^='assessment-finding-']");

function locatorHelpers(driver, workspace, connectionsFile) {
  const locate = (loc, t = 20000, m) => driver.wait(until.elementLocated(loc), t, m ?? `Element not found: ${loc}`);
  const settleToasts = async () => {
    for (let i = 0; i < 100; i++) {
      if ((await driver.findElements(By.css("li[data-sonner-toast]"))).length === 0) return;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
  };
  const press = async (loc, t = 15000, m) => {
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
    await pressElement(element, m);
    return element;
  };
  const pressElement = async (element, m) => {
    await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
    try {
      await driver.wait(until.elementIsVisible(element), 5000);
      await driver.wait(until.elementIsEnabled(element), 20000,
        `control never became enabled: ${m ?? "element"}`);
      await element.click();
    } catch (error) {
      if (error.name !== "ElementNotInteractableError") throw error;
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
      20000, "workspace never became visible");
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
  const openConnections = async () => {
    await openSettingsConnections(driver, press, locate);
  };
  const closeConnections = async () => {
    await closeSettings(driver, press);
  };
  const openAdvanced = async () => {
    const details = await locate(By.css("[data-testid='advanced-settings']"), 10000, "advanced settings disclosure missing");
    if ((await driver.executeScript("return arguments[0].open", details)) !== true) {
      await press(By.css("[data-testid='advanced-settings'] > summary"));
    }
    await driver.wait(async () => (await driver.executeScript(
      "return arguments[0].open", await locate(By.css("[data-testid='advanced-settings']")))) === true,
      5000, "advanced settings must be open before its fields are filled");
  };
  /** The stub connection: a local OpenAI-compatible endpoint with no stored credential. */
  const addStubConnection = async (name, endpoint) => {
    await openConnections();
    await (await locate(connectionName, 10000, "connection name input missing")).sendKeys(name);
    await setSelectValue(kindSelect, "open_ai_compatible", "connection kind select missing");
    await (await locate(modelInput, 10000, "connection model input missing")).sendKeys("stub-reviewer");
    await openAdvanced();
    await (await locate(endpointInput, 10000, "endpoint input missing")).sendKeys(endpoint);
    await (await locate(contextWindowInput, 10000, "context window input missing")).sendKeys("8192");
    await settleToasts();
    await press(saveConnection, 10000, "Save connection button missing");
    let saved;
    await driver.wait(async () => {
      if (!existsSync(connectionsFile())) return false;
      const settings = JSON.parse(readFileSync(connectionsFile(), "utf8"));
      saved = settings.connections.find(item => item.name === name);
      return saved && saved.kind === "open_ai_compatible" && saved.model === "stub-reviewer"
        && saved.base_url === endpoint && saved.context_window === 8192;
    }, 15000, `the saved connection ${name} was not persisted as a local OpenAI-compatible endpoint`);
    // The kind cannot require a secret, and the journey must not store one.
    assert.notEqual(
      (await text(By.css(`[data-testid='credential-${saved.id}']`))),
      "Credential stored", "the stub connection must not hold a credential");
    assert.equal(await text(By.css(`[data-testid='credential-${saved.id}']`)), "No credential stored",
      "the stub connection must report no stored credential");
    return saved;
  };
  const assignRole = async (roleLabel, connectionId, name) => {
    await setSelectValue(By.xpath(`//select[@aria-label='${roleLabel}']`), connectionId, `${roleLabel} role select missing`);
    await driver.wait(async () => {
      const settings = JSON.parse(readFileSync(connectionsFile(), "utf8"));
      const role = roleLabel.toLowerCase();
      return settings.roles[role] === connectionId;
    }, 15000, `the backend never recorded ${name} as the ${roleLabel} role`);
    await closeConnections();
  };
  const createEdition = async folderName => {
    await createTranslationEdition(driver, { name: "Assessment", folder: folderName });
    await driver.wait(async () => (await rows()) === 2, 20000, "Edition row did not appear");
    await press(By.xpath(`//li[@data-book-path='${workspace.editionBookPath}']//div[contains(@class,'font-medium')]`));
    await openTranslations();
    await press(By.xpath("//button[starts-with(@data-testid,'chapter-') and @aria-label='Chapter One']"), 20000, "Chapter One button missing");
    await driver.wait(async () => existsSync(workspace.chaptersJson), 15000, "editorial state not initialized");
  };
  const openEdition = async () => {
    await settleToasts();
    await press(By.xpath("//button[@role='tab' and normalize-space()='Books']"));
    await press(By.xpath(`//li[@data-book-path='${workspace.editionBookPath}']//div[contains(@class,'font-medium')]`));
    await openTranslations();
    await press(By.xpath("//button[starts-with(@data-testid,'chapter-') and @aria-label='Chapter One']"), 20000, "Chapter One button missing");
    await openTool(driver, "Review & assess");
    await locate(assessmentSection, 20000, "assessment section missing");
  };
  return { locate, press, pressElement, text, rows, settleToasts, createEdition, openEdition,
    openConnections, openAdvanced, addStubConnection, assignRole, setSelectValue };
}

async function bootSession(driverPort, workspacePath, sessionName, logPath) {
  const sessionEnv = { ...env,
    XDG_CONFIG_HOME: path.join(scratch, `config-${sessionName}`),
    XDG_DATA_HOME: path.join(scratch, `data-${sessionName}`),
    IRIEBOOK_WORKSPACE: workspacePath };
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(driverPort), "--native-port", String(driverPort + 1)],
    { env: sessionEnv, stdio: ["ignore", "ignore", logPath ? "pipe" : "ignore"] });
  // The driver's stderr carries the app's own panics; a quiet task death is exactly the shape
  // that looks like "the run never started", so keep it next to the fixture.
  if (logPath) server.stderr.on("data", chunk => appendFileSync(logPath, chunk));
  for (let i = 0; i < 150; i++) {
    if (server.exitCode !== null) throw new Error(`tauri-driver exited: ${server.exitCode}`);
    try { if ((await fetch(`http://127.0.0.1:${driverPort}/status`)).ok) break; } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  return new Builder().usingServer(`http://127.0.0.1:${driverPort}`)
    .withCapabilities({ browserName: "wry", "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
}

/** Every visible translation editor. CodeMirror mounts one per chapter; only one is shown. */
async function visibleTranslationEditors(driver) {
  let contents = [];
  try { contents = await driver.findElements(By.css(".cm-content[aria-label='Translation Markdown']")); }
  catch (error) { if (error.name === "StaleElementReferenceError") return []; throw error; }
  const visible = [];
  for (const content of contents) {
    try { if (await content.isDisplayed()) visible.push(content); } catch { /* re-rendered */ }
  }
  return visible;
}

/** Edit one character at the start or the end of the working translation through the real
 *  CodeMirror path, then wait for the durable save. Start/end are both outside the sentences so
 *  the edit is a safe word-level change, not a new passage. */
async function editTranslation(driver, helpers, workspace, where, text) {
  await openManuscript(driver);
  const editors = await visibleTranslationEditors(driver);
  assert.equal(editors.length, 1, `expected one visible translation editor, saw ${editors.length}`);
  const editor = editors[0];
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'})", editor);
  await editor.click();
  await driver.actions()
    .keyDown(Key.CONTROL).sendKeys(where === "start" ? Key.HOME : Key.END).keyUp(Key.CONTROL)
    .perform();
  await driver.actions().sendKeys(text).perform();
  await driver.wait(async () => (await helpers.text(savedFact)) === "Saved", 30000,
    "the edit never settled as saved");
  await openTool(driver, "Review & assess");
  return readFileSync(workspace.editionBookPath, "utf8");
}

/** Type a whole translation through the real editor. Words are sent one at a time with an
 *  explicit SPACE key, and line breaks with ENTER: a period followed by a space inside one
 *  sendKeys lost the space under WebKit, and a line break is what the segmenter counts anyway. */
async function typeTranslation(driver, helpers, workspace, lines) {
  await openManuscript(driver);
  const editors = await visibleTranslationEditors(driver);
  assert.equal(editors.length, 1, `expected one visible translation editor, saw ${editors.length}`);
  const editor = editors[0];
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'})", editor);
  await editor.click();
  for (let line = 0; line < lines.length; line++) {
    if (line) await driver.actions().sendKeys(Key.ENTER).perform();
    const words = lines[line].split(" ");
    for (let index = 0; index < words.length; index++) {
      if (index) await driver.actions().sendKeys(Key.SPACE).perform();
      await driver.actions().sendKeys(words[index]).perform();
    }
  }
  await driver.wait(async () => (await helpers.text(savedFact)) === "Saved", 30000,
    "the typed translation never settled as saved");
  return readFileSync(workspace.editionBookPath, "utf8");
}

async function findingRows(driver) {
  const elements = await driver.findElements(rowSelector);
  const rows = [];
  for (const element of elements) {
    const id = (await element.getAttribute("data-testid")).replace("assessment-finding-", "");
    rows.push({ id, element,
      applicability: await element.getAttribute("data-applicability"),
      applyState: await element.getAttribute("data-apply-state") });
  }
  return rows;
}

async function anchorFacts(driver, id) {
  const anchor = await driver.wait(until.elementLocated(By.css(`[data-testid='assessment-finding-${id}-anchor']`)),
    10000, `anchor for finding ${id} missing`);
  return {
    snapshot: await anchor.getAttribute("data-snapshot-id"),
    start: await anchor.getAttribute("data-range-start"),
    end: await anchor.getAttribute("data-range-end"),
    target: await anchor.getAttribute("data-target"),
    contextMatches: await anchor.getAttribute("data-context-matches"),
  };
}

async function applyStateOf(driver, id) {
  const element = await driver.wait(until.elementLocated(
    By.css(`[data-testid='assessment-finding-${id}-apply-state']`)), 10000, `apply-state for ${id} missing`);
  return { state: await element.getAttribute("data-apply-state"), message: (await element.getText()).trim() };
}

try {
  for (const candidate of [1420, port, port + 1, port + 2, port + 3, stubPort]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
  for (let i = 0; i < 100; i++) { try { if ((await fetch("http://127.0.0.1:1420")).ok) break; } catch { /* starting */ } await new Promise(r => setTimeout(r, 100)); }

  // The stub is the substituted boundary; its log is part of the evidence.
  const stubLog = path.join(scratch, "stub.log");
  const stubProcess = start(process.execPath, [path.join(ui, "scripts/fake-assessment-api.js")],
    { env: { ...env, ASSESSMENT_STUB_PORT: String(stubPort) }, stdio: ["ignore", "ignore", "pipe"] });
  stubProcess.stderr.on("data", chunk => { appendFileSync(stubLog, chunk); });
  for (let i = 0; i < 100; i++) {
    try { if ((await fetch(`http://127.0.0.1:${stubPort}/v1/models`)).ok) break; } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  const endpoint = `http://127.0.0.1:${stubPort}/v1`;

  const w = makeLibrary("assessment");
  const connectionsFile = () => path.join(scratch, "data-assess", "iriebook", "connections", "connections.json");
  const driverLog = path.join(scratch, "driver.log");
  let driver = await bootSession(port, w.library, "assess", driverLog);
  let helpers = locatorHelpers(driver, w, connectionsFile);
  let findings = [];
  let anchors = {};
  try {
    await helpers.createEdition("assessment-en");
    await openTool(driver, "Review & assess");
    await helpers.locate(emptyState, 15000, "the panel must start with no report");

    // An edition starts with an empty working translation; assess a real one. The translation
    // mirrors the source's paragraph structure - heading paragraph, then the body - because the
    // pairing is by blank-line passage, and the source snapshot includes the chapter heading.
    const typed = await typeTranslation(driver, helpers, w, ["## Chapter One", "", FIRST, SECOND]);
    assert.ok(typed.includes(FIRST) && typed.includes(SECOND),
      `the working translation must hold both fixture sentences before it is assessed; saw ${JSON.stringify(typed)}`);
    assert.equal((await driver.findElements(reportSection)).length, 0,
      "typing a translation must not create a report");
    await openTool(driver, "Review & assess");

    const connection = await helpers.addStubConnection("Stub assessor", endpoint);
    await helpers.assignRole("Assessor", connection.id, "Stub assessor");

    await helpers.press(startButton, 15000, "Assess this chapter button missing");
    const started = await driver.wait(async () => {
      const state = await helpers.text(statusState);
      if (state) return `state: ${state}`;
      const refusal = await helpers.text(By.css("[data-testid='assessment-start-result']"));
      if (refusal) return `start: ${refusal}`;
      const alert = await helpers.text(By.css("[data-testid='assessment-section'] p[role='alert']"));
      if (alert) return `alert: ${alert}`;
      return false;
    }, 60000).catch(error => `timeout: ${error.message}`);
    assert.ok(String(started).startsWith("state:"), `the assessment did not start: ${started}`);
    await driver.wait(async () => {
      if ((await helpers.text(statusState)) === "Completed") return true;
      const errors = await helpers.text(By.css("[data-testid='assessment-section'] p[role='alert']"));
      if (errors) throw new Error(`the assessment reported an error: ${errors}`);
      return false;
    }, 60000, "the assessment never completed");
    await helpers.locate(reportSection, 15000, "the assessment report never appeared");

    const reportText = await helpers.text(reportSection);
    assert.match(reportText, /Coverage: complete/, `coverage must be complete; saw ${reportText}`);
    assert.equal(await helpers.text(verdict), "Needs attention",
      "a major finding under complete coverage must be needs_attention");
    assert.match(reportText, /2 findings/, `the report must name two findings; saw ${reportText}`);

    findings = await findingRows(driver);
    assert.equal(findings.length, 2, `expected two finding rows, saw ${findings.length}`);
    const states = findings.map(row => row.applicability).sort();
    assert.deepEqual(states, ["no-suggestion", "ready"], `unexpected applicability states: ${states}`);
    const ready = findings.find(row => row.applicability === "ready");
    const unsuggested = findings.find(row => row.applicability === "no-suggestion");
    assert.ok(ready && unsuggested, "both applicability states must be present");

    for (const row of findings) {
      anchors[row.id] = await anchorFacts(driver, row.id);
      assert.ok(anchors[row.id].snapshot, "the anchor must expose the current snapshot id");
      assert.ok(anchors[row.id].start !== null && anchors[row.id].end !== null,
        "a located finding must expose byte offsets");
      assert.ok(Number(anchors[row.id].end) > Number(anchors[row.id].start),
        "the anchor range must be non-empty");
      assert.equal(row.applyState, "idle", "no apply attempt has been made yet");
      assert.equal((await applyStateOf(driver, row.id)).message, "", "the idle message region must be empty");
    }
    assert.equal(anchors[unsuggested.id].target, "the ferry left the harbour", "the target must be the durable quote");
    assert.ok(anchors[ready.id].target, "the ready finding must expose its target");
    // The surface's snapshot id is the assessed translation's: the record and the row must agree.
    const published = readdirSync(w.assessmentsDir).filter(name => name.endsWith(".json"));
    assert.equal(published.length, 1, `expected one published report, saw ${published.length}`);
    const reportFile = JSON.parse(readFileSync(path.join(w.assessmentsDir, published[0]), "utf8"));
    assert.equal(reportFile.provenance.translation, anchors[ready.id].snapshot,
      "the report's translation snapshot must be the one the unchanged surface shows");
    assert.equal(reportFile.provenance.model.provider, "open_ai_compatible",
      "the record must name the substituted endpoint honestly");
    assert.equal(reportFile.provenance.model.model, "stub-reviewer",
      "the record must name the stub model honestly");

    const readyRow = await driver.wait(until.elementLocated(By.css(`li[data-testid='assessment-finding-${ready.id}']`)),
      10000, "ready row missing");
    const previewButtons = await readyRow.findElements(By.xpath(".//button[normalize-space()='Preview correction']"));
    assert.equal(previewButtons.length, 1, "a ready row must offer preview");
    const unsuggestedRow = await driver.wait(until.elementLocated(By.css(`li[data-testid='assessment-finding-${unsuggested.id}']`)),
      10000, "no-suggestion row missing");
    assert.equal((await unsuggestedRow.findElements(By.xpath(".//button[normalize-space()='Preview correction']"))).length, 0,
      "a no-suggestion row must not offer preview");
    assert.ok(await unsuggestedRow.findElements(By.xpath(".//button[normalize-space()='Show in chapter']")),
      "a no-suggestion row must stay navigable");

    await helpers.pressElement(previewButtons[0], "preview button missing");
    const preview = await helpers.locate(By.css(`[data-testid='assessment-preview-${ready.id}']`), 15000,
      "the preview region never appeared");
    assert.match(await preview.getText(), /Replacement/, "the preview must state the replacement");
    console.log("REPORT ok: complete coverage, two findings, one ready with a preview, one navigable without");
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
    await new Promise(resolve => setTimeout(resolve, 1000));
  }

  // ---- A fresh process reads the same findings from disk -------------------
  driver = await bootSession(port + 2, w.library, "assess", driverLog);
  helpers = locatorHelpers(driver, w, connectionsFile);
  try {
    await helpers.openEdition();
    await helpers.locate(reportSection, 20000, "the report must survive a reopen");
    const reopened = await findingRows(driver);
    assert.deepEqual(reopened.map(row => row.id).sort(), findings.map(row => row.id).sort(),
      "reopening must show the same finding ids");
    for (const row of reopened) {
      const facts = await anchorFacts(driver, row.id);
      assert.equal(facts.snapshot, anchors[row.id].snapshot,
        "an unchanged text must keep the same snapshot id");
      assert.equal(facts.start, anchors[row.id].start, "offsets must be identical in an unchanged snapshot");
      assert.equal(facts.end, anchors[row.id].end, "offsets must be identical in an unchanged snapshot");
    }
    console.log("REOPEN ok: same finding ids, snapshot id and offsets from disk, no new run");
    assert.ok(!(await helpers.text(outdatedBanner)), "an unchanged text must not be outdated");

    const readyId = findings.find(row => row.applicability === "ready").id;

    // ---- STALE: an edit BEFORE the anchor invalidates the previewed range ---
    const readyRow = await driver.wait(until.elementLocated(By.css(`li[data-testid='assessment-finding-${readyId}']`)),
      10000, "ready row missing after reopen");
    await helpers.pressElement(
      await readyRow.findElement(By.xpath(".//button[normalize-space()='Preview correction']")),
      "preview button missing after reopen");
    await helpers.locate(By.css(`[data-testid='assessment-preview-${readyId}']`), 15000,
      "the preview region never appeared on reopen");

    const editedOnce = await editTranslation(driver, helpers, w, "start", "X");
    assert.ok(editedOnce.indexOf("X") !== -1 && editedOnce.indexOf("X") < editedOnce.indexOf("Mara counted"),
      "the pre-anchor edit must land before the ready finding's target");
    await driver.wait(async () => (await driver.findElements(outdatedBanner)).length === 1, 20000,
      "an edit after the assessment must mark the report outdated");
    assert.match(await helpers.text(outdatedBanner), /working translation/,
      "the outdated banner must name the changed fact");
    const rowsAfterEdit = await findingRows(driver);
    assert.equal(rowsAfterEdit.length, 2, "an outdated report must keep its findings readable");

    assert.equal(await driver.findElements(By.css(`[data-testid='assessment-preview-${readyId}']`)).then(list => list.length), 0,
      "editing the buffer must discard the older preview instead of offering it for apply");
    assert.equal(readFileSync(w.editionBookPath, "utf8"), editedOnce,
      "discarding the preview must not write anything");
    console.log("STALE ok: the pre-anchor edit marked the report outdated, kept findings readable and discarded the older preview");

    // ---- Re-preview against the current text, then edit after the anchor ---
    const rowAfterEdit = await driver.wait(until.elementLocated(By.css(`li[data-testid='assessment-finding-${readyId}']`)),
      10000, "ready row missing after edit");
    assert.equal(await rowAfterEdit.getAttribute("data-applicability"), "ready",
      "the finding must stay ready after the edit");
    await helpers.pressElement(
      await rowAfterEdit.findElement(By.xpath(".//button[normalize-space()='Preview correction']")),
      "preview button missing after edit");
    await helpers.locate(By.css(`[data-testid='assessment-preview-${readyId}']`), 15000,
      "a fresh preview against the current text never appeared");

    const editedTwice = await editTranslation(driver, helpers, w, "end", "Y");
    assert.ok(editedTwice.endsWith("Y") || editedTwice.trimEnd().endsWith("Y"),
      "the post-anchor edit must land at the end of the document");
    assert.equal(await driver.findElements(By.css(`[data-testid='assessment-preview-${readyId}']`)).then(list => list.length), 0,
      "editing after the anchor must also discard its preview until previewed again");
    assert.equal(readFileSync(w.editionBookPath, "utf8"), editedTwice,
      "discarding the second preview must not write anything");

    // ---- APPLIED: a fresh preview of the current text applies at the right range
    const rowAfterStale = await driver.wait(until.elementLocated(By.css(`li[data-testid='assessment-finding-${readyId}']`)),
      10000, "ready row missing after stale");
    await helpers.pressElement(
      await rowAfterStale.findElement(By.xpath(".//button[normalize-space()='Preview correction']")),
      "preview button missing on the current text");
    const previewAgain = await driver.wait(until.elementLocated(By.css(`[data-testid='assessment-preview-${readyId}']`)),
      15000, "the fresh preview never appeared");
    await helpers.pressElement(
      await previewAgain.findElement(By.xpath(".//button[normalize-space()='Apply correction']")),
      "apply button missing on the fresh preview");
    await driver.wait(async () => (await applyStateOf(driver, readyId)).state === "applied", 20000,
      "a preview of the current text must apply");
    const appliedText = readFileSync(w.editionBookPath, "utf8");
    assert.ok(appliedText.includes("Mara counted the coins a second time"),
      "the applied correction must land on disk");
    assert.ok(appliedText.indexOf("X") !== -1 && appliedText.indexOf("X") < appliedText.indexOf("Mara counted the coins a second time"),
      "the pre-anchor edit must survive the apply");
    assert.ok(appliedText.includes("Y"), "the post-anchor edit must survive the apply");
    assert.ok(appliedText.includes("the ferry left the harbour"),
      "the apply must not touch text outside the previewed range");
    console.log("APPLIED ok: fresh preview on edited text applied at the corrected range beside both edits");

    // ---- The finding's target is gone: absent, with no range and no apply ---
    await driver.wait(async () => {
      const row = await driver.findElement(By.css(`li[data-testid='assessment-finding-${readyId}']`));
      return (await row.getAttribute("data-applicability")) === "absent";
    }, 20000, "applying the correction must leave the finding's target absent");
    const absentRow = await driver.findElement(By.css(`li[data-testid='assessment-finding-${readyId}']`));
    assert.equal(await absentRow.getAttribute("data-range-start"), null,
      "an absent finding must not expose a range");
    assert.equal((await absentRow.findElements(By.xpath(".//button[normalize-space()='Preview correction']"))).length, 0,
      "an absent finding must not offer preview");

    // ---- Duplicating the other target: ambiguous, with no candidate ranges --
    const unsuggestedId = findings.find(row => row.applicability === "no-suggestion").id;
    await editTranslation(driver, helpers, w, "end", " and the ferry left the harbour again.");
    await driver.wait(async () => {
      const row = await driver.findElement(By.css(`li[data-testid='assessment-finding-${unsuggestedId}']`));
      return (await row.getAttribute("data-applicability")) === "ambiguous";
    }, 20000, "a duplicated target must make the finding ambiguous");
    const ambiguousRow = await driver.findElement(By.css(`li[data-testid='assessment-finding-${unsuggestedId}']`));
    assert.equal(await ambiguousRow.getAttribute("data-range-start"), null,
      "an ambiguous finding must not expose a candidate range");
    assert.equal((await ambiguousRow.findElements(By.xpath(".//button[normalize-space()='Apply correction']"))).length, 0,
      "an ambiguous finding must not offer apply");
    console.log("ABSENT/AMBIGUOUS ok: no ranges, no candidate locators, no apply control");

    const observed = (await findingRows(driver)).map(row => row.applyState);
    assert.ok(observed.every(state => ["idle", "applied", "stale"].includes(state)),
      `refused must never be induced natively; saw ${observed}`);
    assert.equal((await driver.findElements(By.css("li[data-applicability='refused']"))).length, 0,
      "refused must never be induced natively");

    const stillPublished = readdirSync(w.assessmentsDir).filter(name => name.endsWith(".json"));
    assert.equal(stillPublished.length, 1, "editing the text must not publish a second report");
    const stubCalls = readFileSync(stubLog, "utf8");
    assert.match(stubCalls, /POST \/v1\/chat\/completions/, "the stub must have served the assessment");
    console.log(`PASS: native assessment journey; fixtures and stub log retained at ${scratch}`);
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
  }
} finally {
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
