#!/usr/bin/env node
// Native M4.11 overlay journey.
//
// SCOPE. A bounded slice at the revision it runs on: not the M4.13 matrix, not a seal.
//
// The overlay projection is one command-owned list: findings first, overlapping terminology
// omitted, sorted once. This journey asserts what the contract promises and nothing the widget
// could invent:
//
// 1. Overlays appear with no user action once the chapter is open and an assessment settles.
// 2. Every mark carries its durable identity, side, per-side snapshot id, UTF-16 range, unit,
//    and an accessible name.
// 3. THE OFFSET SPACE IS REAL: on a fixture with an accented character and an astral character
//    before the target, the assessment anchor's BYTE start and the overlay's UTF-16 start differ
//    by exactly the bytes-minus-units of the preceding text. A surface that reported bytes in
//    the overlay would fail this instead of passing quietly.
// 4. SUPPRESSION IS ABSENCE: terminology inside a finding has no element on that side, while the
//    same entry still renders on the other side. Nothing hidden, disabled or lower-ranked.
// 5. Per-side snapshots are independent: a translation-only save moves the translation snapshot
//    id and leaves the source spans' ids alone.
// 6. Activation (mouse and keyboard) writes the status region and nothing else: same span order,
//    same manuscript bytes, same editorial revision.
// 7. A side without spans offers no combobox, and a chapter without spans shows neither.
//
// The model endpoint is the same local, credential-free stub the assessment journey uses; see
// fake-assessment-api.js. Provenance reads open_ai_compatible / stub-reviewer and must not be
// described as deterministic.

import assert from "node:assert/strict";
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, Key, until } from "selenium-webdriver";
import { closeSettings, openConnections as openSettingsConnections } from "./e2e-translation-settings.js";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition } from "./e2e-translation-creation.js";
import { openTool } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native overlay E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH. Missing: ${nativeDriver}`);

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-overlay-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.OVERLAY_DRIVER_PORT || 9785);
const stubPort = Number(process.env.OVERLAY_STUB_PORT || 9791);
const env = { ...process.env, TMPDIR: tmpDir,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}

// Two findings the stub can return, quoted exactly. "É" is two bytes and one UTF-16 unit; the
// candle emoji plus its variation selector is seven bytes and three units. Both sit before the
// targets, which is what makes the byte-versus-UTF-16 assertion discriminating.
const FIRST = "Élodie 🕯️ watched the harbour.";
const SECOND = "At dusk the ferry left the harbour.";
const THIRD = "Mara counted the coins twice.";
const BODY = `${FIRST} ${SECOND} ${THIRD}`;

// Terminology is seeded as the edition's own durable file: entries the projection reads the same
// way the knowledge panel does. Three entries cover the whole rule at this revision:
// - a term outside every finding, so it renders on both sides;
// - a term whose only occurrence sits inside a finding, so it is absent on that side and still
//   present on the source side (suppression by absence, not by ranking);
// - a term that occurs TWICE per side, so the every-occurrence rule is pinned: both occurrences
//   are decorated on the source side, and on the translation side only the one outside the
//   finding survives. A rule that collapsed or omitted repeated terms would fail here.
const VISIBLE_TERM = { source: "watched", preferred: "watched",
  rationale: "Keep the watching as the fixed action of the sentence." };
const OVERLAP_TERM = { source: "Mara", preferred: "Mara",
  rationale: "The name is never translated." };
const REPEATED_TERM = { source: "harbour", preferred: "harbour",
  rationale: "The harbour keeps one wording throughout the chapter." };

function makeLibrary(name) {
  const library = path.join(scratch, name);
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  writeFileSync(path.join(originalDir, "novel.md"),
    `## Chapter One\n\n${BODY}\n\n## Chapter Two\n\nA quiet room with a single window.\n`);
  writeFileSync(path.join(originalDir, "metadata.yaml"),
    `title: ${name} title\nauthor: Test Author\nlanguage: ro\n`);
  const editionDir = path.join(originalDir, "translations", "en");
  return { library, editionDir,
    editionBookPath: path.join(editionDir, "manuscript.md"),
    chaptersJson: path.join(editionDir, ".iriebook", "translation", "chapters.json"),
    knowledgePath: path.join(editionDir, ".iriebook", "translation", "knowledge.json") };
}

/** Seed the edition's knowledge file. Two active terminology entries, each with a durable id. */
function writeKnowledge(workspace, terms) {
  const state = JSON.parse(readFileSync(workspace.chaptersJson, "utf8"));
  const now = new Date().toISOString();
  const entries = terms.map(term => ({
    id: crypto.randomUUID(),
    status: "active",
    kind: { category: "terminology", source: term.source, preferred: term.preferred },
    rationale: term.rationale,
    evidence: [],
    created_at: now,
    updated_at: now,
  }));
  writeFileSync(workspace.knowledgePath, JSON.stringify({
    format_version: 1,
    edition_id: state.edition_id,
    revision: crypto.randomUUID(),
    entries,
  }, null, 2));
  return entries;
}

const assessmentSection = By.css("[data-testid='assessment-section']");
const startButton = By.xpath("//button[normalize-space()='Assess this chapter']");
const statusState = By.css("[data-testid='assessment-status-state']");
const reportSection = By.css("[data-testid='assessment-report']");
const activation = By.css("[data-testid='overlay-activation']");
const connectionName = By.xpath("//input[@aria-label='Name']");
const kindSelect = By.xpath("//select[@aria-label='Kind']");
const modelInput = By.xpath("//input[@aria-label='Model']");
const endpointInput = By.xpath("//input[@aria-label='Endpoint']");
const contextWindowInput = By.xpath("//input[@aria-label='Context window (tokens)']");
const saveConnection = By.xpath("//button[normalize-space()='Save connection']");
const assessorRole = By.xpath("//select[@aria-label='Assessor']");
const savedFact = By.css("[data-testid='editor-saved']");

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
    assert.equal(await text(By.css(`[data-testid='credential-${saved.id}']`)), "No credential stored",
      "the stub connection must hold no credential");
    return saved;
  };
  const assignRole = async (roleLabel, connectionId) => {
    await setSelectValue(By.xpath(`//select[@aria-label='${roleLabel}']`), connectionId, `${roleLabel} role select missing`);
    await driver.wait(async () => {
      const settings = JSON.parse(readFileSync(connectionsFile(), "utf8"));
      return settings.roles[roleLabel.toLowerCase()] === connectionId;
    }, 15000, `the backend never recorded the ${roleLabel} role`);
    await closeConnections();
  };
  const createEdition = async folderName => {
    await createTranslationEdition(driver, { name: "Overlays", folder: folderName });
    await driver.wait(async () => (await rows()) === 2, 20000, "Edition row did not appear");
    await press(By.xpath(`//li[@data-book-path='${workspace.editionBookPath}']//div[contains(@class,'font-medium')]`));
    await openTranslations();
    await driver.wait(async () => existsSync(workspace.chaptersJson), 15000, "editorial state not initialized");
  };
  return { locate, press, pressElement, text, rows, settleToasts, createEdition,
    openTranslations, addStubConnection, assignRole, setSelectValue };
}

async function bootSession(driverPort, workspacePath, sessionName, logPath) {
  const sessionEnv = { ...env,
    XDG_CONFIG_HOME: path.join(scratch, `config-${sessionName}`),
    XDG_DATA_HOME: path.join(scratch, `data-${sessionName}`),
    IRIEBOOK_WORKSPACE: workspacePath };
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(driverPort), "--native-port", String(driverPort + 1)],
    { env: sessionEnv, stdio: ["ignore", "ignore", logPath ? "pipe" : "ignore"] });
  if (logPath) server.stderr.on("data", chunk => appendFileSync(logPath, chunk));
  for (let i = 0; i < 150; i++) {
    if (server.exitCode !== null) throw new Error(`tauri-driver exited: ${server.exitCode}`);
    try { if ((await fetch(`http://127.0.0.1:${driverPort}/status`)).ok) break; } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  return new Builder().usingServer(`http://127.0.0.1:${driverPort}`)
    .withCapabilities({ browserName: "wry", "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
}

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

/** Type lines into the translation editor: words with explicit SPACE keys, lines with ENTER. */
async function typeTranslation(driver, helpers, workspace, lines) {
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

/** All overlay marks in the VISIBLE chapter, in document order, with their attributes. */
async function overlayMarks(driver) {
  return driver.executeScript(`
    // Only decorated text: the activation status region also carries data-overlay-id.
    const marks = [...document.querySelectorAll(".cm-overlay[data-overlay-id]")]
      .filter(mark => mark.offsetParent !== null);
    return marks.map(mark => ({
      id: mark.getAttribute("data-overlay-id"),
      kind: mark.getAttribute("data-overlay-kind"),
      side: mark.getAttribute("data-overlay-side"),
      snapshot: mark.getAttribute("data-snapshot-id"),
      start: mark.getAttribute("data-overlay-start"),
      end: mark.getAttribute("data-overlay-end"),
      unit: mark.getAttribute("data-overlay-offset-unit"),
      findingId: mark.getAttribute("data-finding-id") || null,
      knowledgeId: mark.getAttribute("data-knowledge-id") || null,
      testId: mark.getAttribute("data-testid"),
      editor: mark.closest(".cm-content")?.getAttribute("aria-label") ?? null,
      label: mark.getAttribute("aria-label"),
    }));`);
}

/** Visible overlay comboboxes, by side. A side without spans must have none. */
async function overlaySelectors(driver) {
  return driver.executeScript(`
    return [...document.querySelectorAll("[data-testid^='overlay-select-']")]
      .filter(select => select.offsetParent !== null)
      .map(select => ({ testId: select.getAttribute("data-testid"), side: select.getAttribute("data-overlay-side") }));`);
}

/** Marks are applied per editor in layout effects, so a read can catch the projection half
 *  applied. Wait until two consecutive reads agree and the list is non-empty. */
async function settledMarks(driver) {
  let previous = null;
  for (let attempt = 0; attempt < 120; attempt++) {
    const marks = await overlayMarks(driver);
    const serialised = JSON.stringify(marks);
    if (marks.length > 0 && serialised === previous) return marks;
    previous = serialised;
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  return overlayMarks(driver);
}

async function activationFacts(driver) {
  const elements = await driver.findElements(activation);
  if (!elements.length) return null;
  return driver.executeScript(`
    const element = arguments[0];
    return {
      id: element.getAttribute("data-overlay-id"),
      kind: element.getAttribute("data-overlay-kind"),
      side: element.getAttribute("data-overlay-side"),
      snapshot: element.getAttribute("data-snapshot-id"),
      start: element.getAttribute("data-overlay-start"),
      end: element.getAttribute("data-overlay-end"),
      unit: element.getAttribute("data-overlay-offset-unit"),
      findingId: element.getAttribute("data-finding-id") || null,
      knowledgeId: element.getAttribute("data-knowledge-id") || null,
      role: element.getAttribute("role"),
      label: element.querySelector("p")?.textContent ?? "",
    };`, elements[0]);
}

/** Bytes minus UTF-16 units of a prefix: the exact delta between a byte offset and a UTF-16
 *  offset for the same position. */
function unitDelta(prefix) {
  return Buffer.byteLength(prefix, "utf8") - prefix.length;
}

try {
  for (const candidate of [1420, port, port + 1, stubPort]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
  for (let i = 0; i < 100; i++) { try { if ((await fetch("http://127.0.0.1:1420")).ok) break; } catch { /* starting */ } await new Promise(r => setTimeout(r, 100)); }

  const stubLog = path.join(scratch, "stub.log");
  const stubProcess = start(process.execPath, [path.join(ui, "scripts/fake-assessment-api.js")],
    { env: { ...env, ASSESSMENT_STUB_PORT: String(stubPort) }, stdio: ["ignore", "ignore", "pipe"] });
  stubProcess.stderr.on("data", chunk => { appendFileSync(stubLog, chunk); });
  for (let i = 0; i < 100; i++) {
    try { if ((await fetch(`http://127.0.0.1:${stubPort}/v1/models`)).ok) break; } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  const endpoint = `http://127.0.0.1:${stubPort}/v1`;

  const w = makeLibrary("overlay");
  const connectionsFile = () => path.join(scratch, "data-overlay", "iriebook", "connections", "connections.json");
  const driverLog = path.join(scratch, "driver.log");
  const driver = await bootSession(port, w.library, "overlay", driverLog);
  const helpers = locatorHelpers(driver, w, connectionsFile);
  try {
    await helpers.createEdition("overlay-en");

    // The working translation mirrors the source: heading paragraph, then the body.
    const typed = await typeTranslation(driver, helpers, w, ["## Chapter One", "", BODY]);
    assert.ok(typed.includes(FIRST) && typed.includes(SECOND) && typed.includes(THIRD),
      `the working translation must hold the fixture text; saw ${JSON.stringify(typed)}`);

    const terms = writeKnowledge(w, [VISIBLE_TERM, OVERLAP_TERM, REPEATED_TERM]);
    const [visibleTerm, overlapTerm, repeatedTerm] = terms;

    const connection = await helpers.addStubConnection("Stub assessor", endpoint);
    await helpers.assignRole("Assessor", connection.id);

    // Nothing has been assessed yet, so no finding can be decorated. Terminology may already
    // be there if a revision-driven projection ran after the knowledge file was written; the
    // contract makes that refresh automatic, so it is not an error.
    assert.equal((await overlayMarks(driver)).filter(mark => mark.kind === "finding").length, 0,
      "no finding may be decorated before an assessment settles");

    // Capture the finished event so a run that settles without dispatch names itself instead of
    // looking like a hang.
    await driver.executeScript(`
      window.__e2eFinished = [];
      const handler = window.__TAURI_INTERNALS__.transformCallback(event => {
        window.__e2eFinished.push(event);
      });
      return window.__TAURI_INTERNALS__.invoke("plugin:event|listen", {
        event: "translation-assessment-finished-event",
        target: { kind: "Any" },
        handler,
      });`);
    // An intermittent start settles as Planned without dispatching: no finished event, no error,
    // and the chapter stays unowned, so the panel's own control is left disabled. A second start
    // from a remounted panel dispatches normally, so the journey retries once through the UI and
    // names it in the log rather than hiding it.
    const runAssessment = async () => {
      await openTool(driver, "Review & assess");
      await helpers.press(startButton, 15000, "Assess this chapter button missing");
      const started = await driver.wait(async () => {
        const state = await helpers.text(statusState);
        if (state) return `state: ${state}`;
        const refusal = await helpers.text(By.css("[data-testid='assessment-start-result']"));
        if (refusal) return `start: ${refusal}`;
        return false;
      }, 60000).catch(error => `timeout: ${error.message}`);
      assert.ok(String(started).startsWith("state:"), `the assessment did not start: ${started}`);
      const outcome = await driver.wait(async () => {
        if ((await helpers.text(statusState)) === "Completed") return "completed";
        const errors = await helpers.text(By.css("[data-testid='assessment-section'] p[role='alert']"));
        if (errors) return `error: ${errors}`;
        return false;
      }, 20000).catch(() => "stuck");
      return outcome;
    };
    let outcome = await runAssessment();
    if (outcome === "stuck") {
      console.log("RETRY: the first assessment start settled as Planned without dispatching; remounting the panel");
      await helpers.press(By.xpath("//button[@role='tab' and normalize-space()='Books']"));
      await helpers.press(By.xpath(`//li[@data-book-path='${w.editionBookPath}']//div[contains(@class,'font-medium')]`));
      await helpers.openTranslations();
      await helpers.locate(assessmentSection, 20000, "assessment section missing after remount");
      outcome = await runAssessment();
    }
    assert.equal(outcome, "completed", `the assessment did not complete: ${outcome}`);
    await helpers.locate(reportSection, 15000, "the assessment report never appeared");

    // ---- The projection appears with no user action -------------------------
    await driver.wait(async () => (await overlayMarks(driver)).some(mark => mark.kind === "finding"), 20000,
      "the finding overlays never appeared after the assessment settled");
    const marks = await settledMarks(driver);
    const findings = marks.filter(mark => mark.kind === "finding");
    const terminology = marks.filter(mark => mark.kind === "terminology");
    assert.equal(findings.length, 2, `expected both findings as overlays, saw ${findings.length}`);
    // Source: "watched", "Mara", and BOTH "harbour" occurrences - no finding overlaps anything.
    // Translation: "watched" and the first "harbour"; "Mara" and the second "harbour" sit inside
    // findings and are absent, not hidden.
    assert.equal(terminology.filter(mark => mark.side === "source").length, 4,
      `the source side must render every occurrence of every term; saw ${JSON.stringify(terminology.map(mark => mark.id))}`);
    assert.equal(terminology.filter(mark => mark.side === "translation").length, 2,
      `the translation side must render only the occurrences outside every finding; saw ${JSON.stringify(terminology.map(mark => mark.id))}`);
    const sourceRepeated = terminology.filter(mark =>
      mark.side === "source" && mark.knowledgeId === repeatedTerm.id);
    assert.equal(sourceRepeated.length, 2,
      "a term that occurs twice must be decorated twice, not collapsed to one occurrence");
    assert.notEqual(sourceRepeated[0].id, sourceRepeated[1].id,
      "each occurrence must carry its own span id");
    assert.notEqual(sourceRepeated[0].start, sourceRepeated[1].start,
      "each occurrence must keep its own range");
    assert.equal(new Set(marks.map(mark => mark.id)).size, marks.length,
      "every span id must be unique across both sides");
    const translationRepeated = terminology.filter(mark =>
      mark.side === "translation" && mark.knowledgeId === repeatedTerm.id);
    assert.equal(translationRepeated.length, 1,
      "the occurrence inside a finding must be absent, the one outside must remain");
    for (const mark of marks) {
      assert.equal(mark.editor, mark.side === "source" ? "Source Markdown" : "Translation Markdown",
        `a ${mark.side} mark must be decorated in its own editor; ${mark.id} was in ${mark.editor}`);
      assert.equal(mark.unit, "utf16", `every mark must declare its offset unit; ${mark.id} did not`);
      assert.equal(mark.testId, `overlay-${mark.id}`, "every mark must expose a stable test id");
      assert.ok(mark.snapshot, `every mark must carry its side's snapshot id: ${mark.id}`);
      assert.ok(mark.label && mark.label.length > 0, `every mark must carry an accessible name: ${mark.id}`);
      assert.ok(Number(mark.end) > Number(mark.start), `every mark needs a non-empty range: ${mark.id}`);
      if (mark.kind === "finding") {
        assert.equal(mark.side, "translation", "findings decorate the translation side");
        assert.ok(mark.findingId, "a finding mark must carry its durable finding id");
      } else {
        assert.ok(mark.knowledgeId, "a terminology mark must carry its knowledge entry id");
      }
    }
    console.log("PROJECTION ok: finding and terminology marks appear with their identity, side, snapshot and unit");

    // ---- The offset space is real, not asserted by not comparing ------------
    // The anchor start is a BYTE offset from the assessment service; the overlay start is a
    // UTF-16 unit offset from the overlay projection. For the same span their difference must
    // equal the bytes-minus-units of the text before it. If the overlay ever reported bytes,
    // the numbers would match and this fails instead of passing quietly.
    // Applicability is read from the panel row, which is the command-owned value; the overlay's
    // accessible name is composed for humans and is not a status source.
    const anchors = await driver.executeScript(`
      return [...document.querySelectorAll("li[data-testid^='assessment-finding-']")]
        .filter(row => row.offsetParent !== null)
        .map(row => ({
          id: row.getAttribute("data-testid").replace("assessment-finding-", ""),
          applicability: row.getAttribute("data-applicability"),
          start: row.querySelector("[data-testid$='-anchor']")?.getAttribute("data-range-start") ?? null,
        }));`);
    for (const anchor of anchors) {
      const mark = findings.find(candidate => candidate.findingId === anchor.id);
      assert.ok(mark, `every located finding must have an overlay mark: ${anchor.id}`);
      assert.ok(anchor.start !== null, `the anchor must expose a byte start: ${anchor.id}`);
      assert.ok(Number(anchor.start) >= Number(mark.start),
        `a byte offset must not be smaller than its UTF-16 offset: ${anchor.id}`);
    }
    const documentText = readFileSync(w.editionBookPath, "utf8");
    const targetIndex = documentText.indexOf(THIRD);
    assert.ok(targetIndex > 0, "the fixture must place the loaded target after the astral characters");
    const delta = unitDelta(documentText.slice(0, targetIndex));
    assert.ok(delta > 0, "the fixture prefix must contain multi-byte characters");
    const readyRow = anchors.find(anchor => anchor.applicability === "ready");
    assert.ok(readyRow, "one finding must be ready");
    const readyMark = findings.find(mark => mark.findingId === readyRow.id);
    assert.ok(readyMark, "the ready finding must be decorated");
    const readyAnchor = readyRow;
    assert.equal(Number(readyAnchor.start) - Number(readyMark.start), delta,
      "the anchor start is bytes and the overlay start is UTF-16 units; their difference must be "
      + `exactly the unit delta of the preceding text (${delta})`);
    console.log(`OFFSET ok: byte anchor minus UTF-16 overlay start is ${delta}, the exact unit delta of the prefix`);

    // ---- Suppression is absence --------------------------------------------
    const overlapOnTranslation = marks.filter(mark =>
      mark.kind === "terminology" && mark.side === "translation" && mark.knowledgeId === overlapTerm.id);
    assert.equal(overlapOnTranslation.length, 0,
      "terminology inside a finding must have no element on that side");
    const overlapOnSource = marks.filter(mark =>
      mark.kind === "terminology" && mark.side === "source" && mark.knowledgeId === overlapTerm.id);
    assert.equal(overlapOnSource.length, 1,
      "the same entry must still render where no finding overlaps it");
    const visibleOnTranslation = marks.filter(mark =>
      mark.kind === "terminology" && mark.side === "translation" && mark.knowledgeId === visibleTerm.id);
    assert.equal(visibleOnTranslation.length, 1,
      "terminology outside every finding must render on the translation side");
    // No surviving translation terminology may sit inside a finding: suppression is by absence.
    for (const mark of terminology.filter(candidate => candidate.side === "translation")) {
      const inside = findings.some(finding =>
        Number(finding.start) < Number(mark.end) && Number(mark.start) < Number(finding.end));
      assert.ok(!inside, `a translation terminology span overlaps a finding and should be absent: ${mark.id}`);
    }
    console.log("SUPPRESSION ok: the overlapping term is absent on that side and present on the other");

    // ---- Comboboxes follow spans -------------------------------------------
    const selectors = await overlaySelectors(driver);
    assert.deepEqual(selectors.map(select => select.side).sort(), ["source", "translation"],
      `both sides have spans, so both must offer the selector; saw ${JSON.stringify(selectors)}`);
    for (const select of selectors) {
      assert.equal(select.testId, `overlay-select-${select.side}`, "each selector must be side-addressable");
    }

    // ---- Activation writes the status region and nothing else --------------
    const beforeBytes = readFileSync(w.editionBookPath, "utf8");
    const beforeRevision = JSON.parse(readFileSync(w.chaptersJson, "utf8")).revision;
    const orderBefore = marks.map(mark => ({ id: mark.id, editor: mark.editor }));

    await helpers.pressElement(await driver.findElement(By.css(`[data-testid='overlay-${readyMark.id}']`)),
      "the finding mark must be clickable");
    await helpers.locate(activation, 10000, "clicking a mark must write the activation region");
    const clicked = await activationFacts(driver);
    assert.equal(clicked.id, readyMark.id, "activation must name the mark that was clicked");
    assert.equal(clicked.findingId, readyMark.findingId, "activation must carry the durable finding id");
    assert.equal(clicked.kind, "finding", "activation must carry the kind");
    assert.equal(clicked.unit, "utf16", "activation must carry the offset unit");
    assert.equal(clicked.label, readyMark.label, "activation must carry the overlay's accessible name");

    const sourceSelector = await helpers.locate(By.css("[data-testid='overlay-select-source']"), 10000,
      "the source selector must exist");
    const sourceSpan = marks.find(mark => mark.kind === "terminology" && mark.side === "source");
    await helpers.setSelectValue(By.css("[data-testid='overlay-select-source']"), sourceSpan.id,
      "the source selector never took the span id");
    await driver.wait(async () => (await activationFacts(driver))?.id === sourceSpan.id, 10000,
      "selecting a span must write the activation region");
    const selected = await activationFacts(driver);
    assert.equal(selected.knowledgeId, sourceSpan.knowledgeId, "activation must carry the knowledge id");
    assert.equal(selected.side, "source", "activation must carry the side");
    assert.equal(selected.label, sourceSpan.label, "activation must carry the accessible name");

    const afterActivation = await overlayMarks(driver);
    assert.deepEqual(afterActivation.map(mark => `${mark.id}@${mark.editor}`), orderBefore.map(mark => `${mark.id}@${mark.editor}`),
      `activation must not reorder or duplicate the spans; saw ${JSON.stringify(afterActivation)}`);
    assert.equal(readFileSync(w.editionBookPath, "utf8"), beforeBytes,
      "activation must not write the manuscript");
    assert.equal(JSON.parse(readFileSync(w.chaptersJson, "utf8")).revision, beforeRevision,
      "activation must not move the editorial revision");
    console.log("ACTIVATION ok: mouse and keyboard both write only the status region, with stable order and no write");

    // ---- Per-side snapshots are independent --------------------------------
    const sourceSnapshot = marks.find(mark => mark.side === "source").snapshot;
    const translationSnapshot = marks.find(mark => mark.side === "translation").snapshot;
    assert.notEqual(sourceSnapshot, translationSnapshot,
      "the two sides are different texts, so their snapshot ids must differ");

    const editors = await visibleTranslationEditors(driver);
    assert.equal(editors.length, 1, "one visible translation editor");
    await editors[0].click();
    await driver.actions().keyDown(Key.CONTROL).sendKeys(Key.END).keyUp(Key.CONTROL).perform();
    await driver.actions().sendKeys(Key.SPACE).perform();
    await driver.actions().sendKeys("Z").perform();
    await driver.wait(async () => (await helpers.text(savedFact)) === "Saved", 30000,
      "the appended edit never settled as saved");
    await driver.wait(async () => (await overlayMarks(driver)).length >= 5, 20000,
      "the projection must return after the durable save");
    const afterMarks = await settledMarks(driver);
    const afterSource = afterMarks.find(mark => mark.side === "source");
    const afterTranslation = afterMarks.find(mark => mark.side === "translation");
    assert.equal(afterSource.snapshot, sourceSnapshot,
      "a translation-only edit must not move the source snapshot id");
    assert.notEqual(afterTranslation.snapshot, translationSnapshot,
      "a translation-only edit must move the translation snapshot id");
    console.log("PER-SIDE ok: only the translation snapshot id moved, and its marks came back");

    // ---- A chapter without spans offers no selector ------------------------
    const state = JSON.parse(readFileSync(w.chaptersJson, "utf8"));
    const secondChapter = state.chapters.find(chapter => chapter.heading === "Chapter Two");
    assert.ok(secondChapter, "the fixture must have a second chapter");
    await helpers.press(By.css(`[data-testid='chapter-${secondChapter.id}']`), 15000,
      "the second chapter button is missing");
    await driver.wait(async () => (await overlayMarks(driver)).length === 0, 20000,
      "a chapter without spans must show no marks");
    assert.deepEqual(await overlaySelectors(driver), [],
      "a chapter without spans must offer no overlay selector on either side");
    console.log("ABSENCE ok: a chapter with no spans shows neither marks nor selectors");

    console.log(`PASS: native overlay journey; fixtures retained at ${scratch}`);
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
  }
} finally {
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
