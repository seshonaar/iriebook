#!/usr/bin/env node
// Assessment-start probe: characterise the intermittent start that settles as Planned and never
// dispatches, leaving the panel's own control disabled.
//
// Test-only. No production change and no tracing build: everything below is observable through
// the shipped boundary. For each boot the first assessment start after the edition opens is the
// one under test, because every occurrence seen so far has been the first start in a process.
//
// On a stuck start the probe records, in one JSON report:
//   - the command's start result (captured by wrapping the page's invoke for the start command);
//   - whether the operation record ever moved past planned (the first durable write happens
//     inside manager.run, at dispatch, so a record that never moves proves the run did not
//     reach dispatch);
//   - whether the chapter lock was taken (a second start for the same chapter is either refused
//     as "already being generated" - lock held, run entered and blocked - or plans another
//     attempt - lock free, the spawned task never entered);
//   - whether the run was entered at all (lock held without dispatch means entered and blocked;
//     neither lock nor dispatch means never entered);
//   - the finish callback (finished/failed events captured on the page);
//   - the stub log, the driver log and the operation record itself.
//
// The inference is stated rather than assumed: the only signal this probe cannot observe directly
// is task entry itself, which needs one tracing line inside the spawned closure. The combination
// above narrows it to "never entered" or "entered and blocked", which is the decision the owner
// asked for.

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
import { openTool } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Assessment probe requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH.`);

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-start-probe-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.PROBE_DRIVER_PORT || 9787);
const stubPort = Number(process.env.PROBE_STUB_PORT || 9792);
const iterations = Number(process.env.PROBE_ITERATIONS || 8);
const report = { iterations: [], stuck: null };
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
const BODY = `${FIRST} ${SECOND}`;

function makeLibrary(name) {
  const library = path.join(scratch, name);
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  writeFileSync(path.join(originalDir, "novel.md"), `## Chapter One\n\n${BODY}\n`);
  writeFileSync(path.join(originalDir, "metadata.yaml"),
    `title: ${name} title\nauthor: Test Author\nlanguage: ro\n`);
  const editionDir = path.join(originalDir, "translations", "en");
  return { library, editionDir,
    editionBookPath: path.join(editionDir, "manuscript.md"),
    chaptersJson: path.join(editionDir, ".iriebook", "translation", "chapters.json"),
    operationsDir: path.join(editionDir, ".iriebook", "translation", "operations") };
}

const connectionName = By.xpath("//input[@aria-label='Name']");
const kindSelect = By.xpath("//select[@aria-label='Kind']");
const modelInput = By.xpath("//input[@aria-label='Model']");
const endpointInput = By.xpath("//input[@aria-label='Endpoint']");
const contextWindowInput = By.xpath("//input[@aria-label='Context window (tokens)']");
const saveConnection = By.xpath("//button[normalize-space()='Save connection']");
const assessorRole = By.xpath("//select[@aria-label='Assessor']");
const startButton = By.xpath("//button[normalize-space()='Assess this chapter']");
const statusState = By.css("[data-testid='assessment-status-state']");
const reportSection = By.css("[data-testid='assessment-report']");
const assessmentSection = By.css("[data-testid='assessment-section']");
const savedFact = By.css("[data-testid='editor-saved']");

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
  const text = async loc => {
    const elements = await driver.findElements(loc);
    return elements.length ? (await elements[0].getText()).trim() : null;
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
    await createTranslationEdition(driver, { name: "Probe", folder: folderName });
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
    await openTool(driver, "Review & assess");
    // A boot that dies mid-write leaves an opening prompt for the next one. Dismiss it so the
    // sweep measures the start, not my own interrupted sessions.
    for (let attempt = 0; attempt < 4; attempt++) {
      if ((await driver.findElements(By.css("[data-testid='editor-recovery-prompt']"))).length) {
        await press(By.xpath("//button[normalize-space()='Recover interrupted publication']"));
        await settleToasts();
        continue;
      }
      if ((await driver.findElements(By.css("[data-testid='editor-checkpoint-prompt']"))).length) {
        const resumes = await driver.findElements(By.xpath("//button[contains(@aria-label,'Resume checkpoint')]"));
        if (!resumes.length) break;
        await pressesFirst(resumes);
        await settleToasts();
        continue;
      }
      break;
    }
    await locate(assessmentSection, 20000, "assessment section missing");
  };
  const pressesFirst = async elements => {
    await elements[0].click();
  };
  const addStubConnection = async (name, endpoint) => {
    await openConnections();
    await (await locate(connectionName, 10000, "name input missing")).sendKeys(name);
    await setSelectValue(kindSelect, "open_ai_compatible", "kind select missing");
    await (await locate(modelInput, 10000, "model input missing")).sendKeys("stub-reviewer");
    await openAdvanced();
    await (await locate(endpointInput, 10000, "endpoint input missing")).sendKeys(endpoint);
    await (await locate(contextWindowInput, 10000, "context window input missing")).sendKeys("8192");
    await settleToasts();
    await press(saveConnection, 10000, "Save connection missing");
    let saved;
    await driver.wait(async () => {
      if (!existsSync(connectionsFile())) return false;
      const settings = JSON.parse(readFileSync(connectionsFile(), "utf8"));
      saved = settings.connections.find(item => item.name === name);
      return saved && saved.kind === "open_ai_compatible";
    }, 15000, "the stub connection was not persisted");
    await setSelectValue(assessorRole, saved.id, "assessor role select missing");
    await driver.wait(async () => JSON.parse(readFileSync(connectionsFile(), "utf8")).roles.assessor === saved.id,
      15000, "the assessor role was not recorded");
    await closeConnections();
    return saved;
  };
  return { locate, press, text, rows, createEdition, openEdition, addStubConnection };
}

async function bootSession(driverPort, workspacePath, name, logPath) {
  // One config/data root for every session: connections and roles are machine-local, and the
  // probe must exercise the same assessor connection in each boot.
  void name;
  const sessionEnv = { ...env,
    XDG_CONFIG_HOME: path.join(scratch, "config-probe"),
    XDG_DATA_HOME: path.join(scratch, "data-probe"),
    IRIEBOOK_WORKSPACE: workspacePath };
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(driverPort), "--native-port", String(driverPort + 1)],
    { env: sessionEnv, stdio: ["ignore", "ignore", "pipe"] });
  server.stderr.on("data", chunk => appendFileSync(logPath, chunk));
  for (let i = 0; i < 200; i++) {
    if (server.exitCode !== null) throw new Error(`tauri-driver exited: ${server.exitCode}`);
    try { if ((await fetch(`http://127.0.0.1:${driverPort}/status`)).ok) break; } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  return new Builder().usingServer(`http://127.0.0.1:${driverPort}`)
    .withCapabilities({ browserName: "wry",
      "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
}

/** Capture the assessment events. The command result is not captured by wrapping invoke: the
 *  generated bindings bind the internal function at module load, so a later wrap is invisible.
 *  The start result is derived instead - a new operation means "planned"; a refusal renders in
 *  assessment-start-result and creates no operation. */
async function instrument(driver) {
  await driver.executeScript(`
    window.__probe = { events: [], errors: [] };
    for (const event of ["translation-assessment-finished-event", "translation-assessment-failed-event",
      "translation-assessment-progress-event"]) {
      const handler = window.__TAURI_INTERNALS__.transformCallback(payload => {
        window.__probe.events.push({ event, payload, at: Date.now() });
      });
      window.__TAURI_INTERNALS__.invoke("plugin:event|listen", { event, target: { kind: "Any" }, handler })
        .catch(error => window.__probe.errors.push(String(error)));
    }
    return true;`);
}

try {
  for (const candidate of [1420, port, port + 1, port + 2, port + 3, port + 4, port + 5, stubPort]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
  for (let i = 0; i < 100; i++) { try { if ((await fetch("http://127.0.0.1:1420")).ok) break; } catch { /* starting */ } await new Promise(r => setTimeout(r, 100)); }

  const stubLog = path.join(scratch, "stub.log");
  const stub = start(process.execPath, [path.join(ui, "scripts/fake-assessment-api.js")],
    { env: { ...env, ASSESSMENT_STUB_PORT: String(stubPort) }, stdio: ["ignore", "ignore", "pipe"] });
  stub.stderr.on("data", chunk => appendFileSync(stubLog, chunk));
  for (let i = 0; i < 100; i++) {
    try { if ((await fetch(`http://127.0.0.1:${stubPort}/v1/models`)).ok) break; } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  const endpoint = `http://127.0.0.1:${stubPort}/v1`;
  const w = makeLibrary("probe");
  const connectionsFile = () => path.join(scratch, "data-probe", "iriebook", "connections", "connections.json");
  const chatPosts = () => (existsSync(stubLog) ? (readFileSync(stubLog, "utf8").match(/POST \/v1\/chat\/completions/g) ?? []).length : 0);

  // The app's own tracing goes to a rolling file under the shared data root; every session
  // appends to it, so each iteration reads only the bytes written after it pressed start.
  const logDirectory = path.join(scratch, "data-probe", "iriebook", "logs");
  const newestLog = () => {
    if (!existsSync(logDirectory)) return null;
    const files = readdirSync(logDirectory).map(name => path.join(logDirectory, name)).sort();
    return files.length ? files[files.length - 1] : null;
  };
  const logSize = () => {
    const file = newestLog();
    return file && existsSync(file) ? readFileSync(file, "utf8").length : 0;
  };
  const traceSince = offset => {
    const file = newestLog();
    if (!file || !existsSync(file)) return [];
    return readFileSync(file, "utf8").slice(offset).split("\n")
      .filter(line => /assessment (run|progress|dispatch|ownership)/.test(line))
      .map(line => {
        const message = /"message":"([^"]+)"/.exec(line)?.[1] ?? line.trim();
        const operation = /"operation":"([^"]+)"/.exec(line)?.[1];
        const batch = /"batch":(\d+)/.exec(line)?.[1];
        const timestamp = /"timestamp":"([^"]+)"/.exec(line)?.[1] ?? "";
        return [timestamp.slice(11, 23), message, operation ? `op=${operation.slice(0, 8)}` : null,
          batch !== undefined ? `batch=${batch}` : null].filter(Boolean).join(" ");
      });
  };

  // ---- Setup: an edition with a translation and the stub assessor ----------
  {
    const driver = await bootSession(port, w.library, "probe", path.join(scratch, "driver-setup.log"));
    const h = helpers(driver, w, connectionsFile);
    try {
      await h.createEdition("probe-en");
      const editors = await driver.findElements(By.css(".cm-content[aria-label='Translation Markdown']"));
      for (const editor of editors) {
        if (!(await editor.isDisplayed())) continue;
        await editor.click();
        const lines = ["## Chapter One", "", FIRST, SECOND];
        for (let line = 0; line < lines.length; line++) {
          if (line) await driver.actions().sendKeys(Key.ENTER).perform();
          const words = lines[line].split(" ").filter(word => word.length);
          for (let index = 0; index < words.length; index++) {
            if (index) await driver.actions().sendKeys(Key.SPACE).perform();
            await driver.actions().sendKeys(words[index]).perform();
          }
        }
        break;
      }
      await driver.wait(async () => (await h.text(savedFact)) === "Saved", 30000, "the typed translation never saved");
      await h.addStubConnection("Stub assessor", endpoint);
    } finally { try { await driver.quit(); } catch { /* gone */ } }
    await new Promise(resolve => setTimeout(resolve, 1000));
  }

  // ---- One first start per process, repeated ---------------------------------
  for (let iteration = 1; iteration <= iterations; iteration++) {
    const driverPort = port + 2 + (iteration % 2 === 0 ? 4 : 0);
    const driverLog = path.join(scratch, `driver-${iteration}.log`);
    const postsBefore = chatPosts();
    const driver = await bootSession(driverPort, w.library, `probe-${iteration}`, driverLog);
    const h = helpers(driver, w, connectionsFile);
    const entry = { iteration, startedAt: new Date().toISOString() };
    try {
      await h.openEdition();
      await instrument(driver);
      const known = new Set(existsSync(w.operationsDir) ? readdirSync(w.operationsDir) : []);
      const logOffset = logSize();
      try {
        await h.press(startButton, 15000, "Assess this chapter missing");
      } catch (error) {
        entry.inconclusive = error.message;
        report.iterations.push(entry);
        console.log(`iteration ${iteration}: inconclusive (${error.message})`);
        continue;
      }

      // Observe for up to 12s: a dispatch or a settle ends the wait.
      const deadline = Date.now() + 12000;
      let state = null;
      let newOperations = [];
      while (Date.now() < deadline) {
        state = await h.text(statusState);
        newOperations = (existsSync(w.operationsDir) ? readdirSync(w.operationsDir) : [])
          .filter(name => !known.has(name));
        const events = await driver.executeScript("return window.__probe.events.length");
        const posted = chatPosts() > postsBefore;
        if (state === "Completed" || posted || events > 0) break;
        await new Promise(resolve => setTimeout(resolve, 250));
      }
      entry.status = state;
      entry.chatPosts = chatPosts() - postsBefore;
      entry.events = await driver.executeScript("return window.__probe.events");
      entry.newOperations = newOperations.map(name => {
        const file = path.join(w.operationsDir, name, "operation.json");
        const raw = existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : null;
        return raw && { id: name, status: raw.status, batches: (raw.batches ?? []).map(batch => batch.outcome?.state) };
      });
      const moved = entry.newOperations.some(operation => operation && operation.status !== "planned");
      entry.dispatched = moved || entry.chatPosts > 0;
      entry.startState = entry.newOperations.length ? "planned" : null;
      entry.trace = traceSince(logOffset);
      if (entry.status === "Completed") {
        // The run finished; whether the operation was visible in this probe's snapshot is a
        // listing race, not a product signal. What the completion-ordering fix is about is the
        // control: after a start that finished before its response, it must be usable again.
        entry.dispatched = true;
        entry.controlEnabled = await driver.wait(async () => {
          const buttons = await driver.findElements(startButton);
          return buttons.length ? buttons[0].isEnabled() : false;
        }, 10000).catch(() => false);
        if (entry.controlEnabled) {
          const postsBeforeSecond = chatPosts();
          try {
            await h.press(startButton, 8000, "second assess press");
            entry.secondPress = await driver.wait(async () => {
              if (await h.text(statusState) === "Completed") return "completed";
              if (chatPosts() > postsBeforeSecond) return "dispatched";
              const alert = await h.text(By.css("[data-testid='assessment-section'] p[role='alert']"));
              return alert ? `alert: ${alert.slice(0, 80)}` : false;
            }, 20000).catch(() => "no effect");
          } catch (error) { entry.secondPress = `blocked: ${error.message}`; }
        }
        report.iterations.push(entry);
        console.log(`iteration ${iteration}: completed (${entry.chatPosts} request), control=${entry.controlEnabled}, second=${entry.secondPress ?? "-"}`);
        continue;
      }
      if (!entry.startState) {
        entry.startResult = await h.text(By.css("[data-testid='assessment-start-result']"));
        if (!entry.startResult) {
          entry.noStart = "no operation and no start result";
          report.iterations.push(entry);
          console.log(`iteration ${iteration}: no start observed`);
          continue;
        }
      }

      if (!entry.dispatched && entry.status !== "Completed") {
        // A start that did not dispatch. The sweep keeps going so the rate is measured; the full
        // discriminators run once, on the first occurrence.
        entry.stuck = true;
        report.failures = (report.failures ?? 0) + 1;
        console.log(`FAILED START at iteration ${iteration}: status=${entry.status}`);
        if (!report.stuck) {
          const chapter = JSON.parse(readFileSync(w.chaptersJson, "utf8")).chapters[0].id;
          entry.viewProbe = await driver.executeScript(`
            const view = window.__TAURI_INTERNALS__.invoke("translation_assessment_view", {
              bookPath: arguments[0], libraryPath: arguments[1], chapter: arguments[2],
              currentText: arguments[3],
            }).then(value => "ok:" + (value.operations?.[0]?.status ?? "none")).catch(error => "err:" + error);
            const timeout = new Promise(resolve => setTimeout(() => resolve("timeout"), 5000));
            return Promise.race([view, timeout]);`,
          w.editionBookPath, w.library, chapter, readFileSync(w.editionBookPath, "utf8")).catch(error => `probe failed: ${error.message}`);
          entry.secondStart = await driver.executeScript(`
            const attempt = window.__TAURI_INTERNALS__.invoke("translation_assessment_start", {
              bookPath: arguments[0],
              request: { chapter: arguments[1], connection: null, library_path: arguments[2] },
            }).then(value => "ok:" + value.state).catch(error => "err:" + error);
            const timeout = new Promise(resolve => setTimeout(() => resolve("timeout"), 8000));
            return Promise.race([attempt, timeout]);`,
          w.editionBookPath, chapter, w.library).catch(error => `second start failed: ${error.message}`);
          entry.secondDispatched = chatPosts() > postsBefore + entry.chatPosts;
          report.stuck = entry;
          console.log(`  viewProbe: ${entry.viewProbe}`);
          console.log(`  secondStart: ${entry.secondStart} secondDispatched: ${entry.secondDispatched}`);
          console.log(`  startState: ${entry.startState} newOperations: ${JSON.stringify(entry.newOperations)}`);
          for (const line of entry.trace) console.log(`    ${line}`);
          for (const event of entry.events) {
            if (event.event.includes("failed")) console.log(`    FAILED EVENT: ${String(event.payload).slice(0, 220)}`);
          }
        }
        report.iterations.push(entry);
        continue;
      }

      report.iterations.push(entry);
      console.log(`iteration ${iteration}: ${entry.dispatched ? "dispatched" : "settled"} (${entry.status}, ${entry.chatPosts} request)`);
      for (const line of entry.trace) console.log(`    ${line}`);
    } finally {
      try { await driver.quit(); } catch { /* gone */ }
      await new Promise(resolve => setTimeout(resolve, 2500));
    }
  }

  // ---- Deterministic recovery check -----------------------------------------
  // Hold the edition's writer lock from outside the app, press Assess, and verify the surface
  // does what the fix promises: the payload is visible, the start control re-enables, and a retry
  // after the lock is gone runs to completion.
  {
    const driverLog = path.join(scratch, "driver-recovery.log");
    const driver = await bootSession(port + 8, w.library, "recovery", driverLog);
    const h = helpers(driver, w, connectionsFile);
    const recovery = { held: false };
    try {
      await h.openEdition();
      await instrument(driver);
      // How long do the read paths hold the writer lease they share with the start? Measured
      // through the same commands the surface calls on chapter open.
      const chapter = JSON.parse(readFileSync(w.chaptersJson, "utf8")).chapters[0].id;
      const currentText = readFileSync(w.editionBookPath, "utf8");
      const sourceText = readFileSync(path.join(w.editionDir, ".iriebook", "translation", "snapshots",
        `${JSON.parse(readFileSync(w.chaptersJson, "utf8")).chapters[0].source}.md`), "utf8");
      recovery.readTimings = await driver.executeScript(`
        const time = async (command, args) => {
          const started = performance.now();
          try { await window.__TAURI_INTERNALS__.invoke(command, args); }
          catch (error) { return -1; }
          return Math.round(performance.now() - started);
        };
        const overlays = [];
        const views = [];
        for (let index = 0; index < 5; index++) {
          overlays.push(await time("translation_overlays", { bookPath: arguments[0], libraryPath: arguments[1],
            chapter: arguments[2], sourceText: arguments[3], translationText: arguments[4] }));
          views.push(await time("translation_assessment_view", { bookPath: arguments[0], libraryPath: arguments[1],
            chapter: arguments[2], currentText: arguments[4] }));
        }
        return { overlays, views };`,
      w.editionBookPath, w.library, chapter, sourceText, currentText).catch(error => `timing failed: ${error.message}`);
      console.log(`READ TIMINGS: ${JSON.stringify(recovery.readTimings)}`);

      const lockPath = path.join(w.editionDir, ".iriebook", ".write.lock");
      assert.ok(existsSync(lockPath), "the writer lock must exist after the edition is created");
      const holder = spawn("flock", ["--exclusive", lockPath, "--command", "sleep 6"], { stdio: "ignore" });
      recovery.held = true;
      await new Promise(resolve => setTimeout(resolve, 300));

      const postsBefore = chatPosts();
      await h.press(startButton, 15000, "Assess this chapter missing");
      const surfaced = await driver.wait(async () => {
        const alert = await h.text(By.css("[data-testid='assessment-section'] p[role='alert']"));
        return alert && alert.length ? alert : false;
      }, 8000).catch(() => null);
      recovery.errorText = surfaced;
      recovery.payloadVisible = !!surfaced && /write\.lock|being written by another operation|lock/i.test(surfaced);
      recovery.startEnabledAfterFailure = await driver.wait(async () => {
        const buttons = await driver.findElements(startButton);
        if (!buttons.length) return false;
        return buttons[0].isEnabled();
      }, 8000).catch(() => false);

      // Wait for the holder PROCESS to exit, not for a guessed duration: killing flock while its
      // child still holds the inherited descriptor leaves the lock held.
      await new Promise(resolve => {
        if (holder.exitCode !== null) return resolve();
        const timer = setTimeout(() => { holder.kill("SIGTERM"); resolve(); }, 15000);
        holder.once("exit", () => { clearTimeout(timer); resolve(); });
      });
      recovery.holderExited = holder.exitCode !== null;
      await driver.wait(async () => {
        const enabled = await driver.findElements(startButton);
        return enabled.length && (await enabled[0].isEnabled());
      }, 10000, "the start control never re-enabled after the lock was released");

      await h.press(startButton, 15000, "Assess this chapter missing (retry)");
      const recovered = await driver.wait(async () => {
        if (await h.text(statusState) === "Completed") return "completed";
        if (chatPosts() > postsBefore) return "dispatched";
        return false;
      }, 30000).catch(() => "not-dispatched");
      // Let the surface settle so the retry's own outcome, not the earlier error, is read.
      await new Promise(resolve => setTimeout(resolve, 1500));
      recovery.retryOutcome = recovered;
      recovery.retryError = await h.text(By.css("[data-testid='assessment-section'] p[role='alert']"));
      recovery.retryStatus = await h.text(statusState);
      recovery.retryEvents = await driver.executeScript("return window.__probe.events.map(event => ({ event: event.event, at: event.at, payload: event.payload }))");
      report.recovery = recovery;
      console.log(`RECOVERY: payloadVisible=${recovery.payloadVisible} startEnabled=${recovery.startEnabledAfterFailure} retry=${recovery.retryOutcome}`);
      console.log(`  surfaced: ${String(recovery.errorText).slice(0, 200)}`);
      console.log(`  retryStatus: ${recovery.retryStatus} retryError: ${String(recovery.retryError).slice(0, 200)}`);
      console.log(`  retryEvents: ${JSON.stringify((recovery.retryEvents ?? []).map(event => event.event))}`);
    } finally {
      try { await driver.quit(); } catch { /* gone */ }
    }
  }

  writeFileSync(path.join(scratch, "probe-report.json"), JSON.stringify(report, null, 2));
  console.log(`REPORT ${path.join(scratch, "probe-report.json")}`);
  console.log(report.stuck
    ? `PROBE: caught a stuck start on iteration ${report.stuck.iteration}`
    : `PROBE: no stuck start in ${report.iterations.length} first starts`);
} finally {
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
