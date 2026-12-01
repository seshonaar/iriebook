#!/usr/bin/env node
// Generation first-start probe, built on the same shape as the assessment probe now that the
// detached run progress driver is shared.
//
// Test-only. No production change, no tracing build beyond the shared driver's own lines.
// One first start per process, because that is where the assessment start used to fail: a boot
// opens the edition, plans the chapter, and presses Translate exactly once.
//
// For each boot it records: the start's observable outcome (dispatch/completion), the trace slice
// written after the press (shared driver entry/progress plus any manager lines), the failed-event
// payload when a start fails, and - when a start fails - whether the control re-enables and a
// second press dispatches.
//
// The generation provider is deterministic/echo: this probe is about the start path, not about a
// model, so no HTTP stub is involved.

import assert from "node:assert/strict";
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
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
assert(existsSync(nativeDriver), `Generation probe requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH.`);

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-generation-start-probe-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.PROBE_DRIVER_PORT || 9795);
const iterations = Number(process.env.PROBE_ITERATIONS || 20);
const report = { iterations: [], failures: 0, stuck: null };
const env = { ...process.env, TMPDIR: tmpDir,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };

const owned = [];
function startProcess(binary, args, options = {}) {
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
    operationsDir: path.join(editionDir, ".iriebook", "translation", "operations") };
}

const generationSection = By.css("[data-testid='generation-section']");
const planButton = By.xpath("//button[@aria-label='Prepare translation']");
const startButton = By.xpath("//button[@aria-label='Translate this chapter']");
const planSummary = By.css("[data-testid='plan-summary']");
const statusText = By.css("[data-testid='generation-status']");
const outcomeText = By.css("[data-testid='generation-outcome']");
const connectionName = By.xpath("//input[@aria-label='Name']");
const kindSelect = By.xpath("//select[@aria-label='Kind']");
const modelInput = By.xpath("//input[@aria-label='Model']");
const contextWindowInput = By.xpath("//input[@aria-label='Context window (tokens)']");
const saveConnection = By.xpath("//button[normalize-space()='Save connection']");
const translatorRole = By.xpath("//select[@aria-label='Translator']");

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
    await openTool(driver, "Translate");
    for (let attempt = 0; attempt < 4; attempt++) {
      if ((await driver.findElements(By.css("[data-testid='editor-recovery-prompt']"))).length) {
        await press(By.xpath("//button[normalize-space()='Recover interrupted publication']"));
        await settleToasts();
        continue;
      }
      if ((await driver.findElements(By.css("[data-testid='editor-checkpoint-prompt']"))).length) {
        const resumes = await driver.findElements(By.xpath("//button[contains(@aria-label,'Resume checkpoint')]"));
        if (!resumes.length) break;
        await resumes[0].click();
        await settleToasts();
        continue;
      }
      break;
    }
    await locate(generationSection, 20000, "generation section missing");
  };
  const addEchoConnection = async name => {
    await openConnections();
    await (await locate(connectionName, 10000, "name input missing")).sendKeys(name);
    await setSelectValue(kindSelect, "deterministic", "kind select missing");
    await (await locate(modelInput, 10000, "model input missing")).sendKeys("deterministic/echo");
    await openAdvanced();
    await (await locate(contextWindowInput, 10000, "context window input missing")).sendKeys("8192");
    await settleToasts();
    await press(saveConnection, 10000, "Save connection missing");
    let saved;
    await driver.wait(async () => {
      if (!existsSync(connectionsFile())) return false;
      const settings = JSON.parse(readFileSync(connectionsFile(), "utf8"));
      saved = settings.connections.find(item => item.name === name);
      return saved && saved.kind === "deterministic";
    }, 15000, "the echo connection was not persisted");
    await setSelectValue(translatorRole, saved.id, "translator role select missing");
    await driver.wait(async () => JSON.parse(readFileSync(connectionsFile(), "utf8")).roles.translator === saved.id,
      15000, "the translator role was not recorded");
    await closeConnections();
    return saved;
  };
  return { locate, press, text, rows, createEdition, openEdition, addEchoConnection };
}

async function bootSession(driverPort, workspacePath, name, logPath) {
  void name;
  const sessionEnv = { ...env, IRIEBOOK_WORKSPACE: workspacePath };
  const server = startProcess(process.env.TAURI_DRIVER_PATH || "tauri-driver",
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

async function instrument(driver) {
  await driver.executeScript(`
    window.__probe = { events: [], errors: [] };
    for (const event of ["translation-generation-finished-event", "translation-generation-failed-event",
      "translation-generation-progress-event"]) {
      const handler = window.__TAURI_INTERNALS__.transformCallback(payload => {
        window.__probe.events.push({ event, payload, at: Date.now() });
      });
      window.__TAURI_INTERNALS__.invoke("plugin:event|listen", { event, target: { kind: "Any" }, handler })
        .catch(error => window.__probe.errors.push(String(error)));
    }
    return true;`);
}

try {
  for (const candidate of [1420, port, port + 1, port + 2, port + 3]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  startProcess(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
  for (let i = 0; i < 100; i++) { try { if ((await fetch("http://127.0.0.1:1420")).ok) break; } catch { /* starting */ } await new Promise(r => setTimeout(r, 100)); }

  const w = makeLibrary("probe");
  const connectionsFile = () => path.join(scratch, "data", "iriebook", "connections", "connections.json");
  const logDirectory = path.join(scratch, "data", "iriebook", "logs");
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
      .filter(line => /operation (run driver|progress)|dispatch|ownership/.test(line))
      .map(line => {
        const message = /"message":"([^"]+)"/.exec(line)?.[1] ?? line.trim();
        const operation = /"operation":"([^"]+)"/.exec(line)?.[1];
        return [message, operation ? `op=${operation.slice(0, 8)}` : null].filter(Boolean).join(" ");
      });
  };

  // ---- Setup: one edition with an echo translator ---------------------------
  {
    const driver = await bootSession(port, w.library, "setup", path.join(scratch, "driver-setup.log"));
    const h = helpers(driver, w, connectionsFile);
    try {
      await h.createEdition("probe-en");
      await h.addEchoConnection("Offline echo");
    } finally { try { await driver.quit(); } catch { /* gone */ } }
    await new Promise(resolve => setTimeout(resolve, 2000));
  }

  // ---- One first start per process -----------------------------------------
  for (let iteration = 1; iteration <= iterations; iteration++) {
    const driverLog = path.join(scratch, `driver-${iteration}.log`);
    const entry = { iteration, startedAt: new Date().toISOString() };
    // Reset the durable attempts so every boot plans and starts fresh; the editorial text stays.
    if (existsSync(w.operationsDir)) rmSync(w.operationsDir, { recursive: true, force: true });
    const driver = await bootSession(port + 2 + (iteration % 2 === 0 ? 4 : 0), w.library, `run-${iteration}`, driverLog);
    const h = helpers(driver, w, connectionsFile);
    try {
      await h.openEdition();
      await instrument(driver);
      const logOffset = logSize();
      try {
        await h.press(planButton, 15000, "Prepare translation missing");
        await h.locate(planSummary, 15000, "planning produced no summary");
        await h.press(startButton, 15000, "Translate this chapter missing");
      } catch (error) {
        entry.inconclusive = error.message;
        report.iterations.push(entry);
        console.log(`iteration ${iteration}: inconclusive (${error.message})`);
        continue;
      }

      const deadline = Date.now() + 15000;
      let status = null;
      while (Date.now() < deadline) {
        status = await h.text(statusText);
        const events = await driver.executeScript("return window.__probe.events.length");
        if (status === "Completed" || status === "Incomplete" || events > 0) break;
        await new Promise(resolve => setTimeout(resolve, 250));
      }
      entry.status = status;
      entry.outcome = await h.text(outcomeText);
      entry.events = await driver.executeScript("return window.__probe.events");
      entry.trace = traceSince(logOffset);
      const operations = existsSync(w.operationsDir) ? readdirSync(w.operationsDir) : [];
      entry.operations = operations.map(name => {
        const file = path.join(w.operationsDir, name, "operation.json");
        if (!existsSync(file)) return null;
        const raw = JSON.parse(readFileSync(file, "utf8"));
        return { id: name, status: raw.status,
          batches: (raw.batches ?? []).map(batch => batch.outcome?.state) };
      }).filter(Boolean);
      entry.dispatched = entry.operations.some(operation =>
        operation.status !== "planned" || operation.batches.some(state => state !== "planned"));
      const failed = (entry.events ?? []).find(event => event.event.includes("failed"));
      entry.failedPayload = failed ? String(failed.payload) : null;

      if (!entry.dispatched) {
        report.failures += 1;
        console.log(`FAILED START at iteration ${iteration}: status=${status} payload=${entry.failedPayload}`);
        for (const line of entry.trace) console.log(`    ${line}`);
        entry.controlEnabled = await driver.wait(async () => {
          const buttons = await driver.findElements(startButton);
          return buttons.length ? buttons[0].isEnabled() : false;
        }, 10000).catch(() => false);
        if (entry.controlEnabled) {
          try {
            await h.press(startButton, 8000, "second translate press");
            entry.secondPress = await driver.wait(async () => {
              if (["Completed", "Incomplete"].includes(await h.text(statusText))) return "settled";
              return false;
            }, 20000).catch(() => "no effect");
          } catch (error) { entry.secondPress = `blocked: ${error.message}`; }
        }
        report.stuck ??= entry;
        report.iterations.push(entry);
        continue;
      }

      entry.controlEnabled = await driver.wait(async () => {
        const buttons = await driver.findElements(planButton);
        return buttons.length ? buttons[0].isEnabled() : false;
      }, 10000).catch(() => false);
      report.iterations.push(entry);
      console.log(`iteration ${iteration}: dispatched (${status}), plan control=${entry.controlEnabled}`);
    } finally {
      try { await driver.quit(); } catch { /* gone */ }
      await new Promise(resolve => setTimeout(resolve, 2000));
    }
  }

  writeFileSync(path.join(scratch, "probe-report.json"), JSON.stringify(report, null, 2));
  console.log(`REPORT ${path.join(scratch, "probe-report.json")}`);
  // A probe that never reached the journey is not a passing probe.
  if (report.iterations.length > 0 && report.iterations.every(entry => entry.inconclusive)) {
    throw new Error("every probe iteration was inconclusive; the generation journey never ran");
  }
  console.log(report.failures
    ? `PROBE: ${report.failures} failed generation start(s) in ${report.iterations.length}`
    : `PROBE: no failed generation start in ${report.iterations.length} first starts`);
} finally {
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
