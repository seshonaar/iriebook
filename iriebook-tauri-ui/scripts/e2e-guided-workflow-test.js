#!/usr/bin/env node
// Native guided chapter-workflow journey: accept -> generate knowledge -> inline review ->
// next chapter in fullscreen, with an explicit return to the translation surface.
//
// The model endpoint is the existing deterministic knowledge fixture. Only the endpoint is
// substituted; the guided UI, the durable operation, approval, and knowledge write are the
// production path.

import assert from "node:assert/strict";
import { createWriteStream, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { randomUUID } from "node:crypto";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition, switchTab, waitForTranslationWorkspace } from "./e2e-translation-creation.js";
import { openManuscript } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), "Native guided-workflow E2E requires WebKitWebDriver.");

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-guided-e2e-"));
const port = Number(process.env.GUIDED_WORKFLOW_DRIVER_PORT || 9820);
const stubPort = Number(process.env.GUIDED_WORKFLOW_STUB_PORT || 9829);
const env = { ...process.env,
  XDG_CONFIG_HOME: path.join(scratch, "config"),
  XDG_DATA_HOME: path.join(scratch, "data") };

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: ["ignore", "ignore", "pipe"], env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}

function makeLibrary() {
  const library = path.join(scratch, "library");
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  writeFileSync(path.join(originalDir, "novel.md"),
    "## Chapter One\n\nThe ferryman kept the lanterns burning while Mara counted the coins.\n\n"
    + "## Chapter Two\n\nThe harbour closed at dusk and the last boat left.\n");
  writeFileSync(path.join(originalDir, "metadata.yaml"),
    "title: Guided workflow\nauthor: Test Author\nlanguage: ro\n");
  return { library, originalDir,
    editionDir: path.join(originalDir, "translations", "en"),
    editionBookPath: path.join(originalDir, "translations", "en", "manuscript.md"),
    knowledgePath: path.join(originalDir, "translations", "en", ".iriebook", "translation", "knowledge.json") };
}

function seedKnowledgeConnection() {
  const id = randomUUID();
  const file = path.join(scratch, "data", "iriebook", "connections", "connections.json");
  mkdirSync(path.dirname(file), { recursive: true });
  writeFileSync(file, JSON.stringify({
    format_version: 3,
    revision: randomUUID(),
    connections: [{
      id,
      name: "Guided knowledge fixture",
      kind: "open_ai_compatible",
      base_url: `http://127.0.0.1:${stubPort}/v1`,
      model: "stub-reviewer",
      capabilities: { model_discovery: true, structured_output: true, cancellation: true, usage_reporting: true },
      context_window: 8192,
      reasoning_effort: "none",
    }],
    roles: { translator: id, assessor: null, knowledge: id },
  }, null, 2));
}

async function bootSession(workspace) {
  const driver = await new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({ browserName: "wry",
      "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
  return driver;
}

const button = text => By.xpath(`//button[normalize-space()='${text}']`);
const chapterButton = text => By.xpath(`//button[starts-with(@data-testid,'chapter-') and @aria-label='${text}']`);
const knowledgeRecord = By.css("[data-testid='knowledge-revision-record']");
const changeRows = By.css("li[data-testid^='knowledge-change-']");
const approval = By.css("[data-testid='knowledge-revision-approval']");
const savedFact = By.css("[data-testid='editor-saved']");
const acceptedFact = By.css("[data-testid='editor-accepted']");
const translationEditor = By.css(".cm-content[aria-label='Translation Markdown']");

async function locate(driver, loc, timeout = 20_000, message) {
  return driver.wait(until.elementLocated(loc), timeout, message ?? `Element not found: ${loc}`);
}
async function press(driver, loc, timeout = 20_000, message) {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      for (const element of await driver.findElements(loc)) {
        if (!(await element.isDisplayed()) || !(await element.isEnabled())) continue;
        await driver.executeScript("arguments[0].scrollIntoView({block: 'center'});", element);
        await element.click();
        return element;
      }
    } catch (error) {
      lastError = error;
      if (!["StaleElementReferenceError", "NoSuchElementError", "ElementNotInteractableError",
        "ElementClickInterceptedError"].includes(error.name)) throw error;
    }
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw lastError ?? new Error(message ?? `could not press ${loc}`);
}
async function visible(driver, loc) {
  for (const element of await driver.findElements(loc)) {
    try { if (await element.isDisplayed()) return element; } catch { /* re-render */ }
  }
  return null;
}
async function waitVisible(driver, loc, timeout = 20_000, message) {
  let found = null;
  await driver.wait(async () => (found = await visible(driver, loc)) !== null, timeout,
    message ?? `${loc} never became visible`);
  return found;
}

// A decision re-renders the change list, so the next row handle must be found
// again. Click by visible label inside the current rows, retrying stale/intercepted
// handles and transient re-renders.
async function pressChangeButton(driver, text, timeout = 20_000) {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      for (const row of await driver.findElements(changeRows)) {
        const buttons = await row.findElements(By.xpath(".//button"));
        if (buttons.length === 0) continue;
        // Only decide an undecided row: a row exposes its selected decision via
        // aria-pressed, so the next call must skip it instead of flipping it.
        const pressed = await Promise.all(buttons.map(button => button.getAttribute("aria-pressed")));
        if (pressed.some(value => value === "true")) continue;
        let match = null;
        for (const button of buttons) {
          if ((await button.getText()).trim() === text) { match = button; break; }
        }
        if (!match) continue;
        if (!(await match.isDisplayed())) continue;
        await driver.executeScript("arguments[0].scrollIntoView({block: 'center'});", match);
        await match.click();
        return;
      }
    } catch (error) {
      lastError = error;
      if (!["StaleElementReferenceError", "NoSuchElementError", "ElementNotInteractableError",
        "ElementClickInterceptedError"].includes(error.name)) throw error;
    }
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw lastError ?? new Error(`change button ${text} was not clickable`);
}

async function ready(url, child) {
  for (let i = 0; i < 200; i++) {
    if (child?.exitCode !== null) throw new Error(`Process exited: ${child.exitCode}`);
    try { if ((await fetch(url)).ok) return; } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw new Error(`Service did not start: ${url}`);
}

try {
  assert(!(await fetch(`http://127.0.0.1:${port}/status`).then(() => true, () => false)), "driver port busy");
  assert(!(await fetch(`http://127.0.0.1:${stubPort}/v1/models`).then(() => true, () => false)), "stub port busy");

  await buildTauriBinary(path.join(ui, "src-tauri", "Cargo.toml"));
  let vite = null;
  try {
    const current = await fetch("http://127.0.0.1:1420");
    if (!current.ok) throw new Error(`Vite returned ${current.status}`);
  } catch {
    vite = start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
    await ready("http://127.0.0.1:1420", vite);
  }

  const stub = start(process.execPath, [path.join(ui, "scripts/fake-knowledge-api.js")],
    { env: { ...env, KNOWLEDGE_STUB_PORT: String(stubPort) } });
  stub.stderr.pipe(createWriteStream(path.join(scratch, "stub.log"), { flags: "a" }));
  await ready(`http://127.0.0.1:${stubPort}/v1/models`, stub);

  const workspace = makeLibrary();
  seedKnowledgeConnection();
  const driver = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(port), "--native-port", String(port + 1)],
    { env: { ...env, IRIEBOOK_WORKSPACE: workspace.library }, stdio: "inherit" });
  await ready(`http://127.0.0.1:${port}/status`, driver);
  const session = await bootSession(workspace);

  try {
    await createTranslationEdition(session, { name: "Guided English", folder: "en", target: "en" });
    await switchTab(session, "Translations");
    await waitForTranslationWorkspace(session);
    await openManuscript(session);

    await press(session, chapterButton("Chapter One"));
    const editor = await waitVisible(session, translationEditor, 20_000, "translation editor missing");
    await editor.click();
    await session.actions().sendKeys("The ferryman kept the lanterns burning while Mara counted the coins.")
      .perform();
    await session.wait(async () => (await (await locate(session, savedFact)).getText()).trim() === "Saved",
      20_000, "translation did not save");

    await press(session, button("Accept chapter"));
    await session.wait(async () => (await (await locate(session, acceptedFact)).getText()).trim() === "Accepted",
      20_000, "chapter did not become accepted");

    await press(session, button("Full screen"));
    await session.wait(async () => (await session.findElements(By.css("dialog[aria-label='Chapter view']"))).length === 1,
      10_000, "fullscreen chapter view did not open before knowledge generation");

    await press(session, button("Generate knowledge"));
    await waitVisible(session, knowledgeRecord, 30_000, "inline knowledge review did not appear");
    const rows = await session.wait(async () => {
      const candidates = [];
      for (const row of await session.findElements(changeRows)) {
        try { if (await row.isDisplayed()) candidates.push(row); } catch { /* re-render */ }
      }
      return candidates.length === 2 ? candidates : false;
    }, 30_000, "guided knowledge suggestions did not appear");

    // Explicitly return from the inline review to the translation surface.
    await press(session, button("Back to translation"));
    await session.wait(async () => !(await visible(session, knowledgeRecord)), 10_000,
      "inline knowledge review did not close");
    assert.ok(await visible(session, translationEditor), "translation surface did not return");

    await press(session, button("Review knowledge suggestions"));
    await waitVisible(session, knowledgeRecord, 10_000, "inline knowledge review did not reopen");
    const reviewRows = await session.wait(async () => {
      const candidates = [];
      for (const row of await session.findElements(changeRows)) {
        try { if (await row.isDisplayed()) candidates.push(row); } catch { /* re-render */ }
      }
      return candidates.length === 2 ? candidates : false;
    }, 20_000, "guided knowledge rows did not reappear");
    assert.equal(reviewRows.length, 2);
    await pressChangeButton(session, "Keep");
    await pressChangeButton(session, "Dismiss");
    try {
      await press(session, button("Save knowledge decisions"));
    } catch (error) {
      const dump = await session.executeScript(`
        return {
          rows: [...document.querySelectorAll("li[data-testid^='knowledge-change-']")].map(row => ({
            id: row.getAttribute("data-testid"),
            buttons: [...row.querySelectorAll("button")].map(button => ({
              text: button.textContent.trim(),
              pressed: button.getAttribute("aria-pressed"),
              disabled: button.disabled,
              displayed: !!button.offsetParent,
            })),
          })),
          save: [...document.querySelectorAll("button")]
            .filter(button => button.textContent.trim() === "Save knowledge decisions")
            .map(button => ({ disabled: button.disabled, displayed: !!button.offsetParent })),
          body: document.body.innerText.slice(0, 400),
        };
      `);
      console.error("[DEBUG] knowledge decisions", JSON.stringify(dump));
      throw error;
    }
    await session.wait(async () => (await session.findElements(approval)).length === 1
      && await (await locate(session, approval)).getAttribute("data-state") === "applied",
      30_000, "guided knowledge decisions were not applied");

    const readKnowledge = () => existsSync(workspace.knowledgePath)
      ? JSON.parse(readFileSync(workspace.knowledgePath, "utf8")) : null;
    await session.wait(async () => {
      const knowledge = readKnowledge();
      return knowledge?.entries?.some(entry => entry.kind?.category === "terminology"
        && entry.kind?.source === "ferryman");
    }, 10_000, "kept guided knowledge was not written");
    const knowledge = readKnowledge();
    assert.equal(knowledge.entries.length, 1, `expected exactly the kept entry, saw ${knowledge.entries.length}`);
    assert.equal(knowledge.entries[0].kind.category, "terminology", "kept entry category changed");
    assert.equal(knowledge.entries[0].kind.source, "ferryman", "kept entry source changed");
    assert.ok(!knowledge.entries.some(entry => entry.kind?.category === "world_fact"),
      "the dismissed world fact was written to durable knowledge");

    await waitVisible(session, button("Next chapter"), 20_000, "guided Next chapter missing");
    await press(session, button("Next chapter"));
    await session.wait(async () => {
      const current = await visible(session, By.css("[data-testid^='chapter-'][aria-current='page']"));
      return current && (await current.getText()).includes("Chapter Two");
    }, 20_000, "guided Next chapter did not select Chapter Two");
    assert.equal((await session.findElements(By.css("dialog[aria-label='Chapter view']"))).length, 1,
      "Next chapter did not stay in fullscreen");

    console.log(`PASS: guided fullscreen accept -> knowledge -> inline decision -> next chapter; fixtures retained at ${scratch}`);
  } finally {
    try { await session.quit(); } catch { /* gone */ }
  }
} finally {
  for (const child of owned.reverse()) child.kill("SIGTERM");
}
