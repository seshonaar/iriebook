#!/usr/bin/env node
// Native M2 settlement-gated Save-to-Git journey (bounded handoff scope).
//
// Phase A: deterministic pending input - a deliberately failed autosave against
// a read-only edition directory preserves the buffer and suppresses retries
// (documented settlement-error behavior), so the wording typed afterwards can
// ONLY reach disk through the editorialGitSave batch. Save to GitHub must then
// settle the pending input BEFORE publishing, and the temporary bare remote
// must carry the manuscript, chapters state, drafts checkpoints and the
// content-addressed snapshot.
// Phase B: clone the pushed bare remote into a second fixture library, boot a
// second app process against it, and continue editing + acceptance there with
// stable chapter identities.
// Phase C: refusal - with the edition directory read-only again, a Save with
// pending input must fail settlement, keep the dialog open with the error,
// leave the remote untouched, and keep typing editable.
//
// No real repository pushes: origin is a local bare repository. The /tmp
// tmpfs is full, so every fixture, TMPDIR and log path lives in owned scratch
// space under ~/.cache/opencode. Other sessions' evidence is not touched.

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { spawn, execSync } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, Key, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition } from "./e2e-translation-creation.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native Git-settlement E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH. Missing: ${nativeDriver}`);

// /tmp is full (environment constraint): owned scratch outside tmpfs.
const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-git-e2e-"));
const tmpDir = path.join(scratch, "tmp");
const library = path.join(scratch, "library");
const originalDir = path.join(library, "original");
const novel = path.join(originalDir, "novel.md");
mkdirSync(tmpDir, { recursive: true });
mkdirSync(originalDir, { recursive: true });
writeFileSync(novel, "## Chapter One\nFirst source text.\n\n## Chapter Two\nSecond source text.\n");
writeFileSync(path.join(originalDir, "metadata.yaml"), "title: Original title\nauthor: Test Author\nlanguage: ro\n");
const editionDir = path.join(originalDir, "translations", "en");
const editionBookPath = path.join(editionDir, "manuscript.md");
const manuscript = path.join(editionDir, "manuscript.md");
const translationState = path.join(editionDir, ".iriebook", "translation");
const chaptersJson = path.join(translationState, "chapters.json");
const bare = path.join(scratch, "remote", "library.git");
const cloneLibrary = path.join(scratch, "clone-library");
const cloneBookPath = path.join(cloneLibrary, "original", "translations", "en", "manuscript.md");
const cloneChaptersJson = path.join(cloneLibrary, "original", "translations", "en", ".iriebook", "translation", "chapters.json");
const cloneManuscript = path.join(cloneLibrary, "original", "translations", "en", "manuscript.md");
const remoteManuscriptPath = "original/translations/en/manuscript.md";
const remoteChaptersPath = "original/translations/en/.iriebook/translation/chapters.json";

const port = Number(process.env.GIT_SETTLEMENT_DRIVER_PORT || 9699);
const env = { ...process.env, TMPDIR: tmpDir,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };
// Core policy needs a GitHub-looking remote plus the stored provider token to
// choose remote sync. The app process's git CLI rewrites that URL to the local
// bare origin; gix repository inspection still sees the configured GitHub URL.
const settlementRemoteUrl = "https://github.com/e2e/git-settlement.git";
const settlementRewriteEnv = {
  GIT_CONFIG_PARAMETERS: [
    `'url.file://${bare}.insteadOf'='${settlementRemoteUrl}'`,
    `'url.file://${bare}.insteadOf'='https://e2e-settlement-token@github.com/e2e/git-settlement.git'`,
  ].join(" "),
};

function git(args, cwd = library, extraEnv) {
  return execSync(`git ${args}`, {
    cwd,
    encoding: "utf8",
    env: extraEnv ? { ...process.env, ...extraEnv } : process.env,
  }).trim();
}
function chmodDirs(root, mode) {
  execSync(`find ${JSON.stringify(root)} -type d -exec chmod ${mode} {} +`);
}
function bareHead() {
  return git(`--git-dir=${JSON.stringify(bare)} rev-parse HEAD`);
}
function remoteShow(barePath) {
  return git(`--git-dir=${JSON.stringify(bare)} show main:${barePath}`);
}
function remoteTracked() {
  return git(`--git-dir=${JSON.stringify(bare)} ls-tree -r --name-only main`);
}

let driver1;
let driver2;
const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "inherit", env, ...options });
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
async function bootSession(driverPort, workspacePath, extraEnv = {}) {
  // tauri-driver spawns the app inheriting the driver's own environment, so
  // each session's IRIEBOOK_WORKSPACE rides on its driver process.
  const sessionEnv = { ...env, ...extraEnv, IRIEBOOK_WORKSPACE: workspacePath };
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(driverPort), "--native-port", String(driverPort + 1)],
    { env: sessionEnv });
  await ready(`http://127.0.0.1:${driverPort}/status`, server);
  return new Builder().usingServer(`http://127.0.0.1:${driverPort}`)
    .withCapabilities({ browserName: "wry", "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
}

// ---- Locators -------------------------------------------------------------
const workspace = By.css("section[aria-label='Bilingual editorial workspace']");
const chapterButton = text => By.xpath(`//nav[@aria-label='Chapters in publication order']//button[@aria-label='${text}']`);
const button = text => By.xpath(`//button[normalize-space()='${text}']`);
const tab = text => By.xpath(`//button[@role='tab' and normalize-space()='${text}']`);
const savedFact = By.css("[data-testid='editor-saved']");
const acceptedFact = By.css("[data-testid='editor-accepted']");
const editorAlert = By.css("section[aria-label='Bilingual editorial workspace'] p[role='alert']");
const translationEditor = By.css(".cm-content[aria-label='Translation Markdown']");
const dialogInput = By.css("input[placeholder='Enter revision description...']");
const statusText = substring => By.xpath(`//p[contains(normalize-space(),'${substring}')]`);

// ---- Helpers --------------------------------------------------------------
async function locate(driver, locator, timeout = 10000, message) {
  return driver.wait(until.elementLocated(locator), timeout, message ?? `Element not found: ${locator}`);
}
async function visibleAlertText(driver) {
  for (const alert of await driver.findElements(editorAlert)) {
    try {
      if (!(await alert.isDisplayed())) continue;
      const text = (await alert.getText()).trim();
      if (text) return text;
    } catch { /* re-render */ }
  }
  return null;
}
async function waitAlertText(driver, timeout = 10000, message) {
  return driver.wait(async () => (await visibleAlertText(driver)) ?? false, timeout, message);
}
async function rows(driver) {
  try { return await driver.findElements(By.css("li[data-testid='book-item']")); }
  catch (error) { if (error.name === "StaleElementReferenceError") return []; throw error; }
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
async function readState(chaptersPath) {
  const parsed = JSON.parse(readFileSync(chaptersPath, "utf8"));
  return { chapters: parsed.chapters ?? parsed, structure: parsed.source_structure ?? null, revision: parsed.revision };
}
const snapshotContent = (hash, stateDir) => readFileSync(path.join(stateDir, "snapshots", `${hash}.md`), "utf8");
// SHA-256 of the empty string: a fresh chapter's untouched working snapshot.
const EMPTY_SHA = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

// The app's own IPC surface (the same invoke the device flow uses after a
// successful poll), driven through the webview so the e2e in-memory credential
// store holds a token and the Git panel renders its authenticated toolbar.
async function storeGitHubToken(driver) {
  const result = await driver.executeScript(
    "return window.__TAURI_INTERNALS__.invoke('github_store_token', { token: 'e2e-settlement-token' }).then(v => 'stored:' + JSON.stringify(v)).catch(e => 'failed:' + e);");
  assert.ok(String(result).startsWith("stored"), `github_store_token failed: ${result}`);
}
async function openCommitDialogAndConfirm(driver, message) {
  await (await locate(driver, tab("Changes"), 10000, "Changes tab missing")).click();
  await (await locate(driver, button("Save to GitHub"), 10000, "Save to GitHub button missing")).click();
  const input = await locate(driver, dialogInput, 10000, "Commit dialog input missing");
  await input.sendKeys(message);
  await (await locate(driver, button("Save to Cloud (Github)"))).click();
}
async function waitStatusContains(driver, substring, timeout = 30000) {
  return locate(driver, statusText(substring), timeout, `Status text never appeared: ${substring}`);
}
// A second app webview joining the shared vite dev server can force a reload
// of the first; the persisted session restores a different viewed book, so the
// visited edition editor stays mounted but inside a hidden wrapper div. Re
// select the edition and require real visibility (offsetParent) before any
// interaction inside the workspace.
async function showEditionEditor(driver, bookPath) {
  // The Books panel unmounts when inactive, so re-mount it before selecting.
  await (await locate(driver, tab("Books"), 10000)).click();
  await (await locate(driver, By.xpath(`//li[@data-book-path='${bookPath}']//div[contains(@class,'font-medium')]`))).click();
  const translationsTab = await locate(driver, tab("Translations"), 10000);
  if (!(await translationsTab.getAttribute("aria-selected") === "true")) await translationsTab.click();
  await driver.wait(async () => driver.executeScript(
    "const sections = document.querySelectorAll(\"section[aria-label='Bilingual editorial workspace']\");"
    + "return [...sections].some(section => !!section.offsetParent);"), 10000, "Edition workspace never became visible");
}
// Nav buttons disable while the editor is busy or holds transport ownership.
async function clickChapter(driver, name) {
  for (let attempt = 0; ; attempt++) {
    try {
      const btn = await locate(driver, chapterButton(name), 5000);
      if (await btn.isEnabled()) { await btn.click(); return; }
    } catch { /* Reload race or transient disable; retry. */ }
    if (attempt >= 12) throw new Error(`Chapter button never became clickable: ${name}`);
    await new Promise(resolve => setTimeout(resolve, 500));
  }
}

try {
  for (const url of ["http://127.0.0.1:1420",
    `http://127.0.0.1:${port}/status`, `http://127.0.0.1:${port + 1}/status`,
    `http://127.0.0.1:${port + 2}/status`, `http://127.0.0.1:${port + 3}/status`]) {
    let busy = false;
    try { await fetch(url); busy = true; } catch { /* Port is free. */ }
    assert(!busy, `Test port already in use: ${url}`);
  }

  // ---- Fixture: library git repository with a temporary bare origin -------
  git("init -b main");
  git("config user.email e2e@iriebook.test");
  git("config user.name E2E Driver");
  execSync(`mkdir -p ${JSON.stringify(path.dirname(bare))}`);
  git(`init --bare -b main ${JSON.stringify(bare)}`);
  git("add -A");
  git('commit -m "Initial library state"');
  git(`remote add origin ${JSON.stringify(settlementRemoteUrl)}`);
  git("push -q origin main", library, settlementRewriteEnv);

  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  const vite = start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
  await ready("http://127.0.0.1:1420", vite);
  driver1 = await bootSession(port, library, settlementRewriteEnv);

  // ---- Session 1: edition with deterministic pending input ----------------
  await createTranslationEdition(driver1, { name: "Git Settlement", folder: "en", returnToBooks: false });
  await locate(driver1, workspace, 20000, "Bilingual editorial workspace did not open");
  await driver1.wait(async () => existsSync(chaptersJson), 10000, "Editorial state was not initialized");
  await clickChapter(driver1, "Chapter One");
  const before = await readState(chaptersJson);
  const ch1id = before.chapters[0].id;
  const revisionBefore = before.revision;
  console.log("PASS 1: edition ready, editorial state initialized, identity captured");

  // Deterministic pending input: block writes, let the debounce fail once
  // (input preserved, retries suppressed), then type the real wording while
  // no autosave can ever flush it.
  chmodDirs(editionDir, 555);
  await typeIntoCodeMirror(driver1, await visibleTranslationEditor(driver1), "Seed pending ");
  const initialAlert = await waitAlertText(driver1, 8000, "Failed-autosave error alert did not appear");
  assert.ok(initialAlert.length > 0, "Editor settlement error was empty");
  await driver1.actions().sendKeys("held for Git settlement.").perform();
  chmodDirs(editionDir, 755);
  const canonicalBeforeSave = existsSync(manuscript) ? readFileSync(manuscript, "utf8") : "";
  assert.ok(!canonicalBeforeSave.includes("held for Git settlement"),
    "Pending continuation must not be on disk before the Git batch settles it");
  console.log("PASS 2: pending input preserved under suppressed autosave; disk still lacks the wording");

  // ---- Phase A: settlement-gated Save to GitHub ----------------------------
  await storeGitHubToken(driver1);
  await openCommitDialogAndConfirm(driver1, "E2E settlement commit one");
  await waitStatusContains(driver1, "Committed and pushed successfully");
  assert.equal((await driver1.findElements(dialogInput)).length, 0, "Commit dialog did not close on success");
  await (await locate(driver1, tab("Translations"))).click();
  await driver1.wait(async () => (await visibleAlertText(driver1)) === null, 10000,
    "Editor settlement error did not clear after acknowledgment");
  assert.equal((await (await locate(driver1, savedFact)).getText()).trim(), "Saved", "Acknowledged input is not marked saved");
  const fullWording = "Seed pending held for Git settlement.";
  const settled = readFileSync(manuscript, "utf8");
  assert.ok(settled.includes(fullWording), "Git batch did not settle the pending input into the manuscript");
  const stateAfterSave = await readState(chaptersJson);
  assert.notEqual(stateAfterSave.revision, revisionBefore, "Settlement must advance the revision token");
  assert.equal(stateAfterSave.chapters[0].acceptances.length, 0, "Settlement must not invent acceptance");
  const workingHash = stateAfterSave.chapters[0].working;
  assert.notEqual(workingHash, EMPTY_SHA, "Working snapshot did not advance past empty");
  assert.equal(snapshotContent(workingHash, translationState), fullWording, "Settled snapshot content mismatch");
  console.log("PASS 3: batch settled pending input before publishing; revision, snapshot and manuscript advanced");

  // ---- Temporary remote carries the committed truth ------------------------
  assert.ok(git(`--git-dir=${JSON.stringify(bare)} log --format=%s main`).includes("E2E settlement commit one"),
    "Temporary remote lacks the settlement commit message");
  const remoteManuscript = remoteShow(remoteManuscriptPath);
  assert.ok(remoteManuscript.includes(fullWording), "Remote manuscript lacks the settled wording");
  const remoteChapters = remoteShow(remoteChaptersPath);
  const remoteState = JSON.parse(remoteChapters);
  assert.equal(stateAfterSave.revision, remoteState.revision,
    "Remote chapters revision differs from local settled revision");
  const tracked = remoteTracked();
  assert.ok(tracked.includes(`original/translations/en/.iriebook/translation/snapshots/${workingHash}.md`),
    "Remote does not track the content-addressed settled snapshot");
  assert.ok(!/original\/translations\/en\/\.iriebook\/translation\/drafts\/.+\.json/.test(tracked),
    "Remote must not track local drafts checkpoints");
  console.log("PASS 4: temporary remote carries manuscript, chapters revision and immutable snapshot without local drafts");

  // ---- Phase B: clone the remote, continue in a second process -------------
  git(`clone -q ${JSON.stringify(bare)} ${JSON.stringify(cloneLibrary)}`);
  driver2 = await bootSession(port + 2, cloneLibrary);
  await driver2.wait(async () => (await rows(driver2)).length === 2, 25000, "Cloned library book list did not load");
  await (await locate(driver2, By.xpath(`//li[@data-book-path='${cloneBookPath}']//div[contains(@class,'font-medium')]`))).click();
  await (await locate(driver2, button("Translations"))).click();
  await locate(driver2, workspace, 20000, "Cloned editorial workspace did not open");
  await clickChapter(driver2, "Chapter One");
  const cloneState = await readState(cloneChaptersJson);
  assert.equal(cloneState.chapters[0].id, ch1id, "Chapter identity did not survive the clone");
  const cloneContent = await editorContentText(driver2);
  assert.ok(cloneContent && cloneContent.includes(fullWording),
    "Cloned editor does not show the synced settled wording");
  console.log("PASS 5: clone process shows settled wording with stable identity");

  await clickChapter(driver2, "Chapter Two");
  await typeIntoCodeMirror(driver2, await visibleTranslationEditor(driver2), "Clone continuation wording.");
  await driver2.wait(async () => (await (await locate(driver2, savedFact)).getText()).trim() === "Saved",
    15000, "Clone continuation edit did not settle");
  await (await locate(driver2, button("Accept chapter"))).click();
  await driver2.wait(async () => (await (await locate(driver2, acceptedFact)).getText()).trim() === "Accepted",
    15000, "Clone acceptance did not complete");
  const cloneAfter = await readState(cloneChaptersJson);
  assert.equal(cloneAfter.chapters[1].acceptances.length, 1, "Clone acceptance record missing");
  assert.equal(cloneAfter.chapters[1].id, cloneState.chapters[1].id, "Chapter Two identity changed during continuation");
  const cloneCanonical = readFileSync(cloneManuscript, "utf8");
  assert.ok(cloneCanonical.includes(fullWording) && cloneCanonical.includes("Clone continuation wording."),
    "Clone canonical manuscript lost a wording");
  console.log("PASS 6: clone process continued editing and acceptance on synced durable state");

  // ---- Phase C: settlement refusal keeps Git unpublished -------------------
  const headBefore = bareHead();
  // The second webview's churn may have restored a different viewed book;
  // bring the edition editor back to the visible layer before typing.
  await showEditionEditor(driver1, editionBookPath);
  chmodDirs(editionDir, 555);
  await clickChapter(driver1, "Chapter Two");
  await typeIntoCodeMirror(driver1, await visibleTranslationEditor(driver1), "Refusal guard input.");
  await waitAlertText(driver1, 8000, "Refusal-phase autosave failure alert did not appear");
  await openCommitDialogAndConfirm(driver1, "Refusal must not publish");
  await waitStatusContains(driver1, "Editor settlement failed; Git was not started");
  assert.equal((await driver1.findElements(dialogInput)).length, 1,
    "Commit dialog must stay open after a settlement failure");
  assert.equal(bareHead(), headBefore, "Refused save must not publish any commit");
  console.log("PASS 7: settlement refusal kept the dialog open with the error and the remote untouched");

  chmodDirs(editionDir, 755);
  await (await locate(driver1, tab("Translations"))).click();
  await typeIntoCodeMirror(driver1, await visibleTranslationEditor(driver1), Key.END);
  await driver1.actions().sendKeys(" later edit").perform();
  const guardedContent = await editorContentText(driver1);
  assert.ok(guardedContent && guardedContent.includes("Refusal guard input. later edit"),
    "Typing must remain editable after a settlement refusal");
  console.log(`PASS: native settlement-gated Save-to-Git journey; fixtures retained at ${scratch}`);
} finally {
  try { if (driver1) await driver1.quit(); } finally {
    try { if (driver2) await driver2.quit(); } finally {
      for (const child of owned.reverse()) child.kill("SIGTERM");
    }
  }
}
