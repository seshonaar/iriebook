#!/usr/bin/env node
// Native M2 startup-prompt journey (bounded handoff scope): the three distinct
// editorial opening states, driven through real app processes against real
// disk states.
//
// Phase A - clean saved reopen: settled wording, fresh app process, workspace
//   opens directly with NO prompt.
// Phase B - named dirty checkpoint: an autosave whose checkpoint advances but
//   whose canonical transaction cannot start (blocked pending.json creation)
//   leaves a durable dirty branch. The fresh boot demands an explicit choice;
//   resuming shows the pending wording WITHOUT flushing it (no replay, no
//   implicit save), the branch file survives, and only an explicit "Save
//   chapter" publishes it.
// Phase C - interrupted publication: an autosave whose transaction starts
//   (pending intent recorded) but whose manuscript write fails leaves the
//   interruption marker. The fresh boot demands recovery FIRST; recovery
//   finishes the recorded disk intent (canonical gains the published wording,
//   marker cleared) without consuming or selecting any branch; explicit
//   resume and Refresh then reconcile the preserved checkpoint.
//
// Both dirty states arise from real settlement failures against read-only
// directories - no hand-crafted internal files. Recovery and resume stay
// separate prompts; durable disk truth is asserted at every step.

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition, switchTab } from "./e2e-translation-creation.js";
import { refreshExternalChanges } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native startup-prompt E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH. Missing: ${nativeDriver}`);
const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-p6-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.P6_DRIVER_PORT || 9705);
const env = { ...process.env, TMPDIR: tmpDir,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };

const owned = [];
const sessionProcs = new Map();
let liveDriver;
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}
async function ready(url, child) {
  for (let i = 0; i < 100; i++) {
    if (child.exitCode !== null) throw new Error(`Test process exited: ${child.exitCode}`);
    try { if ((await fetch(url)).ok) return; } catch { /* Still starting. */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw new Error(`Test service did not start: ${url}`);
}
async function bootSession(driverPort, workspacePath) {
  // tauri-driver spawns the app inheriting the driver's environment.
  const drv = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(driverPort), "--native-port", String(driverPort + 1)],
    { env: { ...env, IRIEBOOK_WORKSPACE: workspacePath } });
  await ready(`http://127.0.0.1:${driverPort}/status`, drv);
  const driver = await new Builder().usingServer(`http://127.0.0.1:${driverPort}`)
    .withCapabilities({ browserName: "wry", "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
  sessionProcs.set(driver, { proc: drv, port: driverPort });
  liveDriver = driver;
  return driver;
}
async function retire(driver) {
  liveDriver = null;
  try { await driver.quit(); } catch { /* Session already gone. */ }
  const session = sessionProcs.get(driver);
  if (session) {
    sessionProcs.delete(driver);
    const idx = owned.indexOf(session.proc);
    if (idx >= 0) owned.splice(idx, 1);
    try { session.proc.kill("SIGTERM"); } catch { /* Already gone. */ }
    // Wait until the driver port is actually free for the next phase.
    for (let i = 0; i < 50; i++) {
      try { await fetch(`http://127.0.0.1:${session.port}/status`); } catch { return; }
      await new Promise(resolve => setTimeout(resolve, 100));
    }
  }
}
const chmodSilent = command => { execSync(command); };

// ---- Fixture helper --------------------------------------------------------
const WORKING_WORDING = "Dirty branch wording.";
const RECOVERY_WORDING = "Recovered branch wording.";
function makeLibrary(name) {
  const library = path.join(scratch, name);
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  writeFileSync(path.join(originalDir, "novel.md"), "## Chapter One\nFirst source text.\n\n## Chapter Two\nSecond source text.\n");
  writeFileSync(path.join(originalDir, "metadata.yaml"), "title: Original title\nauthor: Test Author\nlanguage: ro\n");
  const editionDir = path.join(originalDir, "translations", "en");
  return { library, editionDir,
    editionBookPath: path.join(editionDir, "manuscript.md"),
    manuscript: path.join(editionDir, "manuscript.md"),
    stateDir: path.join(editionDir, ".iriebook", "translation"),
    get chaptersJson() { return path.join(this.stateDir, "chapters.json"); } };
}
async function selectChapterOne(driver) {
  await driver.wait(async () => {
    for (const button of await driver.findElements(By.xpath("//button[starts-with(@data-testid,'chapter-') and @aria-label='Chapter One']"))) {
      try {
        if (!(await button.isDisplayed())) continue;
        await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", button);
        await button.click();
        return true;
      } catch { /* re-render */ }
    }
    return false;
  }, 20000, "Chapter One button missing");
  await driver.wait(async () => {
    for (const content of await driver.findElements(translationEditor)) {
      try { if (await content.isDisplayed()) return true; } catch { /* re-render */ }
    }
    return false;
  }, 10000, "Chapter One translation editor did not open");
}
async function createEditionAndOpenWorkspace(driver, lib, name) {
  await createTranslationEdition(driver, { name: `${name} edition`, folder: name, returnToBooks: false });
  await locate(driver, workspace, 20000, "Bilingual editorial workspace did not open");
  await driver.wait(async () => existsSync(lib.chaptersJson), 10000, "Editorial state was not initialized");
  await selectChapterOne(driver);
}
function draftsOf(lib) {
  const dir = path.join(lib.stateDir, "drafts");
  if (!existsSync(dir)) return [];
  return readdirSync(dir).filter(file => file.endsWith(".json")).map(file => ({
    id: file.slice(0, -5), raw: readFileSync(path.join(dir, file), "utf8") }));
}
// Checkpoints reference chapter text by content-addressed snapshot hash, so a
// draft holding a wording is found via the sha256 of that exact text.
const wordingHash = text => createHash("sha256").update(text).digest("hex");
const draftFor = (lib, wording) => draftsOf(lib).find(draft => draft.raw.includes(wordingHash(wording)));

// ---- Locators -------------------------------------------------------------
const workspace = By.css("section[aria-label='Bilingual editorial workspace']");
const button = text => By.xpath(`//button[normalize-space()='${text}']`);
const tab = text => By.xpath(`//button[@role='tab' and normalize-space()='${text}']`);
const savedFact = By.css("[data-testid='editor-saved']");
const editorAlert = By.css("section[aria-label='Bilingual editorial workspace'] p[role='alert']");
const recoveryPrompt = By.css("[data-testid='editor-recovery-prompt']");
const checkpointPrompt = By.css("[data-testid='editor-checkpoint-prompt']");
const translationEditor = By.css(".cm-content[aria-label='Translation Markdown']");

// ---- Helpers --------------------------------------------------------------
async function locate(driver, locator, timeout = 10000, message) {
  return driver.wait(until.elementLocated(locator), timeout, message ?? `Element not found: ${locator}`);
}
async function visibleTranslationEditor(driver) {
  const contents = await driver.findElements(translationEditor);
  for (const content of contents) {
    try { if (await content.isDisplayed()) return content; } catch { /* Re-render; retry. */ }
  }
  return null;
}
async function typeIntoCodeMirror(driver, content, text) {
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'})", content);
  await driver.wait(async () => {
    try { return await content.isDisplayed(); } catch { return false; }
  }, 5000, "Editor content never became visible");
  for (let attempt = 0; ; attempt++) {
    try { await content.click(); break; }
    catch (error) {
      if (error.name !== "ElementNotInteractableError" && error.name !== "ElementClickInterceptedError") throw error;
      if (attempt >= 5) throw error;
      await new Promise(resolve => setTimeout(resolve, 250));
    }
  }
  await driver.actions().sendKeys(text).perform();
}
async function editorContentText(driver) {
  return driver.executeScript(
    "const els=document.querySelectorAll('.cm-content[aria-label=\\'Translation Markdown\\']');"
    + "for (const el of els) { const r = el.getBoundingClientRect(); if (r.width > 0 && r.height > 0) return el.textContent; }"
    + "return null;");
}
async function waitEditorAlert(driver, timeout = 12000, message = "editor alert did not appear") {
  await driver.wait(async () => {
    for (const element of await driver.findElements(editorAlert)) {
      try {
        if (await element.isDisplayed() && (await element.getText()).trim()) return true;
      } catch { /* re-render */ }
    }
    return false;
  }, timeout, message);
}
async function openEditionWorkspace(driver, lib) {
  await switchTab(driver, "Books");
  await driver.wait(async () => (await driver.findElements(By.css("li[data-testid='book-item']"))).length === 2,
    20000, "Book list did not show both books");
  await (await locate(driver, By.xpath(`//li[@data-book-path='${lib.editionBookPath}']//div[contains(@class,'font-medium')]`))).click();
  await (await locate(driver, button("Translations"))).click();
  await locate(driver, workspace, 20000, "Bilingual editorial workspace did not open");
}

try {
  for (let candidate = port; candidate < port + 6; candidate++) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* Port is free. */ }
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* Port is free. */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
  await ready("http://127.0.0.1:1420", owned[owned.length - 1]);

  // ---- Phase A: clean saved normal open -----------------------------------
  const libA = makeLibrary("clean-en");
  const driverA1 = await bootSession(port, libA.library);
  await createEditionAndOpenWorkspace(driverA1, libA, "clean-en");
  await typeIntoCodeMirror(driverA1, await visibleTranslationEditor(driverA1), "Cleanly saved wording.");
  await driverA1.wait(async () => (await (await locate(driverA1, savedFact)).getText()).trim() === "Saved",
    15000, "Clean phase autosave never settled");
  assert.ok(readFileSync(libA.manuscript, "utf8").includes("Cleanly saved wording."), "Clean wording not published");
  await retire(driverA1);
  const driverA2 = await bootSession(port + 2, libA.library);
  await openEditionWorkspace(driverA2, libA);
  assert.equal((await driverA2.findElements(recoveryPrompt)).length, 0, "Clean reopen must not demand recovery");
  assert.equal((await driverA2.findElements(checkpointPrompt)).length, 0, "Clean reopen must not demand checkpoint choice");
  await selectChapterOne(driverA2);
  assert.ok((await editorContentText(driverA2))?.includes("Cleanly saved wording."), "Clean reopen lost saved wording");
  console.log("PASS A: clean saved reopen opens directly with no prompt");
  await retire(driverA2);

  // ---- Phase B: named dirty-checkpoint resume ------------------------------
  const libB = makeLibrary("dirty-en");
  const driverB1 = await bootSession(port, libB.library);
  await createEditionAndOpenWorkspace(driverB1, libB, "dirty-en");
  // Checkpoint (drafts/) and snapshots stay writable; the transaction root
  // does not. The autosave advances the branch, then cannot start the
  // canonical publication: durable dirty checkpoint, input preserved.
  chmodSilent(`chmod 555 ${JSON.stringify(libB.stateDir)}`);
  chmodSilent(`chmod 755 ${JSON.stringify(path.join(libB.stateDir, "drafts"))} ${JSON.stringify(path.join(libB.stateDir, "snapshots"))}`);
  await typeIntoCodeMirror(driverB1, await visibleTranslationEditor(driverB1), WORKING_WORDING);
  await waitEditorAlert(driverB1, 12000, "Dirty-phase autosave failure alert did not appear");
  chmodSilent(`chmod 755 ${JSON.stringify(libB.stateDir)}`);
  const dirtyB = draftFor(libB, WORKING_WORDING);
  assert.ok(dirtyB, "Dirty drafts checkpoint missing after failed transaction start");
  assert.ok(!readFileSync(libB.manuscript, "utf8").includes(WORKING_WORDING),
    "Canonical manuscript must not hold wording the transaction never published");
  await retire(driverB1);
  const driverB2 = await bootSession(port + 2, libB.library);
  await openEditionWorkspace(driverB2, libB);
  await locate(driverB2, checkpointPrompt, 15000, "Dirty checkpoint prompt did not appear");
  assert.equal((await driverB2.findElements(recoveryPrompt)).length, 0, "Dirty checkpoint must not demand recovery");
  const promptTextB = await (await locate(driverB2, checkpointPrompt)).getText();
  assert.ok(promptTextB.includes("Choose an editor checkpoint to resume"), "Checkpoint prompt heading missing");
  assert.ok(promptTextB.includes("Pending checkpoint"), "The dirty checkpoint must be labeled pending");
  await (await locate(driverB2, By.xpath(`//button[@aria-label='Resume checkpoint ${dirtyB.id}']`), 10000,
    "Resume button for the dirty checkpoint missing")).click();
  await locate(driverB2, workspace, 15000, "Workspace did not open after explicit resume");
  await selectChapterOne(driverB2);
  assert.ok((await editorContentText(driverB2))?.includes(WORKING_WORDING), "Resumed editor lost the pending wording");
  assert.equal((await driverB2.findElements(checkpointPrompt)).length, 0, "Checkpoint prompt must close after resume");
  assert.ok(!readFileSync(libB.manuscript, "utf8").includes(WORKING_WORDING),
    "Resume must not flush pending wording implicitly (no replay, no silent save)");
  assert.ok(draftsOf(libB).some(draft => draft.id === dirtyB.id), "Resume consumed the checkpoint branch");
  assert.equal((await (await locate(driverB2, savedFact)).getText()).trim(), "Not yet saved",
    "Resumed pending wording must present as unsaved");
  await (await locate(driverB2, button("Save chapter"))).click();
  await driverB2.wait(async () => (await (await locate(driverB2, savedFact)).getText()).trim() === "Saved",
    15000, "Explicit save after resume never settled");
  assert.ok(readFileSync(libB.manuscript, "utf8").includes(WORKING_WORDING),
    "Explicit save must publish the resumed wording");
  console.log("PASS B: dirty checkpoint demanded explicit resume; no replay; explicit save published it");
  await retire(driverB2);

  // ---- Phase C: interrupted publication recovery ---------------------------
  const libC = makeLibrary("recover-en");
  const driverC1 = await bootSession(port, libC.library);
  await createEditionAndOpenWorkspace(driverC1, libC, "recover-en");
  // The transaction root stays writable so the pending intent is recorded;
  // the edition directory does not, so the manuscript publication fails.
  chmodSilent(`chmod 555 ${JSON.stringify(libC.editionDir)}`);
  await typeIntoCodeMirror(driverC1, await visibleTranslationEditor(driverC1), RECOVERY_WORDING);
  await waitEditorAlert(driverC1, 12000, "Recovery-phase autosave failure alert did not appear");
  chmodSilent(`chmod 755 ${JSON.stringify(libC.editionDir)}`);
  assert.ok(existsSync(path.join(libC.stateDir, "pending-editorial.json")),
    "Interrupted transaction must leave its pending intent on disk");
  assert.ok(!readFileSync(libC.manuscript, "utf8").includes(RECOVERY_WORDING),
    "Interrupted publication must not have reached the manuscript");
  const branchC = draftFor(libC, RECOVERY_WORDING);
  assert.ok(branchC, "Interrupted flush must leave its advanced checkpoint");
  await retire(driverC1);
  const driverC2 = await bootSession(port + 2, libC.library);
  await openEditionWorkspace(driverC2, libC);
  await locate(driverC2, recoveryPrompt, 15000, "Recovery prompt did not appear");
  assert.equal((await driverC2.findElements(checkpointPrompt)).length, 0,
    "Recovery must take precedence over checkpoint choice");
  assert.ok((await (await locate(driverC2, recoveryPrompt)).getText()).includes("Interrupted publication requires recovery"),
    "Recovery prompt heading missing");
  await (await locate(driverC2, button("Recover interrupted publication"))).click();
  await locate(driverC2, checkpointPrompt, 15000, "Post-recovery checkpoint prompt did not appear");
  assert.equal((await driverC2.findElements(recoveryPrompt)).length, 0, "Recovery prompt must close after recovery");
  const afterText = await (await locate(driverC2, checkpointPrompt)).getText();
  assert.ok(afterText.includes("Publication recovery finished"), "After-recovery explanation missing");
  assert.ok(afterText.includes("No branch has been replayed"), "After-recovery must state no branch replay");
  assert.ok(!existsSync(path.join(libC.stateDir, "pending-editorial.json")),
    "Recovery must clear the pending intent");
  assert.ok(readFileSync(libC.manuscript, "utf8").includes(RECOVERY_WORDING),
    "Recovery must finish the recorded publication into the canonical manuscript");
  assert.ok(draftsOf(libC).some(draft => draft.id === branchC.id),
    "Recovery must preserve the branch evidence without consuming it");
  await (await locate(driverC2, By.xpath(`//button[@aria-label='Resume checkpoint ${branchC.id}']`), 10000,
    "Resume button after recovery missing")).click();
  await locate(driverC2, workspace, 15000, "Workspace did not open after post-recovery resume");
  await selectChapterOne(driverC2);
  assert.ok((await editorContentText(driverC2))?.includes(RECOVERY_WORDING), "Post-recovery resume lost wording");
  assert.ok(draftsOf(libC).some(draft => draft.id === branchC.id), "Post-recovery resume consumed the branch");
  await (await locate(driverC2, By.css("[data-testid='editor-actions-menu']"), 10000,
    "chapter actions menu missing")).click();
  await (await locate(driverC2, By.xpath("//*[@role='menuitem'][normalize-space()='Refresh external changes']"), 10000,
    "refresh external changes menu item missing")).click();
  await driverC2.wait(async () => (await driverC2.findElements(editorAlert)).length === 0, 15000,
    "Refresh after recovery/resume must complete without error");
  assert.ok(readFileSync(libC.manuscript, "utf8").includes(RECOVERY_WORDING),
    "Reconciliation must keep the recovered publication");
  console.log("PASS C: interrupted publication demanded recovery; recovery finished the intent without replay; resume and Refresh reconciled");
  console.log(`PASS: native startup-prompt journey; fixtures retained at ${scratch}`);
} finally {
  try { if (liveDriver) await liveDriver.quit(); } catch { /* Session already gone. */ }
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* Already gone. */ } }
}
