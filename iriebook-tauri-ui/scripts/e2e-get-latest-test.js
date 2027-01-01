#!/usr/bin/env node
// Native M2 settlement-gated Get Latest journey (bounded handoff scope,
// NOT a final M2 seal). Real temporary bare origins; no mocks or seams.
//
// Scenario A (settle before pull, then same-process reachability and safety):
//   a mounted editor holds deterministic pending wording (read-only edition dir
//   seeds the suppressed retry, so only the Get Latest batch can settle it).
//   Phase 1: Get Latest settles the exact buffer to canonical first and reports
//   the two-step contract because that genuine change left tracked editorial
//   state uncommitted ("Use Save to GitHub first, then Get Latest"), so no pull
//   is attempted and the pulled commit is not delivered.
//   Phase 2: Save to GitHub commits the settlement (its push cannot pass the
//   advanced remote), then Get Latest runs again IN THE SAME PROCESS with the
//   same editor open and nothing typed. The idle acknowledgment must publish no
//   editorial change at all (same checkpoint revision, same draft, no snapshot
//   files on disk), so the clean tree lets the pull complete: the disjoint
//   remote source change lands, the rebased settlement commit is pushed, HEAD
//   equals remote-tracking with the remote head an ancestor, the settled
//   manuscript survives and the retained editor is not auto-refreshed.
//   Phase 3: a collaborator then edits the manuscript itself upstream. Get
//   Latest still pulls it in the same process, and with the pulled manuscript
//   behind the still-open editor the next edit is refused with the established
//   reconciliation demand instead of overwriting the pulled text, which stays
//   intact on disk.
// Scenario B (clean pull, no auto-refresh/rebase): a separate library is
//   committed clean, the remote advances, and a fresh process pulls with no
//   editor session open. The pulled changes land on disk and origin/main
//   advances. Reopening the persisted checkpoint then demands explicit
//   reconciliation instead of adopting the pulled text, and the checkpoint
//   revision is not rebased.
// Scenario C (settlement failure, no pull): an external canonical rewrite
//   makes the batch settlement fail; the pull must not start, remote-tracking
//   and HEAD stay unchanged, the local wording survives, controls recover, and
//   an explicit Refresh surfaces the competing state through the established
//   resolution route (whose full resolution is covered by earlier evidence).

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { spawn, execSync } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition } from "./e2e-translation-creation.js";
import { refreshExternalChanges } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native Get Latest E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH. Missing: ${nativeDriver}`);

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-latest-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.LATEST_DRIVER_PORT || 9723);
const A_BUFFER = "Base settled wording.Seed pending settled for latest.";
const env = { ...process.env, TMPDIR: tmpDir,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };
const workspaceRewrites = new Map();

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}
function git(args, cwd, extraEnv) {
  return execSync(`git ${args}`, {
    cwd,
    encoding: "utf8",
    env: extraEnv ? { ...process.env, ...extraEnv } : process.env,
  }).trim();
}
function chmodDirs(root, mode) {
  execSync(`find ${JSON.stringify(root)} -type d -exec chmod ${mode} {} +`);
}
const sha256 = text => createHash("sha256").update(text).digest("hex");
const draftsOf = stateDir => {
  const dir = path.join(stateDir, "drafts");
  if (!existsSync(dir)) return [];
  return readdirSync(dir).filter(f => f.endsWith(".json")).map(f => ({ id: f.slice(0, -5), raw: readFileSync(path.join(dir, f), "utf8") }));
};
function readState(chaptersPath) {
  const parsed = JSON.parse(readFileSync(chaptersPath, "utf8"));
  return { chapters: parsed.chapters ?? parsed, revision: parsed.revision };
}
/** Every editorial file an acknowledgment could touch, as observed on disk. */
function editorialFingerprint(workspace) {
  const drafts = draftsOf(workspace.stateDir);
  const snapshotsDir = path.join(workspace.stateDir, "snapshots");
  return {
    revision: drafts.length ? JSON.parse(drafts[0].raw).revision : null,
    drafts: drafts.map(draft => `${draft.id}:${sha256(draft.raw)}`).sort(),
    snapshots: existsSync(snapshotsDir) ? readdirSync(snapshotsDir).sort() : [],
    chapters: sha256(readFileSync(workspace.chaptersJson, "utf8")),
  };
}

/** A library git repository with a GitHub-looking origin rewritten to a local bare repository. */
function makeWorkspace(name) {
  const library = path.join(scratch, name);
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  writeFileSync(path.join(originalDir, "novel.md"), "## Chapter One\nFirst source text.\n\n## Chapter Two\nSecond source text.\n");
  writeFileSync(path.join(originalDir, "metadata.yaml"), `title: ${name} title\nauthor: Test Author\nlanguage: ro\n`);
  const bare = path.join(scratch, `${name}-remote`, "library.git");
  execSync(`mkdir -p ${JSON.stringify(path.dirname(bare))}`);
  git("init -b main", library);
  git("config user.email e2e@iriebook.test", library);
  git("config user.name E2E Driver", library);
  git(`init --bare -b main ${JSON.stringify(bare)}`, library);
  git("add -A", library);
  git('commit -m "Initial library state"', library);
  // Core policy must see a configured GitHub remote plus the stored provider
  // token (remote sync mode). Only the spawned app process's git CLI rewrites
  // the GitHub URL to the local bare repository; gix inspection keeps the
  // configured URL so mode selection is exercised as production sees it.
  const remoteUrl = `https://github.com/e2e/${name}.git`;
  const rewriteEnv = {
    GIT_CONFIG_PARAMETERS: [
      `'url.file://${bare}.insteadOf'='${remoteUrl}'`,
      `'url.file://${bare}.insteadOf'='https://e2e-latest-token@github.com/e2e/${name}.git'`,
    ].join(" "),
  };
  workspaceRewrites.set(library, rewriteEnv);
  git(`remote add origin ${JSON.stringify(remoteUrl)}`, library);
  git("push -q origin main", library, rewriteEnv);
  return { library, bare, rewriteEnv,
    editionDir: path.join(originalDir, "translations", "en"),
    editionBookPath: path.join(originalDir, "translations", "en", "manuscript.md"),
    stateDir: path.join(originalDir, "translations", "en", ".iriebook", "translation"),
    chaptersJson: path.join(originalDir, "translations", "en", ".iriebook", "translation", "chapters.json"),
    editionRel: "original/translations/en/manuscript.md" };
}
/** Advance the temporary origin from a throwaway clone; returns the new head. */
function advanceRemote(workspace, relPath, appendText) {
  const work = path.join(scratch, `${path.basename(workspace.library)}-work`);
  execSync(`rm -rf ${JSON.stringify(work)}`);
  git(`clone -q ${JSON.stringify(workspace.bare)} ${JSON.stringify(work)}`);
  git("config user.email collaborator@iriebook.test", work);
  git("config user.name Remote Collaborator", work);
  const target = path.join(work, relPath);
  writeFileSync(target, readFileSync(target, "utf8") + appendText);
  git("add -A", work);
  git('commit -m "Remote collaborator change"', work);
  git("push -q origin main", work);
  return git("rev-parse HEAD", work);
}
const bareHead = bare => git(`--git-dir=${JSON.stringify(bare)} rev-parse main`);
const localHead = library => git("rev-parse HEAD", library);
const remoteTracking = library => {
  try { return git("rev-parse refs/remotes/origin/main", library); } catch { return ""; }
};
const treeClean = library => git("status --porcelain", library) === "";

// ---- Locators and helpers -------------------------------------------------
const workspaceSection = By.css("section[aria-label='Bilingual editorial workspace']");
const button = text => By.xpath(`//button[normalize-space()='${text}']`);
const tab = text => By.xpath(`//button[@role='tab' and normalize-space()='${text}']`);
const savedFact = By.css("[data-testid='editor-saved']");
const acceptedFact = By.css("[data-testid='editor-accepted']");
const editorAlert = By.css("section[aria-label='Bilingual editorial workspace'] p[role='alert']");
const translationEditor = By.css(".cm-content[aria-label='Translation Markdown']");
const dialogInput = By.css("input[placeholder='Enter revision description...']");
const reviewForm = By.css("section[data-testid='editor-review-pending']");
const statusText = substring => By.xpath(`//p[contains(normalize-space(),'${substring}')]`);
const latestStatus = substring => By.xpath(`//p[contains(normalize-space(),'${substring}')]`);

function locatorHelpers(driver) {
  const locate = (loc, t = 10000, m) => driver.wait(until.elementLocated(loc), t, m ?? `Element not found: ${loc}`);
  const rows = async () => {
    try { return (await driver.findElements(By.css("li[data-testid='book-item']"))).length; } catch { return -1; }
  };
  // Dismissing toasts can move focus while a tab trigger holds it; the journey
  // settles them before interacting so the app is not left on another tab.
  const settleToasts = async () => {
    for (let i = 0; i < 100; i++) {
      if ((await driver.findElements(By.css("li[data-sonner-toast]"))).length === 0) return;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
  };
  const visibleTranslationEditor = async () => {
    const rects = await driver.executeScript(
      "return [...document.querySelectorAll('.cm-content[aria-label=\\'Translation Markdown\\']')]"
      + ".map(e => { const r = e.getBoundingClientRect(); return { w: r.width, h: r.height }; });");
    const index = rects.findIndex(rect => rect.w > 0 && rect.h > 0);
    if (index < 0) return null;
    return (await driver.findElements(translationEditor))[index] ?? null;
  };
  const waitWorkspaceVisible = () => driver.wait(async () => driver.executeScript(
    "const sections = document.querySelectorAll(\"section[aria-label='Bilingual editorial workspace']\"); return [...sections].some(s => !!s.offsetParent);"),
    15000, "workspace never became visible");
  const press = async (loc, t = 15000, m) => {
    const element = await locate(loc, t, m);
    await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
    await driver.wait(until.elementIsEnabled(element), t, m ?? `control stayed disabled: ${loc}`);
    await element.click();
    return element;
  };
  const waitAlertText = async (timeout, message) => driver.wait(async () => {
    for (const alert of await driver.findElements(editorAlert)) {
      try {
        if (!(await alert.isDisplayed())) continue;
        const text = (await alert.getText()).trim();
        if (text) return text;
      } catch { /* re-render */ }
    }
    return false;
  }, timeout, message);
  const ensureEditor = async () => {
    await settleToasts();
    const active = await driver.executeScript(
      "return document.querySelector(\"[role='tab'][aria-selected='true']\")?.textContent;");
    if (active !== "Translations") {
      await (await locate(tab("Translations"))).click();
      await settleToasts();
    }
    await waitWorkspaceVisible();
  };
  const typeInto = async text => {
    await ensureEditor();
    let content = null;
    for (let i = 0; i < 100 && !content; i++) {
      content = await visibleTranslationEditor();
      if (!content) await new Promise(resolve => setTimeout(resolve, 150));
    }
    assert.ok(content, "no visible translation editor to type into");
    await driver.executeScript("arguments[0].scrollIntoView({block:'center'})", content);
    await content.click();
    await driver.actions().sendKeys(text).perform();
  };
  const editorText = () => driver.executeScript(
    "const els=document.querySelectorAll('.cm-content[aria-label=\\'Translation Markdown\\']');"
    + "for (const el of els) { const r = el.getBoundingClientRect(); if (r.width > 0 && r.height > 0) return el.textContent; }"
    + "return null;");
  const storeGitHubToken = async () => {
    const result = await driver.executeScript(
      "return window.__TAURI_INTERNALS__.invoke('github_store_token', { token: 'e2e-latest-token' }).then(v => 'stored:' + JSON.stringify(v)).catch(e => 'failed:' + e);");
    assert.ok(String(result).startsWith("stored"), `github_store_token failed: ${result}`);
  };
  const saveToGitHub = async (message, expect = "Committed and pushed successfully") => {
    await settleToasts();
    await (await locate(tab("Changes"), 10000, "Changes tab missing")).click();
    await (await locate(button("Save to GitHub"), 10000, "Save to GitHub button missing")).click();
    const input = await locate(dialogInput, 10000, "Commit dialog input missing");
    await input.sendKeys(message);
    await (await locate(button("Save to Cloud (Github)"))).click();
    await locate(statusText(expect), 30000, `Save to GitHub never reported: ${expect}`);
    assert.equal((await driver.findElements(dialogInput)).length, 0, "Commit dialog did not close on success");
    await settleToasts();
  };
  const getLatest = async expect => {
    await settleToasts();
    await (await locate(tab("Changes"), 10000, "Changes tab missing")).click();
    await settleToasts();
    const syncButton = await locate(button("Get latest from Github"), 10000, "Get latest button missing");
    await driver.wait(until.elementIsEnabled(syncButton), 15000, "Get latest must become enabled before the batch");
    assert.ok(await syncButton.isEnabled(), "Get latest must be enabled before the batch");
    await syncButton.click();
    await locate(latestStatus(expect), 30000, `Get Latest never reported: ${expect}`);
  };
  const openEdition = async editionBookPath => {
    await settleToasts();
    await (await locate(tab("Books"), 10000)).click();
    await (await locate(By.xpath(`//li[@data-book-path='${editionBookPath}']//div[contains(@class,'font-medium')]`))).click();
    await (await locate(tab("Translations"), 10000)).click();
  };
  return { locate, press, rows, typeInto, editorText, waitWorkspaceVisible, waitAlertText, ensureEditor, settleToasts,
    storeGitHubToken, saveToGitHub, getLatest, openEdition };
}

async function bootSession(driverPort, workspacePath, sessionName) {
  const sessionEnv = { ...env,
    ...(workspaceRewrites.get(workspacePath) ?? {}),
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

async function createEdition(driver, helpers, workspace, folderName) {
  await createTranslationEdition(driver, { name: "Get Latest", folder: folderName, returnToBooks: false });
  await helpers.waitWorkspaceVisible();
  await driver.wait(async () => existsSync(workspace.chaptersJson), 10000, "editorial state not initialized");
  const chapter = await driver.wait(
    until.elementLocated(By.xpath("//nav[@aria-label='Chapters in publication order']//button[@aria-label='Chapter One']")),
    15000,
    "Chapter One button missing");
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'})", chapter);
  await chapter.click();
}

try {
  for (const candidate of [1420, port, port + 1, port + 2, port + 3, port + 4, port + 5, port + 6, port + 7]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
  for (let i = 0; i < 100; i++) { try { if ((await fetch("http://127.0.0.1:1420")).ok) break; } catch {} await new Promise(r => setTimeout(r, 100)); }

  // ================= Scenario A: settlement before the pull ================
  const a = makeWorkspace("latest-a");
  let aRemoteHead;
  let driver = await bootSession(port, a.library, "a");
  let helpers = locatorHelpers(driver);
  try {
    await createEdition(driver, helpers, a, "latest-a-en");
    await helpers.typeInto("Base settled wording.");
    await driver.wait(async () => (await (await helpers.locate(savedFact)).getText()).trim() === "Saved", 15000, "base autosave never settled");
    await (await helpers.locate(button("Accept chapter"))).click();
    await driver.wait(async () => (await (await helpers.locate(acceptedFact)).getText()).trim() === "Accepted", 15000, "acceptance did not complete");
    const baseState = readState(a.chaptersJson);
    assert.equal(baseState.chapters[0].acceptances.length, 1, "base acceptance must exist");

    await helpers.storeGitHubToken();
    await helpers.saveToGitHub("E2E get-latest base");
    assert.ok(treeClean(a.library), "Save to GitHub must leave a clean tree");
    const aCommitted = localHead(a.library);
    assert.equal(remoteTracking(a.library), aCommitted, "the local must observe its own pushed head");
    // The collaborator updates the SOURCE upstream (a disjoint path from the
    // edition settlement commit), so the later rebase cannot conflict.
    aRemoteHead = advanceRemote(a, "original/novel.md", " Remote source updated.");
    assert.notEqual(aRemoteHead, aCommitted, "the remote must advance beyond the pushed head");

    // Deterministic pending input: one failed autosave against a read-only
    // edition dir preserves the buffer and suppresses retries, so only the
    // Get Latest batch can settle the wording typed afterwards.
    chmodDirs(a.editionDir, 555);
    await helpers.typeInto("Seed pending ");
    await helpers.waitAlertText(8000, "failed-autosave alert did not appear");
    chmodDirs(a.editionDir, 755);
    await helpers.typeInto("settled for latest.");
    assert.equal(await helpers.editorText(), A_BUFFER, "the local buffer must hold the full pending wording");
    assert.ok(!readFileSync(a.editionBookPath, "utf8").includes("settled for latest."),
      "pending wording must not be on disk before the batch settles it");

    await helpers.getLatest("Use Save to GitHub first");
    const aCanonical = readFileSync(a.editionBookPath, "utf8");
    assert.equal(aCanonical, A_BUFFER, "the batch must settle the exact pending buffer to canonical before the pull");
    const aState = readState(a.chaptersJson);
    assert.notEqual(aState.revision, baseState.revision, "settlement before the pull must advance the revision");
    assert.equal(aState.chapters[0].acceptances.length, 1, "settlement before the pull must preserve acceptance");
    assert.ok(draftsOf(a.stateDir).some(draft => draft.raw.includes(sha256(A_BUFFER))),
      "the settled checkpoint must hold the full buffer");
    assert.ok(!aCanonical.includes("Remote source updated."), "the deferred pull must not deliver remote changes");
    assert.equal(remoteTracking(a.library), aCommitted, "a deferred pull must not move remote-tracking state");
    assert.equal(localHead(a.library), aCommitted, "a deferred pull must not rebase or merge local history");
    assert.equal(bareHead(a.bare), aRemoteHead, "the remote itself must stay untouched");
    assert.ok(!treeClean(a.library), "the settled work must remain uncommitted, as the guidance states");
    console.log("SCENARIO A1 ok: settlement published the buffer; the two-step commit-first guidance deferred the pull");

    // ---- Phase 2: Save to GitHub, then Get Latest again in the SAME process --
    // The settlement was already flushed by the batch above, so the Save batch's
    // own acknowledgment is idle. Save fetches the advanced remote, rebases the
    // local commit onto it and pushes the result before reporting success.
    await helpers.saveToGitHub("E2E settled wording", "Committed");
    assert.ok(treeClean(a.library), "Save to GitHub must commit the settled work and clean the tree");
    const aRebasedHead = localHead(a.library);
    assert.notEqual(aRebasedHead, aCommitted, "the save must commit the settled work");
    assert.equal(remoteTracking(a.library), aRebasedHead,
      "the save must publish the rebased commit and refresh remote-tracking state");
    assert.equal(bareHead(a.bare), aRebasedHead,
      "the save must push the rebased commit onto the advanced remote");
    execSync(`git merge-base --is-ancestor ${aRemoteHead} HEAD`, { cwd: a.library });
    const aPulledSource = readFileSync(path.join(a.library, "original", "novel.md"), "utf8");
    assert.ok(aPulledSource.includes("Remote source updated."),
      "the save rebase must bring the disjoint remote change to disk");
    assert.equal(readFileSync(a.editionBookPath, "utf8"), A_BUFFER,
      "the save rebase must preserve the committed settled manuscript");

    const aBeforeIdle = editorialFingerprint(a);
    await helpers.getLatest("Synced successfully");
    const aAfterIdle = editorialFingerprint(a);
    assert.deepEqual(aAfterIdle, aBeforeIdle,
      "the idle acknowledgment must publish nothing: same revision, draft, snapshots and state on disk");
    assert.equal(aAfterIdle.revision, aBeforeIdle.revision,
      "the idle acknowledgment must not advance the checkpoint revision");
    assert.equal(aAfterIdle.snapshots.length, aBeforeIdle.snapshots.length,
      "the idle acknowledgment must not add snapshot files");
    assert.equal(readFileSync(a.editionBookPath, "utf8"), A_BUFFER,
      "the pull must preserve the committed settled manuscript");
    assert.ok(treeClean(a.library), "the same-process pull must leave a clean tree");
    assert.equal(localHead(a.library), remoteTracking(a.library),
      "the rebased commit must be pushed, so HEAD and remote-tracking agree");
    await (await helpers.locate(tab("Translations"))).click();
    await helpers.waitWorkspaceVisible();
    assert.equal(await helpers.editorText(), A_BUFFER,
      "the pull must not auto-refresh or replace the retained editor wording");
    console.log("SCENARIO A2 ok: Save rebased over the advanced remote and pushed; Get Latest left editorial state untouched");

    // ---- Phase 3: the pulled manuscript behind the still-open editor --------
    // A collaborator now changes the manuscript itself upstream. The pull still
    // completes in this process (fast-forward over the pushed settlement), and
    // the editor's next settlement must refuse to overwrite the pulled text.
    const aManuscriptBeforeExternal = readFileSync(a.editionBookPath, "utf8");
    const aExternalRemoteHead = advanceRemote(a, a.editionRel, " Remote collaborator wording.");
    const aBeforeManuscriptPull = editorialFingerprint(a);
    await helpers.getLatest("Synced successfully");
    const aPulledManuscript = readFileSync(a.editionBookPath, "utf8");
    assert.equal(aPulledManuscript, aManuscriptBeforeExternal + " Remote collaborator wording.",
      "the same-process pull must deliver the remote manuscript change");
    assert.ok(treeClean(a.library), "pulling the external manuscript must leave a clean tree");
    assert.equal(localHead(a.library), bareHead(a.bare),
      "the local head must fast-forward to the remote after the external manuscript commit");
    assert.equal(localHead(a.library), aExternalRemoteHead, "HEAD must equal the new remote head");
    assert.deepEqual(editorialFingerprint(a), aBeforeManuscriptPull,
      "pulling the manuscript must not rewrite the owned checkpoint or its snapshots");

    await (await helpers.locate(tab("Translations"))).click();
    await helpers.waitWorkspaceVisible();
    await helpers.typeInto("!");
    const refusalAlert = await helpers.waitAlertText(15000,
      "the pulled manuscript behind the open editor must refuse the next edit");
    assert.match(refusalAlert, /reconcile/i,
      `the refusal must demand explicit reconciliation; saw ${JSON.stringify(refusalAlert)}`);
    assert.equal(readFileSync(a.editionBookPath, "utf8"), aPulledManuscript,
      "the refused edit must not overwrite the pulled manuscript on disk");
    const aRefusedText = await helpers.editorText();
    assert.equal(aRefusedText?.length, A_BUFFER.length + 1,
      "the refused edit must keep the local buffer instead of adopting the pulled manuscript");
    assert.ok(aRefusedText?.includes("!"), "the local wording must survive the refused edit");
    assert.ok(!aRefusedText?.includes("Remote collaborator wording."),
      "the pulled wording must not be adopted into the open editor");
    await refreshExternalChanges(helpers.press);
    await helpers.locate(reviewForm, 15000, "explicit Refresh must surface the pulled manuscript against the checkpoint");
    assert.ok((await driver.findElements(By.css("section[data-testid='editor-review-pending'] ol li button[role='combobox']"))).length === 2,
      "the competing review must offer one wording choice per observed chapter");
    console.log("SCENARIO A3 ok: the pulled manuscript behind the open editor refused the next edit and stayed intact");
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
    await new Promise(resolve => setTimeout(resolve, 1000));
  }

  // ================= Scenario B: clean pull, no auto-refresh ================
  const b = makeWorkspace("latest-b");
  driver = await bootSession(port + 2, b.library, "b1");
  helpers = locatorHelpers(driver);
  try {
    await createEdition(driver, helpers, b, "latest-b-en");
    await helpers.typeInto("Base settled wording.");
    await driver.wait(async () => (await (await helpers.locate(savedFact)).getText()).trim() === "Saved", 15000, "base autosave never settled");
    await helpers.storeGitHubToken();
    await helpers.saveToGitHub("E2E get-latest base");
    assert.ok(treeClean(b.library), "Save to GitHub must leave a clean tree");
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
    await new Promise(resolve => setTimeout(resolve, 1000));
  }
  const bCommitted = localHead(b.library);
  const persistedDraft = JSON.parse(draftsOf(b.stateDir)[0].raw).revision;
  const bRemoteHead = advanceRemote(b, b.editionRel, " Remote B wording.");
  assert.notEqual(bRemoteHead, bCommitted, "the remote must advance beyond the committed head");

  driver = await bootSession(port + 4, b.library, "b2");
  helpers = locatorHelpers(driver);
  try {
    // No editor session is opened: with no owned session the batch is empty.
    await helpers.storeGitHubToken();
    await helpers.getLatest("Synced successfully");
    const pulled = readFileSync(b.editionBookPath, "utf8");
    assert.ok(pulled.includes("Remote B wording."), "the successful pull must bring the remote change to disk");
    assert.equal(remoteTracking(b.library), bRemoteHead, "the pull must advance remote-tracking state");
    assert.equal(localHead(b.library), bRemoteHead, "the pull must fast-forward the local branch");
    assert.ok(treeClean(b.library), "the pull must leave a clean tree");

    // Reopen the edition: the persisted checkpoint's baseline no longer matches
    // the pulled canonical, so the editor refuses to open it and demands
    // reconciliation instead of adopting the pulled text.
    await helpers.openEdition(b.editionBookPath);
    const openAlert = await helpers.waitAlertText(15000,
      "opening after the pull must demand reconciliation");
    assert.match(openAlert, /reconcile/i,
      `opening the checkpoint after a pull must demand explicit reconciliation; saw ${JSON.stringify(openAlert)}`);
    await helpers.locate(button("Retry opening workspace"), 8000, "the refused open must offer an explicit retry");
    assert.equal(await helpers.editorText(), null,
      "the pulled text must not be silently adopted into an editor");
    assert.equal(JSON.parse(draftsOf(b.stateDir)[0].raw).revision, persistedDraft,
      "the pull must not rebase the owned checkpoint");
    assert.ok(readFileSync(b.editionBookPath, "utf8").includes("Remote B wording."),
      "the pulled canonical must stay on disk");
    console.log("SCENARIO B ok: clean pull delivered remote changes; reopening demanded reconciliation instead of adopting");
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
    await new Promise(resolve => setTimeout(resolve, 1000));
  }

  // ================= Scenario C: settlement failure, no pull ===============
  const c = makeWorkspace("latest-c");
  driver = await bootSession(port + 6, c.library, "c");
  helpers = locatorHelpers(driver);
  try {
    await createEdition(driver, helpers, c, "latest-c-en");
    await helpers.typeInto("Base settled wording.");
    await driver.wait(async () => (await (await helpers.locate(savedFact)).getText()).trim() === "Saved", 15000, "base autosave never settled");
    await (await helpers.locate(button("Accept chapter"))).click();
    await driver.wait(async () => (await (await helpers.locate(acceptedFact)).getText()).trim() === "Accepted", 15000, "acceptance did not complete");
    await helpers.storeGitHubToken();
    await helpers.saveToGitHub("E2E get-latest base");
    assert.ok(treeClean(c.library), "Save to GitHub must leave a clean tree");
    const cCommitted = localHead(c.library);

    // External canonical rewrite: another collaborator writes the manuscript
    // outside the editor, so the next publication no longer matches its baseline.
    writeFileSync(c.editionBookPath, readFileSync(c.editionBookPath, "utf8") + " External competing wording.");
    const externalText = readFileSync(c.editionBookPath, "utf8");
    await (await helpers.locate(tab("Translations"))).click();
    await helpers.waitWorkspaceVisible();
    await helpers.typeInto("Preserved local wording.");
    const settlementAlert = await helpers.waitAlertText(15000,
      "the external rewrite must fail the autosave settlement");
    assert.match(settlementAlert, /reconcile/i,
      `the failed settlement must demand reconciliation; saw ${JSON.stringify(settlementAlert)}`);

    await helpers.getLatest("Get Latest was not started");
    assert.equal(readFileSync(c.editionBookPath, "utf8"), externalText,
      "a failed settlement must not reset or adopt the external canonical text");
    assert.equal(remoteTracking(c.library), cCommitted, "a failed settlement must not move remote-tracking state");
    assert.equal(localHead(c.library), cCommitted, "a failed settlement must not rebase local history");
    const syncButton = await helpers.locate(button("Get latest from Github"));
    await driver.wait(until.elementIsEnabled(syncButton), 15000, "Get Latest must recover after a refused batch");
    assert.ok(await syncButton.isEnabled(), "Get Latest must recover after a refused batch");
    await (await helpers.locate(tab("Translations"))).click();
    await helpers.waitWorkspaceVisible();
    assert.ok((await helpers.editorText())?.includes("Preserved local wording."),
      "the local wording must be preserved through the refused batch");
    await helpers.typeInto("!");
    assert.ok((await helpers.editorText()).endsWith("Preserved local wording.!"),
      "the editor must stay editable after the refused batch");

    await refreshExternalChanges(helpers.press);
    await helpers.locate(reviewForm, 15000, "explicit Refresh must surface the competing state");
    assert.ok((await driver.findElements(By.css("section[data-testid='editor-review-pending'] ol li button[role='combobox']"))).length === 2,
      "the competing review must offer one wording choice per observed chapter");
    console.log("SCENARIO C ok: failed settlement kept the pull dormant; Refresh surfaced the competing review");
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
    driver = null;
  }

  console.log(`PASS: native settlement-gated Get Latest journey; fixtures retained at ${scratch}`);
} finally {
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
