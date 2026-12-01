#!/usr/bin/env node
// Native M4.12 knowledge-review journey (revision run, approval, durable truth).
//
// SCOPE. Slice evidence at the revision it runs on; not the M4.13 matrix and not a seal.
//
// The model endpoint is substituted: the review needs a `{"changes":[...]}` answer and the shipped
// deterministic provider echoes the prompt. Prompt assembly, resolution, approval and the durable
// knowledge write are the production path. See fake-knowledge-api.js.
//
// Asserts:
// 1. Without an accepted chapter the start control is disabled and knowledge-revision-no-acceptance
//    explains why; no operation exists.
// 2. With no knowledge role and no translator role the start command refuses BEFORE creating an
//    operation (the role fallback's refusal path).
// 3. A run reaches a completed record with one row per proposal, carrying action, category,
//    targets and rationale.
// 4. Accepting the item and approving publishes exactly one knowledge revision: one entry with the
//    proposed kind, a rotated revision id, and nothing else added.
// 5. A valid no-change answer approves as no_change and does NOT rotate the knowledge revision.
//
// NOT covered here, stated rather than implied: the donor import surface needs a native file
// dialog to choose the donor path, which WebDriver cannot drive; that journey needs either a typed
// path affordance or a documented IPC route.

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
import { openTool } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native knowledge E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH.`);

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-knowledge-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.KNOWLEDGE_DRIVER_PORT || 9797);
const stubPort = Number(process.env.KNOWLEDGE_STUB_PORT || 9793);
const env = { ...process.env, TMPDIR: tmpDir,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}

const FIRST = "The lanterns were still burning when the ferry left the harbour.";
const SECOND = "Mara counted the coins twice and trusted neither the count nor the ferryman.";

function makeLibrary(name) {
  const library = path.join(scratch, name);
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  writeFileSync(path.join(originalDir, "novel.md"), `## Chapter One\n\n${FIRST} ${SECOND}\n`);
  writeFileSync(path.join(originalDir, "metadata.yaml"), `title: ${name} title\nauthor: Test Author\nlanguage: ro\n`);
  const editionDir = path.join(originalDir, "translations", "en");
  return { library, editionDir,
    editionBookPath: path.join(editionDir, "manuscript.md"),
    chaptersJson: path.join(editionDir, ".iriebook", "translation", "chapters.json"),
    knowledgePath: path.join(editionDir, ".iriebook", "translation", "knowledge.json"),
    operationsDir: path.join(editionDir, ".iriebook", "translation", "operations") };
}

const knowledgePanel = By.css("[data-testid='knowledge-panel']");
const revisionSection = By.css("[data-testid='knowledge-revision']");
const noAcceptance = By.css("[data-testid='knowledge-revision-no-acceptance']");
const revisionStart = By.xpath("//button[normalize-space()='Review accepted chapter']");
const revisionRecord = By.css("[data-testid='knowledge-revision-record']");
const revisionOperation = By.css("[data-testid='knowledge-revision-operation']");
const approveButton = By.css("[data-testid='knowledge-revision-approve']");
const approval = By.css("[data-testid='knowledge-revision-approval']");
const changeRows = By.css("li[data-testid^='knowledge-change-']");
const nameInput = By.xpath("//input[@aria-label='Name']");
const kindSelect = By.xpath("//select[@aria-label='Kind']");
const modelInput = By.xpath("//input[@aria-label='Model']");
const endpointInput = By.xpath("//input[@aria-label='Endpoint']");
const contextWindow = By.xpath("//input[@aria-label='Context window (tokens)']");
const saveConnection = By.xpath("//button[normalize-space()='Save connection']");
const knowledgeRole = By.xpath("//select[@aria-label='Knowledge']");
const acceptChapter = By.xpath("//button[normalize-space()='Accept chapter']");
const savedFact = By.css("[data-testid='editor-saved']");
const assessmentSection = By.css("[data-testid='assessment-section']");

function helpers(driver, workspace, connectionsFile) {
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
    await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
    await driver.wait(until.elementIsVisible(element), 5000);
    await driver.wait(until.elementIsEnabled(element), 20000, `control never became enabled: ${m ?? "element"}`);
    await element.click();
    return element;
  };
  const text = async (loc, attempts = 3) => {
    for (let attempt = 1; attempt <= attempts; attempt++) {
      try {
        const elements = await driver.findElements(loc);
        return elements.length ? (await elements[0].getText()).trim() : null;
      } catch (error) {
        // The panel re-renders on every event; a stale handle is a retry, not a failure.
        if (error.name !== "StaleElementReferenceError" || attempt === attempts) throw error;
        await new Promise(resolve => setTimeout(resolve, 150));
      }
    }
    return null;
  };
  const rows = async () => {
    try { return (await driver.findElements(By.css("li[data-testid='book-item']"))).length; } catch { return -1; }
  };
  const setSelectValue = async (loc, value, m) => {
    const element = await locate(loc, 10000, m);
    await driver.executeScript(
      "const s=arguments[0]; s.value=arguments[1];"
      + "s.dispatchEvent(new Event('input',{bubbles:true}));"
      + "s.dispatchEvent(new Event('change',{bubbles:true}));", element, value);
    await driver.wait(async () => (await element.getAttribute("value")) === value, 5000, `${m} never took ${value}`);
  };
  const openConnections = async () => {
    await openSettingsConnections(driver, press, locate);
  };
  const closeConnections = async () => {
    await closeSettings(driver, press);
  };
  const openAdvanced = async () => {
    const details = await locate(By.css("[data-testid='advanced-settings']"), 10000, "advanced settings missing");
    if ((await driver.executeScript("return arguments[0].open", details)) !== true) {
      await press(By.css("[data-testid='advanced-settings'] > summary"));
    }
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
  const createEdition = async folderName => {
    await createTranslationEdition(driver, { name: "Knowledge", folder: folderName });
    await driver.wait(async () => (await rows()) === 2, 20000, "Edition row did not appear");
    await press(By.xpath(`//li[@data-book-path='${workspace.editionBookPath}']//div[contains(@class,'font-medium')]`));
    await openTranslations();
    await driver.wait(async () => existsSync(workspace.chaptersJson), 15000, "editorial state not initialized");
  };
  const openEdition = async () => {
    await settleToasts();
    await press(By.xpath("//button[@role='tab' and normalize-space()='Books']"));
    await press(By.xpath(`//li[@data-book-path='${workspace.editionBookPath}']//div[contains(@class,'font-medium')]`));
    await openTranslations();
    await openTool(driver, "Knowledge");
    await locate(knowledgePanel, 20000, "knowledge panel missing");
  };
  const addStubConnection = async (name, endpoint) => {
    await openConnections();
    await (await locate(nameInput, 10000, "name input missing")).sendKeys(name);
    await setSelectValue(kindSelect, "open_ai_compatible", "kind select missing");
    await (await locate(modelInput, 10000, "model input missing")).sendKeys("stub-reviewer");
    await openAdvanced();
    await (await locate(endpointInput, 10000, "endpoint input missing")).sendKeys(endpoint);
    await (await locate(contextWindow, 10000, "context window input missing")).sendKeys("8192");
    await settleToasts();
    await press(saveConnection, 10000, "Save connection missing");
    let saved;
    await driver.wait(async () => {
      if (!existsSync(connectionsFile())) return false;
      const settings = JSON.parse(readFileSync(connectionsFile(), "utf8"));
      saved = settings.connections.find(item => item.name === name);
      return saved && saved.kind === "open_ai_compatible";
    }, 15000, "the knowledge connection was not persisted");
    await setSelectValue(knowledgeRole, saved.id, "knowledge role select missing");
    await driver.wait(async () => JSON.parse(readFileSync(connectionsFile(), "utf8")).roles.knowledge === saved.id,
      15000, "the knowledge role was not recorded");
    await closeConnections();
    return saved;
  };
  return { locate, press, text, rows, createEdition, openEdition, addStubConnection, settleToasts };
}

async function bootSession(driverPort, workspacePath, logPath, name = "knowledge") {
  // A session per scenario, with its own machine-local config: the app remembers the last
  // workspace, and a shared config would show one library's books in the other session.
  const sessionEnv = { ...env, IRIEBOOK_WORKSPACE: workspacePath,
    XDG_CONFIG_HOME: path.join(scratch, `config-${name}`),
    XDG_DATA_HOME: path.join(scratch, `data-${name}`) };
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(driverPort), "--native-port", String(driverPort + 1)],
    { env: sessionEnv, stdio: ["ignore", "ignore", "pipe"] });
  // Drain asynchronously: a synchronous append inside the data handler can block the pipe, and the
  // app's tracer then blocks on stderr while holding its subscriber lock - which looks exactly like
  // a lock stall in the traces.
  const logStream = createWriteStream(logPath, { flags: "a" });
  server.stderr.pipe(logStream);
  for (let i = 0; i < 200; i++) {
    if (server.exitCode !== null) throw new Error(`tauri-driver exited: ${server.exitCode}`);
    try { if ((await fetch(`http://127.0.0.1:${driverPort}/status`)).ok) break; } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  return new Builder().usingServer(`http://127.0.0.1:${driverPort}`)
    .withCapabilities({ browserName: "wry",
      "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
}

/** Capture the review events and the app's trace slice so a run that never settles names itself. */
async function instrument(driver) {
  await driver.executeScript(`
    window.__probe = { events: [] };
    for (const event of ["knowledge-revision-finished-event",
      "knowledge-revision-failed-event", "knowledge-revision-progress-event"]) {
      const handler = window.__TAURI_INTERNALS__.transformCallback(payload => {
        window.__probe.events.push({ event, payload, at: Date.now() });
      });
      window.__TAURI_INTERNALS__.invoke("plugin:event|listen", { event, target: { kind: "Any" }, handler })
        .catch(() => { /* event name may differ; the timeout dump shows what exists */ });
    }
    return true;`);
}

async function recordState(driver) {
  for (let attempt = 1; attempt <= 3; attempt++) {
    try {
      const record = await driver.findElements(revisionRecord);
      if (!record.length) return null;
      return await record[0].getAttribute("data-status");
    } catch (error) {
      if (error.name !== "StaleElementReferenceError" || attempt === 3) throw error;
      await new Promise(resolve => setTimeout(resolve, 150));
    }
  }
  return null;
}

/** Wait for a terminal record. If the surface never updates, remount the panel once and
 *  retry: that distinguishes "the run did not settle" from "the surface did not refresh". */
async function waitForRecord(driver, helpers, label, remount, statuses = ["proposed", "applied", "no_change"], trace = () => []) {
  const deadline = Date.now() + 30000;
  while (Date.now() < deadline) {
    const state = await recordState(driver);
    // Record statuses are draft/proposed/applying/applied/no_change; "proposed" is the terminal
    // state of a finished review that is waiting for decisions.
    if (statuses.includes(state)) return { state, remounted: false };
    await new Promise(resolve => setTimeout(resolve, 250));
  }
  const operation = await driver.executeScript(
    "return document.querySelector(\"[data-testid='knowledge-revision-operation']\")?.getAttribute('data-status')");
  if (remount) {
    await remount();
    const again = Date.now() + 20000;
    while (Date.now() < again) {
      const state = await recordState(driver);
      if (statuses.includes(state)) {
        return { state, remounted: true, operationBeforeRemount: operation };
      }
      await new Promise(resolve => setTimeout(resolve, 250));
    }
  }
  const events = await driver.executeScript("return window.__probe?.events ?? []");
  const boundaries = trace();
  assert.fail(`${label} never completed (operation ${operation}); events: ${JSON.stringify(events).slice(0, 400)}; `
    + `trace boundaries: ${JSON.stringify(boundaries)}`);
}

async function typeTranslation(driver, helpers, workspace, lines) {
  const editors = await driver.findElements(By.css(".cm-content[aria-label='Translation Markdown']"));
  let editor = null;
  for (const candidate of editors) if (await candidate.isDisplayed()) { editor = candidate; break; }
  assert.ok(editor, "the translation editor must be visible");
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'})", editor);
  await editor.click();
  for (let line = 0; line < lines.length; line++) {
    if (line) await driver.actions().sendKeys(Key.ENTER).perform();
    const words = lines[line].split(" ").filter(word => word.length);
    for (let index = 0; index < words.length; index++) {
      if (index) await driver.actions().sendKeys(Key.SPACE).perform();
      await driver.actions().sendKeys(words[index]).perform();
    }
  }
  await driver.wait(async () => (await helpers.text(savedFact)) === "Saved", 30000, "the translation never saved");
  return readFileSync(workspace.editionBookPath, "utf8");
}

const readKnowledge = workspace => existsSync(workspace.knowledgePath)
  ? JSON.parse(readFileSync(workspace.knowledgePath, "utf8")) : null;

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
  const stub = start(process.execPath, [path.join(ui, "scripts/fake-knowledge-api.js")],
    { env: { ...env, KNOWLEDGE_STUB_PORT: String(stubPort) }, stdio: ["ignore", "ignore", "pipe"] });
  stub.stderr.pipe(createWriteStream(stubLog, { flags: "a" }));
  const setMode = async mode => {
    const response = await fetch(`http://127.0.0.1:${stubPort}/v1/mode`, {
      method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ mode }) });
    assert.ok(response.ok, `the stub refused mode ${mode}`);
  };
  for (let i = 0; i < 100; i++) {
    try { if ((await fetch(`http://127.0.0.1:${stubPort}/v1/models`)).ok) break; } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  const endpoint = `http://127.0.0.1:${stubPort}/v1`;

  // One review per acceptance is the product rule (a second review for the same acceptance is
  // refused as already learned), so each scenario gets its own edition in its own library.
  let sessionIndex = 0;
  const session = async (name, folder, scenario) => {
    const w = makeLibrary(name);
    const connectionsFile = () => path.join(scratch, `data-${name}`, "iriebook", "connections", "connections.json");
    // A fresh driver port per session: a quit does not free the port at once.
    const driver = await bootSession(port + sessionIndex++ * 2, w.library,
      path.join(scratch, `driver-${name}.log`), name);
    const h = helpers(driver, w, connectionsFile);
    // Read the SYNCHRONOUS fmt layer: the app's stderr, captured by tauri-driver. The JSON file
    // layer is a non_blocking appender and may drop or reorder events under load, which would make
    // a lossy log look like a lock stall.
    const stderrLog = path.join(scratch, `driver-${name}.log`);
    const logSize = () => existsSync(stderrLog) ? readFileSync(stderrLog, "utf8").length : 0;
    const traceSince = offset => {
      if (!existsSync(stderrLog)) return [];
      return readFileSync(stderrLog, "utf8").slice(offset).split("\n")
        .filter(line => /knowledge revision|operation (run driver|progress|prepare|runs begin|dispatch|writer lease)|translation write lock/.test(line))
        .map(line => {
          const message = /"message":"([^"]+)"/.exec(line)?.[1] ?? line.trim();
          const span = /"span":\{"name":"([^"]+)"/.exec(line)?.[1];
          const spanOperation = /"span":\{[^}]*"operation":"([^"]+)"/.exec(line)?.[1];
          const tag = /"tag":"([^"]+)"/.exec(line)?.[1];
          return [message, tag ? `tag=${tag}` : null, span ? `span=${span}` : null,
            spanOperation ? `spanop=${spanOperation.slice(0, 8)}` : null].filter(Boolean).join(" ");
        });
    };
    try {
      await h.createEdition(folder);
      await typeTranslation(driver, h, w, ["## Chapter One", "", `${FIRST} ${SECOND}`]);
      // Typing needs the manuscript surface; the knowledge tool opens after the wording exists.
      await openTool(driver, "Knowledge");
      await h.locate(assessmentSection, 15000, "the workspace never finished opening");
      await instrument(driver);
      const logOffset = logSize();
      await scenario({ driver, helpers: h, workspace: w,
        trace: () => traceSince(logOffset) });
    } finally {
      try { await driver.quit(); } catch { /* gone */ }
      await new Promise(resolve => setTimeout(resolve, 1500));
    }
  };

  // ---- Scenario 1: no acceptance, role refusal, a valid no-change review ----
  await session("knowledge-nochange", "knowledge-nochange-en", async ({ driver, helpers: h, workspace: w, trace }) => {
    assert.ok(await h.text(noAcceptance), "a chapter without acceptance must explain the missing input");
    const startButton = await driver.findElement(revisionStart);
    assert.equal(await startButton.isEnabled(), false, "the review must not start without an acceptance");
    assert.equal(existsSync(w.operationsDir) ? readdirSync(w.operationsDir).length : 0, 0,
      "no operation may exist before a review is started");

    const refusal = await driver.executeScript(`
      return window.__TAURI_INTERNALS__.invoke("translation_knowledge_revision_start", {
        bookPath: arguments[0],
        request: { chapter: arguments[1], acceptance: null, library_path: arguments[2], connection: null },
      }).then(value => "ok:" + JSON.stringify(value)).catch(error => "err:" + error);`,
    w.editionBookPath, JSON.parse(readFileSync(w.chaptersJson, "utf8")).chapters[0].id, w.library);
    assert.ok(String(refusal).startsWith("err:"), `a review with no role must be refused; saw ${refusal}`);
    assert.equal(existsSync(w.operationsDir) ? readdirSync(w.operationsDir).length : 0, 0,
      "a refused review must not create an operation");

    await h.press(acceptChapter, 15000, "Accept chapter missing");
    await driver.wait(async () => !(await h.text(noAcceptance)), 20000,
      "accepting the chapter must clear the no-acceptance note");
    await h.addStubConnection("Stub reviewer", endpoint);

    await setMode("nochange");
    await h.press(revisionStart, 15000, "Review accepted chapter missing");
    await driver.wait(async () => (await h.text(revisionOperation)) !== null, 30000,
      "the review operation never appeared");
    const noChange = await waitForRecord(driver, h, "the no-change review", () => h.openEdition(), ["proposed"], trace);
    assert.equal(noChange.remounted, false,
      "the panel must refresh after the review finishes, without a remount");
    assert.equal((await driver.findElements(changeRows)).length, 0, "a no-change review must propose no rows");
    await h.press(approveButton, 15000, "Approve accepted changes missing");
    // The approval region can appear before its state settles, so poll for the value itself
    // rather than reading it once; a late write is a wait, not a failure.
    const noChangeState = await driver.wait(async () => {
      const elements = await driver.findElements(approval);
      if (!elements.length) return false;
      try {
        const state = await elements[0].getAttribute("data-state");
        return state === "no_change" ? state : false;
      } catch (error) {
        if (error.name === "StaleElementReferenceError") return false;
        throw error;
      }
    }, 30000).catch(() => null);
    if (noChangeState !== "no_change") {
      const observed = await driver.executeScript(
        "return document.querySelector(\"[data-testid='knowledge-revision-approval']\")?.getAttribute('data-state')");
      assert.fail(`a no-change approval must report no_change; saw ${observed}`);
    }
    assert.equal(readKnowledge(w), null, "no_change must not create or rotate a knowledge revision");
    console.log("NO_CHANGE ok: approval recorded without creating a knowledge revision");
  });

  // ---- Scenario 2: an answering review publishes exactly what was accepted --
  // A probe run can stop after the first review: the stall has always been the first start in a
  // process, so the second scenario only doubles the time per boot.
  if (process.env.KNOWLEDGE_ONLY_FIRST !== "1") await session("knowledge-applied", "knowledge-applied-en", async ({ driver, helpers: h, workspace: w, trace }) => {
    await h.press(acceptChapter, 15000, "Accept chapter missing");
    await driver.wait(async () => !(await h.text(noAcceptance)), 20000,
      "accepting the chapter must clear the no-acceptance note");
    await h.addStubConnection("Stub reviewer", endpoint);

    const before = readKnowledge(w);
    assert.equal(before, null, "the edition must start with no knowledge file");
    await setMode("add");
    await h.press(revisionStart, 15000, "Review accepted chapter missing");
    await driver.wait(async () => (await h.text(revisionOperation)) !== null, 30000,
      "the review operation never appeared");
    const first = await waitForRecord(driver, h, "the review", () => h.openEdition(), ["proposed"], trace);
    assert.equal(first.remounted, false,
      "the panel must refresh after the review finishes, without a remount");

    const rows = await driver.findElements(changeRows);
    assert.equal(rows.length, 2, `expected two proposed changes, saw ${rows.length}`);
    const row = rows[0];
    assert.equal(await row.getAttribute("data-action"), "add", "the row must carry the proposed action");
    const rowText = await row.getText();
    assert.match(rowText, /ferryman/, `the row must name the proposed target; saw ${rowText}`);
    assert.match(rowText, /terminology/i, `the row must name the category; saw ${rowText}`);
    const changeId = (await row.getAttribute("data-testid")).replace("knowledge-change-", "");
    // Reject the other item explicitly: the approval must not publish it.
    const rejectedRow = rows[1];
    const rejectedId = (await rejectedRow.getAttribute("data-testid")).replace("knowledge-change-", "");
    await h.press(By.xpath(`//li[@data-testid='knowledge-change-${rejectedId}']//button[normalize-space()='Reject item']`),
      10000, "each row must offer a reject decision");

    await h.press(By.xpath(`//li[@data-testid='knowledge-change-${changeId}']//button[normalize-space()='Accept item']`),
      10000, "each row must offer an accept decision");
    const acceptedPressed = await row.findElement(By.xpath(".//button[normalize-space()='Accept item']"))
      .getAttribute("aria-pressed");
    assert.equal(acceptedPressed, "true", "accepting an item must be reflected on the row");
    await h.press(approveButton, 15000, "Approve accepted changes missing");
    await driver.wait(async () => (await driver.findElements(approval)).length === 1, 15000,
      "approval must report a state");
    const approvalState = await (await driver.findElement(approval)).getAttribute("data-state");
    assert.equal(approvalState, "applied", `approving an accepted change must apply it; saw ${approvalState}`);

    const after = readKnowledge(w);
    assert.ok(after, "an applied approval must write the knowledge file");
    assert.notEqual(after.revision, before?.revision ?? null, "the knowledge revision must rotate once");
    assert.equal(after.entries.length, 1,
      `expected exactly the accepted entry, saw ${after.entries.length}`);
    assert.ok(!after.entries.some(candidate =>
      candidate.kind.category === "world_fact"),
    "a rejected proposal must be absent from the knowledge file");
    const entry = after.entries[0];
    assert.equal(entry.kind.category, "terminology", "the accepted entry must keep its category");
    assert.equal(entry.kind.source, "ferryman", "the accepted entry must keep its source term");
    assert.equal(entry.kind.preferred, "ferryman", "the accepted entry must keep its preferred term");
    assert.equal(entry.status, "active", "an accepted entry must be active");
    assert.notEqual(entry.id, changeId, "the entry id is durable, not the proposal row id");
    console.log("APPLIED ok: one revision, exactly the accepted entry, revision rotated");
  });

  const stubCalls = readFileSync(stubLog, "utf8");
  assert.match(stubCalls, /POST \/v1\/chat\/completions/, "the stub must have served the reviews");
  console.log(`PASS: native knowledge review journey; fixtures retained at ${scratch}`);
} finally {
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
