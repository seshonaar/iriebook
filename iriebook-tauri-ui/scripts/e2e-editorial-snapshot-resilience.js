#!/usr/bin/env node
// Native editorial snapshot-resilience acceptance.
//
// Exercises real disk state, local Git history, editorial open/list commands,
// draft quarantine and the native editor UI on fresh app processes:
// A. A saved edition whose working snapshot is missing from both snapshot stores
//    is restored from the local Git object history after skipping a later commit
//    whose copy has a mismatched SHA-256, cached under .iriebook/local, and opens
//    in the editor with the saved wording. The local clean draft is not
//    quarantined because recovery succeeds first.
// B. In a non-Git library, an unrecoverable dirty draft checkpoint and a malformed
//    draft checkpoint are moved byte-identically to
//    .iriebook/local/translation/quarantine/drafts/, skipped from listing, and the
//    saved edition opens in the editor without a checkpoint prompt or alert.
// C. In a non-Git library, an unrecoverable missing working snapshot shows the
//    plain-language saved-content error and an explicit retry, never the old
//    developer-facing snapshot message.

import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { spawn, spawnSync } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition, switchTab, waitForTranslationWorkspace } from "./e2e-translation-creation.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native snapshot-resilience E2E requires WebKitWebDriver. Missing: ${nativeDriver}`);

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/editorial-snapshot-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const basePort = Number(process.env.SNAPSHOT_DRIVER_PORT || 9920);
const vitePort = Number(process.env.IRIEBOOK_E2E_VITE_PORT || 1420);
const viteUrl = `http://127.0.0.1:${vitePort}`;

const owned = [];
let vite = null;
let driver = null;
let chmoddedDirectory = null;
let bootCounter = 0;

function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}

async function ready(url, child) {
  for (let i = 0; i < 200; i++) {
    if (child?.exitCode !== null) throw new Error(`process exited: ${child.exitCode}`);
    try {
      if ((await fetch(url)).ok) return;
    } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw new Error(`service did not start: ${url}`);
}

function git(args, cwd) {
  const result = spawnSync("git", args, { cwd, encoding: "utf8" });
  assert.equal(result.status, 0, `git ${args.join(" ")} failed: ${result.stderr || result.stdout}`);
  return result.stdout.trim();
}

function chmodDir(dir, mode) {
  spawnSync("chmod", [mode, dir]);
}

function writeBook(library) {
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  writeFileSync(path.join(originalDir, "novel.md"),
    "## Chapter One\nFirst source text.\n\n## Chapter Two\nSecond source text.\n");
  writeFileSync(path.join(originalDir, "metadata.yaml"),
    "title: Snapshot Resilience\nauthor: Test Author\nlanguage: ro\n");
}

function editionPaths(library) {
  const translations = path.join(library, "original", "translations");
  const folders = readdirSync(translations, { withFileTypes: true })
    .filter(entry => entry.isDirectory())
    .map(entry => entry.name);
  assert.equal(folders.length, 1, `expected one translation edition, saw ${JSON.stringify(folders)}`);
  const editionDir = path.join(translations, folders[0]);
  const stateDir = path.join(editionDir, ".iriebook", "translation");
  return {
    editionDir,
    bookPath: path.join(editionDir, "manuscript.md"),
    stateDir,
    chaptersJson: path.join(stateDir, "chapters.json"),
    draftsDir: path.join(stateDir, "drafts"),
    trackedSnapshotsDir: path.join(stateDir, "snapshots"),
    localDir: path.join(editionDir, ".iriebook", "local"),
    localSnapshotsDir: path.join(editionDir, ".iriebook", "local", "translation", "snapshots"),
    quarantineDraftsDir: path.join(editionDir, ".iriebook", "local", "translation", "quarantine", "drafts"),
  };
}

function draftFiles(paths) {
  if (!existsSync(paths.draftsDir)) return [];
  return readdirSync(paths.draftsDir)
    .filter(name => name.endsWith(".json"))
    .map(name => {
      const filePath = path.join(paths.draftsDir, name);
      const raw = readFileSync(filePath, "utf8");
      let parsed = null;
      try { parsed = JSON.parse(raw); } catch { /* malformed draft */ }
      return { name, id: name.slice(0, -5), filePath, raw, bytes: readFileSync(filePath), parsed };
    });
}

function isDirtyDraft(checkpoint) {
  if (!checkpoint?.baseline || !Array.isArray(checkpoint.chapters)) return false;
  const chaptersChanged = checkpoint.chapters.some((chapter, index) => {
    const saved = checkpoint.baseline.chapters?.[index];
    return !saved || chapter.text !== saved.working;
  });
  const metadataChanged = (() => {
    const draft = checkpoint.metadata;
    const saved = checkpoint.baseline.metadata;
    if (draft && saved) return draft.text !== saved.working;
    return Boolean(draft) !== Boolean(saved);
  })();
  return chaptersChanged || metadataChanged;
}

function quarantineFiles(paths) {
  if (!existsSync(paths.quarantineDraftsDir)) return [];
  return readdirSync(paths.quarantineDraftsDir).map(name => ({
    name,
    path: path.join(paths.quarantineDraftsDir, name),
    bytes: readFileSync(path.join(paths.quarantineDraftsDir, name)),
  }));
}

function sessionEnv(sessionName, workspacePath) {
  const uniqueName = `${sessionName}-${bootCounter++}`;
  return {
    ...process.env,
    TMPDIR: tmpDir,
    XDG_CONFIG_HOME: path.join(scratch, `config-${uniqueName}`),
    XDG_DATA_HOME: path.join(scratch, `data-${uniqueName}`),
    IRIEBOOK_WORKSPACE: workspacePath,
  };
}

async function bootSession(driverPort, workspacePath, sessionName) {
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(driverPort), "--native-port", String(driverPort + 1)],
    { env: sessionEnv(sessionName, workspacePath) });
  await ready(`http://127.0.0.1:${driverPort}/status`, server);
  let session = null;
  try {
    session = await new Builder().usingServer(`http://127.0.0.1:${driverPort}`)
      .withCapabilities({
        browserName: "wry",
        "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") },
      }).build();
    await session.manage().setTimeouts({ implicit: 0 });
    await session.wait(async () => (await session.findElements(By.css("li[data-testid='book-item']"))).length > 0,
      30000, "book row did not load");
    return session;
  } catch (error) {
    if (session) { try { await session.quit(); } catch { /* gone */ } }
    throw error;
  }
}

async function closeDriver() {
  if (!driver) return;
  try { await driver.quit(); } catch { /* gone */ }
  driver = null;
  await new Promise(resolve => setTimeout(resolve, 500));
}

const workspace = By.css("section[aria-label='Bilingual editorial workspace']");
const savedFact = By.css("[data-testid='editor-saved']");

async function visibleAlertTexts(session) {
  return session.executeScript(`
    return [...document.querySelectorAll("section[aria-label='Bilingual editorial workspace'] p[role='alert']")]
      .filter(element => element.offsetParent !== null)
      .map(element => (element.textContent || "").trim())
      .filter(Boolean);
  `);
}

async function waitForAlert(session, predicate, timeout, message) {
  const deadline = Date.now() + timeout;
  let seen = [];
  while (Date.now() < deadline) {
    seen = await visibleAlertTexts(session);
    const match = seen.find(predicate);
    if (match) return match;
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw new Error(`${message}; visible alerts: ${JSON.stringify(seen)}`);
}

async function visibleEditorText(session) {
  return session.executeScript(`
    const editors = document.querySelectorAll(".cm-content[aria-label='Translation Markdown']");
    for (const editor of editors) {
      const rect = editor.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) return editor.textContent || "";
    }
    return null;
  `);
}

async function visibleTranslationEditorElement(session) {
  for (const content of await session.findElements(By.css(".cm-content[aria-label='Translation Markdown']"))) {
    try { if (await content.isDisplayed()) return content; } catch { /* re-render */ }
  }
  return null;
}

async function waitForVisibleEditor(session, timeout = 20000) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    const editor = await visibleTranslationEditorElement(session);
    if (editor) return editor;
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw new Error("translation editor never became visible");
}

async function waitForFileContent(filePath, predicate, timeout = 20000, message = `file did not reach expected content: ${filePath}`) {
  const deadline = Date.now() + timeout;
  let last = null;
  while (Date.now() < deadline) {
    if (existsSync(filePath)) {
      last = readFileSync(filePath, "utf8");
      if (predicate(last)) return last;
    }
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw new Error(`${message}; last=${JSON.stringify(last)}`);
}

let scenarioPortOffset = 0;

function nextDriverPort() {
  return basePort + (scenarioPortOffset++) * 2;
}

async function setupSavedEdition(name, wording) {
  const library = path.join(scratch, name);
  mkdirSync(library, { recursive: true });
  writeBook(library);
  driver = await bootSession(nextDriverPort(), library, `${name}-setup`);
  await createTranslationEdition(driver, { name, folder: "en", returnToBooks: false });
  await waitForTranslationWorkspace(driver, 25000);
  const paths = editionPaths(library);
  await saveChapterWordingOnCurrent(driver, paths, wording);
  await closeDriver();
  return { library, paths };
}

async function selectChapter(session, name) {
  const chapter = await session.wait(
    until.elementLocated(By.xpath(`//nav[@aria-label='Chapters in publication order']//button[@aria-label='${name}']`)),
    15000,
    `${name} button missing`,
  );
  await session.executeScript("arguments[0].scrollIntoView({block:'center'});", chapter);
  await chapter.click();
  await session.wait(async () => session.executeScript(`
    const button = [...document.querySelectorAll("nav[aria-label='Chapters in publication order'] button")]
      .find(item => item.getAttribute("aria-label") === arguments[0]);
    return button?.getAttribute("aria-current") === "page";
  `, name), 10000, `${name} never became the selected chapter`);
  return waitForVisibleEditor(session);
}

async function saveChapterWordingOnCurrent(session, paths, wording) {
  const editor = await selectChapter(session, "Chapter One");
  await session.executeScript("arguments[0].scrollIntoView({block:'center'});", editor);
  await editor.click();
  await session.actions().sendKeys(wording).perform();
  await session.wait(async () => {
    const badge = await session.findElements(savedFact);
    return badge.length > 0 && (await badge[0].getText()).trim() === "Saved";
  }, 20000, "chapter edit never settled to Saved");
  await waitForFileContent(paths.bookPath, text => text.includes(wording), 15000,
    "saved wording never reached the canonical manuscript");
  const deadline = Date.now() + 15000;
  let recorded = false;
  while (Date.now() < deadline) {
    try {
      const state = JSON.parse(readFileSync(paths.chaptersJson, "utf8"));
      const working = (state.chapters ?? state)[0]?.working;
      if (working) {
        const snapshot = path.join(paths.trackedSnapshotsDir, `${working}.md`);
        if (existsSync(snapshot) && readFileSync(snapshot, "utf8").includes(wording)) {
          recorded = true;
          break;
        }
      }
    } catch { /* not written yet */ }
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  assert.ok(recorded, "saved working snapshot was not recorded in chapters.json and tracked snapshots");
}

async function openEdition(session, paths) {
  await switchTab(session, "Books");
  for (let i = 0; i < 200; i++) {
    const toasts = await session.findElements(By.css("li[data-sonner-toast]"));
    if (toasts.length === 0) break;
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  const row = await session.wait(until.elementLocated(
    By.xpath(`//li[@data-book-path='${paths.bookPath}']//div[contains(@class,'font-medium')]`)),
    20000, "edition row missing from Books");
  await session.executeScript("arguments[0].scrollIntoView({block:'center'});", row);
  await row.click();
  await switchTab(session, "Translations");
}

async function main() {
  for (const candidate of [vitePort, ...Array.from({ length: 12 }, (_, index) => basePort + index)]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }

  await buildTauriBinary(path.join(ui, "src-tauri", "Cargo.toml"));
  vite = start(process.execPath,
    [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1",
      "--port", String(vitePort), "--strictPort"],
    { cwd: ui, detached: true });
  await ready(viteUrl, vite);

  // ================= Scenario A: Git-history recovery + hash verification =====
  let stage = "scenario-A-setup";
  try {
    const wording = "Recoverable saved wording.";
    const tampered = "Tampered snapshot content.\n";
    const { library: aLibrary, paths: aPaths } = await setupSavedEdition("snapshot-git", wording);
    const chapters = JSON.parse(readFileSync(aPaths.chaptersJson, "utf8"));
    const chaptersList = chapters.chapters ?? chapters;
    const workingId = chaptersList[0].working;
    const trackedSnapshot = path.join(aPaths.trackedSnapshotsDir, `${workingId}.md`);
    assert.ok(existsSync(trackedSnapshot), "saved working snapshot was not written to the tracked store");
    const savedSnapshotText = readFileSync(trackedSnapshot, "utf8");
    assert.ok(savedSnapshotText.includes(wording), "tracked snapshot must hold the saved wording");
    const relativeSnapshot = path.relative(aLibrary, trackedSnapshot).split(path.sep).join("/");
    const draftsBefore = draftFiles(aPaths);
    assert.ok(draftsBefore.length >= 1, "setup should leave a local editor checkpoint");

    git(["init", "-b", "main"], aLibrary);
    git(["config", "user.name", "Snapshot E2E"], aLibrary);
    git(["config", "user.email", "snapshot-e2e@example.test"], aLibrary);
    git(["add", "-A"], aLibrary);
    git(["commit", "-q", "-m", "baseline with historical snapshot"], aLibrary);
    git(["ls-files", "--error-unmatch", relativeSnapshot], aLibrary);

    writeFileSync(trackedSnapshot, tampered);
    git(["add", relativeSnapshot], aLibrary);
    git(["commit", "-q", "-m", "tampered snapshot copy"], aLibrary);
    const logCommits = git(["log", "--all", "--format=%H", "--", relativeSnapshot], aLibrary)
      .split(/\r?\n/).filter(Boolean);
    assert.equal(logCommits.length, 2, "fixture should have both valid and tampered historical blobs");

    rmSync(trackedSnapshot, { force: true });
    rmSync(aPaths.localDir, { recursive: true, force: true });
    assert.ok(!existsSync(trackedSnapshot), "missing snapshot must start absent");
    assert.equal(draftFiles(aPaths).length, draftsBefore.length,
      "local draft checkpoint must survive cache deletion");

    stage = "scenario-A-open";
    driver = await bootSession(nextDriverPort(), aLibrary, "snapshot-git-open");
    await openEdition(driver, aPaths);
    await waitForTranslationWorkspace(driver, 25000);
    await selectChapter(driver, "Chapter One");
    const recoveredText = await visibleEditorText(driver);
    assert.ok(recoveredText.includes(wording),
      `editor must show recovered historical wording; saw ${JSON.stringify(recoveredText)}`);
    assert.ok(!recoveredText.includes("Tampered snapshot content"),
      "tampered Git blob with mismatched SHA-256 must never be used");
    const cached = await waitForFileContent(path.join(aPaths.localSnapshotsDir, `${workingId}.md`),
      text => text === savedSnapshotText, 15000, "recovered snapshot was not cached locally");
    assert.equal(cached, savedSnapshotText, "local cache must hold the hash-verified historical snapshot");
    assert.deepEqual(await visibleAlertTexts(driver), [], "recovered edition must open without an error alert");
    assert.deepEqual(quarantineFiles(aPaths), [],
      "valid historical snapshot must let the local draft validate instead of quarantining it");
    assert.ok(readFileSync(aPaths.bookPath, "utf8").includes(wording),
      "canonical manuscript must keep the saved wording");
    console.log("GIT RECOVERY ok: hash-verified historical snapshot restored from earlier commit, cached locally and edition opened; tampered blob rejected and draft not quarantined");
  } finally {
    await closeDriver();
  }

  // ================= Scenario B: quarantine unrecoverable drafts ==============
  stage = "scenario-B-setup";
  try {
    const savedWording = "Saved baseline wording.";
    const unsavedWording = "Local draft that cannot be recovered.";
    const { library: bLibrary, paths: bPaths } = await setupSavedEdition("snapshot-quarantine", savedWording);
    driver = await bootSession(nextDriverPort(), bLibrary, "snapshot-quarantine-setup");
    await openEdition(driver, bPaths);
    await waitForTranslationWorkspace(driver, 25000);
    await selectChapter(driver, "Chapter One");

    chmoddedDirectory = bPaths.editionDir;
    chmodDir(bPaths.editionDir, "555");
    const editor = await waitForVisibleEditor(driver);
    await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", editor);
    await editor.click();
    await driver.actions().sendKeys(unsavedWording).perform();
    await waitForAlert(driver, () => true, 10000, "failed autosave alert did not appear for the dirty draft");
    const dirtyDraft = await (async () => {
      const deadline = Date.now() + 15000;
      while (Date.now() < deadline) {
        const found = draftFiles(bPaths).find(draft => isDirtyDraft(draft.parsed));
        if (found) return found;
        await new Promise(resolve => setTimeout(resolve, 150));
      }
      throw new Error("dirty draft checkpoint was not written");
    })();
    const dirtySnapshotIds = dirtyDraft.parsed.chapters
      .filter((chapter, index) => chapter.text !== dirtyDraft.parsed.baseline.chapters[index].working)
      .map(chapter => chapter.text);
    assert.ok(dirtySnapshotIds.length >= 1, "dirty draft should advance a chapter snapshot");
    for (const snapshotId of dirtySnapshotIds) {
      const localSnapshot = path.join(bPaths.localSnapshotsDir, `${snapshotId}.md`);
      assert.ok(existsSync(localSnapshot), "dirty draft snapshot should exist in the local store before deletion");
      assert.ok(readFileSync(localSnapshot, "utf8").includes(unsavedWording),
        "dirty draft snapshot should hold the unsaved wording");
      assert.ok(!existsSync(path.join(bPaths.trackedSnapshotsDir, `${snapshotId}.md`)),
        "dirty draft snapshot must not be published to the tracked store");
    }
    assert.ok(!readFileSync(bPaths.bookPath, "utf8").includes(unsavedWording),
      "unsaved draft wording must not reach the canonical manuscript");
    chmodDir(bPaths.editionDir, "755");
    chmoddedDirectory = null;
    await closeDriver();

    // The failed canonical write left an interrupted-publication intent; clear
    // that fixture noise so opening exercises the stale-draft quarantine path,
    // then remove local storage making the dirty draft unrecoverable in this
    // non-Git library. Add a malformed checkpoint too.
    rmSync(path.join(bPaths.stateDir, "pending-editorial.json"), { force: true });
    rmSync(bPaths.localDir, { recursive: true, force: true });
    for (const snapshotId of dirtySnapshotIds) {
      assert.ok(!existsSync(path.join(bPaths.localSnapshotsDir, `${snapshotId}.md`)),
        "dirty draft snapshot must be missing from the local store");
    }
    const malformedId = randomUUID();
    const malformedBytes = Buffer.from("{\"format_version\":999}");
    const malformedPath = path.join(bPaths.draftsDir, `${malformedId}.json`);
    writeFileSync(malformedPath, malformedBytes);
    stage = "scenario-B-open";
    driver = await bootSession(nextDriverPort(), bLibrary, "snapshot-quarantine-open");
    await openEdition(driver, bPaths);
    await waitForTranslationWorkspace(driver, 25000);
    await selectChapter(driver, "Chapter One");
    const openText = await visibleEditorText(driver);
    assert.ok(openText.includes(savedWording),
      `saved edition must open with baseline wording; saw ${JSON.stringify(openText)}`);
    assert.ok(!openText.includes(unsavedWording), "quarantined draft wording must not be adopted");
    const prompts = await driver.executeScript(
      "return document.querySelectorAll(\"[data-testid='editor-checkpoint-prompt'], [data-testid='editor-recovery-prompt']\").length;");
    assert.equal(prompts, 0, "quarantined invalid checkpoints must be skipped instead of prompting resume or recovery");
    assert.deepEqual(await visibleAlertTexts(driver), [],
      "quarantining invalid local drafts must not show an error on the saved edition");
    assert.ok(readFileSync(bPaths.bookPath, "utf8").includes(savedWording),
      "canonical manuscript must remain untouched");

    const quarantined = quarantineFiles(bPaths);
    const quarantinedByName = new Map(quarantined.map(file => [file.name, file]));
    assert.ok(quarantinedByName.has(`${dirtyDraft.id}.json`),
      `dirty draft must be preserved in quarantine; saw ${JSON.stringify([...quarantinedByName.keys()])}`);
    assert.deepEqual(quarantinedByName.get(`${dirtyDraft.id}.json`).bytes, dirtyDraft.bytes,
      "quarantined dirty draft bytes must be preserved exactly");
    assert.ok(quarantinedByName.has(`${malformedId}.json`),
      `malformed draft must be preserved in quarantine; saw ${JSON.stringify([...quarantinedByName.keys()])}`);
    assert.deepEqual(quarantinedByName.get(`${malformedId}.json`).bytes, malformedBytes,
      "quarantined malformed draft bytes must be preserved exactly");
    assert.ok(!existsSync(dirtyDraft.filePath), "dirty draft must be moved out of the active drafts folder");
    assert.ok(!existsSync(malformedPath), "malformed draft must be moved out of the active drafts folder");
    assert.deepEqual(quarantineFiles(bPaths).filter(f => f.name.startsWith(randomUUID())), [],
      "no quarantine file names should be generated randomly");
    console.log("QUARANTINE ok: unrecoverable dirty and malformed drafts moved byte-identically to local quarantine, skipped, and saved edition opened without prompt or alert");
  } finally {
    if (chmoddedDirectory) {
      chmodDir(chmoddedDirectory, "755");
      chmoddedDirectory = null;
    }
    await closeDriver();
  }

  // ================= Scenario C: plain-language missing snapshot error ========
  stage = "scenario-C-setup";
  try {
    const wording = "Saved wording that cannot be found.";
    const { library: cLibrary, paths: cPaths } = await setupSavedEdition("snapshot-error", wording);
    const chapters = JSON.parse(readFileSync(cPaths.chaptersJson, "utf8"));
    const chaptersList = chapters.chapters ?? chapters;
    const workingId = chaptersList[0].working;
    const snapshotPath = path.join(cPaths.trackedSnapshotsDir, `${workingId}.md`);
    assert.ok(existsSync(snapshotPath), "saved working snapshot must exist before deletion");
    rmSync(snapshotPath, { force: true });
    rmSync(cPaths.localDir, { recursive: true, force: true });
    assert.ok(!existsSync(path.join(cPaths.localSnapshotsDir, `${workingId}.md`)),
      "missing snapshot must be absent from both stores");

    stage = "scenario-C-open";
    driver = await bootSession(nextDriverPort(), cLibrary, "snapshot-error-open");
    await openEdition(driver, cPaths);
    const errorText = await waitForAlert(driver,
      text => text.includes("Some saved book content could not be found"),
      25000, "plain-language missing snapshot error did not appear");
    assert.ok(errorText.includes("Nothing was deleted; restore this book folder from a backup or Git history, then try opening it again."),
      `missing snapshot error must be plain-language action guidance; saw ${JSON.stringify(errorText)}`);
    assert.ok(!errorText.includes("Editorial snapshot is missing; preserve files and restore it from history"),
      "old developer-facing missing snapshot wording must not be shown");
    assert.equal(await visibleEditorText(driver), null,
      "missing current snapshot must not open a fake editor");
    const retry = await driver.wait(until.elementLocated(By.xpath("//button[normalize-space()='Retry opening workspace']")),
      10000, "retry opening workspace button missing");
    assert.ok(await retry.isDisplayed(), "explicit retry button must be visible after missing snapshot failure");
    assert.ok(!existsSync(path.join(cPaths.localSnapshotsDir, `${workingId}.md`)),
      "non-Git library must not fabricate a missing snapshot");
    console.log("PLAIN ERROR ok: non-Git missing snapshot surfaced plain-language restoration guidance and explicit retry without editor content");
  } finally {
    await closeDriver();
  }

  console.log(`PASS: native editorial snapshot-resilience acceptance; fixtures retained at ${scratch}`);
}

try {
  await main();
} catch (error) {
  console.error("[STAGE] native editorial snapshot-resilience acceptance failed:", error);
  process.exitCode = 1;
} finally {
  if (chmoddedDirectory) {
    try { chmodDir(chmoddedDirectory, "755"); } catch { /* gone */ }
  }
  await closeDriver();
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
  if (vite) { try { process.kill(-vite.pid, "SIGTERM"); } catch { /* gone */ } }
}
