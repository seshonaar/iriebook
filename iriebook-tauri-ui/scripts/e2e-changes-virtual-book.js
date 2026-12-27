#!/usr/bin/env node
// Native virtual-book Changes acceptance.
//
// Exercises durable git + workspace fixtures through the real Tauri command/blocking path,
// book scanning, Changes history, diff tabs and local pencil:
// 1. One virtual-book tab per affected edition and original book; edition tabs use the
//    edition display name, originals use the manuscript file name.
// 2. Metadata, companions, ordered chapter snapshots, shared/edition guidance and asset
//    notes fold into the visible virtual-book diff; snapshot/internal paths never become tabs.
// 3. Root, added and deleted files compare the missing side as empty; multiple editions in
//    one commit each get their own tab alongside the affected original.
// 4. Revision command failures render an inline alert; empty commits render inline empty
//    feedback without opening tabs.
// 5. Snapshot-only local state changes light the edition pencil (not the source book) and
//    open only its virtual local tab.
// 6. Local changes aggregate metadata, snapshot text and changed assets into one tab per
//    affected edition/book; empty local results and local errors surface as toasts.

import assert from "node:assert/strict";
import { createHash, randomUUID } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { spawn, spawnSync } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { switchTab } from "./e2e-translation-creation.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native changes E2E requires WebKitWebDriver. Missing: ${nativeDriver}`);

const scratch = mkdtempSync(path.join(os.tmpdir(), "iriebook-changes-e2e-"));
const basePort = Number(process.env.CHANGES_DRIVER_PORT || 9850);
const vitePort = Number(process.env.IRIEBOOK_E2E_VITE_PORT || 1420);
const viteUrl = `http://127.0.0.1:${vitePort}`;
const library = path.join(scratch, "library");

const sourceBookPath = path.join(library, "story", "story.md");
const englishBookPath = path.join(library, "story", "translations", "english", "manuscript.md");
const frenchBookPath = path.join(library, "story", "translations", "french", "manuscript.md");
const englishFolder = "story/translations/english";

const owned = [];
let vite = null;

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

function git(args) {
  const result = spawnSync("git", args, { cwd: library, encoding: "utf8" });
  if (result.status !== 0) {
    throw new Error(`git ${args.join(" ")} failed: ${result.stderr}`);
  }
  return result.stdout.trim();
}

function commit(message) {
  git(["add", "-A"]);
  git(["commit", "-m", message]);
  return git(["rev-parse", "HEAD"]);
}

function write(relative, content) {
  const file = path.join(library, relative);
  mkdirSync(path.dirname(file), { recursive: true });
  writeFileSync(file, content);
}

function remove(relative) {
  rmSync(path.join(library, relative), { recursive: true, force: true });
}

function snapshotId(text) {
  return createHash("sha256").update(text).digest("hex");
}

function snapshotRelative(editionFolder, id) {
  return `${editionFolder}/.iriebook/translation/snapshots/${id}.md`;
}

const sourceId = randomUUID();
const englishEditionId = randomUUID();
const frenchEditionId = randomUUID();

function writeOriginal({ title, prose, cover, sharedGuidance }) {
  write("story/story.md", `# Original Story\n\n${prose}\n`);
  write("story/metadata.yaml", `title: ${title}\nauthor: E2E Author\nlanguage: ro\n`);
  write("story/cover.yaml", "title_page:\n  accent: red\n");
  write("story/blurb.md", "Original blurb.\n");
  write("story/copyright.txt", "Copyright original.\n");
  write("story/content-images.yaml", "images: []\n");
  write("story/config.json", "{\"style\":\"default\"}\n");
  write("story/cover.jpg", Buffer.from(cover));
  write("story/.iriebook/translations/project.json", JSON.stringify({
    format_version: 1,
    source_id: sourceId,
    manuscript: "story.md",
  }, null, 2) + "\n");
  write("story/.iriebook/translations/manual-instructions.md", sharedGuidance);
}

const defaultPdfProfile = {
  id: "draft_2_digital",
  label: "Draft2Digital",
  page: { width: "5.5in", height: "8.5in" },
  title_page: { bottom_lines: [] },
  render: {
    enabled: true,
    font_family: "Liberation Serif",
    font_size: "11pt",
    line_spacing: 1.2,
    inner_margin: "2.2cm",
    outer_margin: "1.8cm",
    top_margin: "1.8cm",
    bottom_margin: "1.8cm",
    justified: true,
    pdf_engine: "xelatex",
  },
  copyright: { type: "standard" },
  identifier_display: "simple",
  readonly: true,
};

function writeEdition({
  folder, editionId, name, target, chapters, metadataTitle, blurb, cover, editionGuidance,
}) {
  const manifest = {
    format_version: 1,
    edition_id: editionId,
    source_id: sourceId,
    name,
    source_language: "ro",
    target_language: target,
    manuscript: "manuscript.md",
  };
  const sourceTexts = chapters.map((_, index) => `Source chapter ${index + 1} for ${name}.\n`);
  const wholeSource = `Whole source for ${name}.\n`;
  const manuscript = chapters.join("");
  for (const [index, text] of sourceTexts.entries()) {
    write(snapshotRelative(folder, snapshotId(text)), text);
    write(snapshotRelative(folder, snapshotId(chapters[index])), chapters[index]);
  }
  write(snapshotRelative(folder, snapshotId(wholeSource)), wholeSource);
  write(snapshotRelative(folder, snapshotId(manuscript)), manuscript);
  const state = {
    format_version: 1,
    edition_id: editionId,
    source_id: sourceId,
    revision: randomUUID(),
    source: snapshotId(wholeSource),
    manuscript: snapshotId(manuscript),
    chapters: chapters.map((text, index) => ({
      id: randomUUID(),
      kind: "Chapter",
      heading: `Chapter ${index + 1}`,
      source: snapshotId(sourceTexts[index]),
      working: snapshotId(text),
      acceptances: [],
    })),
  };
  write(`${folder}/.iriebook/translation/edition.json`, JSON.stringify(manifest, null, 2) + "\n");
  write(`${folder}/.iriebook/translation/chapters.json`, JSON.stringify(state, null, 2) + "\n");
  write(`${folder}/manuscript.md`, manuscript);
  write(`${folder}/metadata.yaml`, `title: ${metadataTitle}\nauthor: E2E Author\nlanguage: ro\n`);
  if (blurb !== undefined) write(`${folder}/blurb.md`, blurb);
  write(`${folder}/cover.jpg`, Buffer.from(cover));
  if (editionGuidance !== undefined) {
    write(`${folder}/.iriebook/translation/manual-instructions.md`, editionGuidance);
  }
  write(`${folder}/profiles/pdf/draft_2_digital/profile.json`,
    JSON.stringify(defaultPdfProfile, null, 2) + "\n");
}

function updateLocalSnapshotOnly(editionFolder, chapterText) {
  const stateRelative = `${editionFolder}/.iriebook/translation/chapters.json`;
  const statePath = path.join(library, stateRelative);
  const state = JSON.parse(readFileSync(statePath, "utf8"));
  const newId = snapshotId(chapterText);
  write(snapshotRelative(editionFolder, newId), chapterText);
  state.chapters[0].working = newId;
  state.revision = randomUUID();
  write(stateRelative, JSON.stringify(state, null, 2) + "\n");
}

mkdirSync(library, { recursive: true });
git(["init"]);
git(["config", "user.email", "e2e@iriebook.test"]);
git(["config", "user.name", "E2E Driver"]);

writeOriginal({
  title: "Original Story",
  prose: "Original prose line one.",
  cover: "original-cover-initial",
  sharedGuidance: "Shared guidance initial.\n",
});
writeEdition({
  folder: englishFolder,
  editionId: englishEditionId,
  name: "English Edition",
  target: "en",
  chapters: [
    "## Chapter One\n\nEnglish one initial.\n",
    "## Chapter Two\n\nEnglish two initial.\n",
  ],
  metadataTitle: "English Edition",
  blurb: "English blurb.\n",
  cover: "english-cover-initial",
  editionGuidance: "English guidance initial.\n",
});
writeEdition({
  folder: "story/translations/french",
  editionId: frenchEditionId,
  name: "French Edition",
  target: "fr",
  chapters: ["## Chapitre Un\n\nFrench one initial.\n"],
  metadataTitle: "French Edition",
  cover: "french-cover-initial",
  editionGuidance: "French guidance initial.\n",
});
const rootCommit = commit("root initial library");

writeOriginal({
  title: "Original Story Revised",
  prose: "Original prose revised.",
  cover: "original-cover-revised",
  sharedGuidance: "Shared guidance revised.\n",
});
writeEdition({
  folder: englishFolder,
  editionId: englishEditionId,
  name: "English Edition",
  target: "en",
  chapters: [
    "## Chapter One\n\nEnglish one revised.\n",
    "## Chapter Two\n\nEnglish two initial.\n",
  ],
  metadataTitle: "English Edition Revised",
  blurb: "English blurb.\n",
  cover: "english-cover-revised",
  editionGuidance: "English guidance revised.\n",
});
writeEdition({
  folder: "story/translations/french",
  editionId: frenchEditionId,
  name: "French Edition",
  target: "fr",
  chapters: ["## Chapitre Un\n\nFrench one revised.\n"],
  metadataTitle: "French Edition",
  cover: "french-cover-initial",
  editionGuidance: "French guidance initial.\n",
});
const reviseCommit = commit("revise original and both editions");

const englishManifestPath = path.join(
  library, englishFolder, ".iriebook", "translation", "edition.json");
const validEnglishManifest = readFileSync(englishManifestPath, "utf8");
write(`${englishFolder}/.iriebook/translation/edition.json`, "{ not valid json\n");
const corruptCommit = commit("corrupt edition manifest");
write(`${englishFolder}/.iriebook/translation/edition.json`, validEnglishManifest);
const restoreCommit = commit("restore edition manifest");

git(["commit", "--allow-empty", "-m", "empty change note"]);
const emptyCommit = git(["rev-parse", "HEAD"]);

write("added/book.md", "# Added Book\n\nFresh addition.\n");
write("added/metadata.yaml", "title: Added Book\nauthor: E2E Author\nlanguage: ro\n");
const addedCommit = commit("add new book");
remove("added");
const deletedCommit = commit("delete added book");

assert.ok(rootCommit && reviseCommit && corruptCommit && restoreCommit && emptyCommit
  && addedCommit && deletedCommit);

async function bootSession(driverPort, sessionName) {
  const sessionEnv = {
    ...process.env,
    XDG_CONFIG_HOME: path.join(scratch, `config-${sessionName}`),
    XDG_DATA_HOME: path.join(scratch, `data-${sessionName}`),
    IRIEBOOK_WORKSPACE: library,
  };
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(driverPort), "--native-port", String(driverPort + 1)],
    { env: sessionEnv });
  await ready(`http://127.0.0.1:${driverPort}/status`, server);
  const driver = await new Builder().usingServer(`http://127.0.0.1:${driverPort}`)
    .withCapabilities({
      browserName: "wry",
      "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") },
    }).build();
  await driver.manage().setTimeouts({ implicit: 0 });
  await driver.wait(async () => {
    const paths = await driver.executeScript(
      "return [...document.querySelectorAll(\"li[data-testid='book-item']\")].map(li => li.getAttribute('data-book-path'));");
    return [sourceBookPath, englishBookPath, frenchBookPath].every(bookPath => paths.includes(bookPath));
  }, 30000, "expected source and edition rows did not load");
  return driver;
}

async function locate(driver, locator, timeout = 20000, message) {
  return driver.wait(until.elementLocated(locator), timeout, message ?? `Element not found: ${locator}`);
}

async function press(driver, locator, timeout = 15000, message) {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      for (const element of await driver.findElements(locator)) {
        try {
          await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
          if (!(await element.isDisplayed()) || !(await element.isEnabled())) continue;
          await element.click();
          return element;
        } catch (error) {
          if (["StaleElementReferenceError", "ElementNotInteractableError",
            "ElementClickInterceptedError"].includes(error.name)) continue;
          throw error;
        }
      }
    } catch (error) {
      lastError = error;
      if (!["StaleElementReferenceError", "NoSuchElementError"].includes(error.name)) throw error;
    }
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw lastError ?? new Error(message ?? `could not press ${locator}`);
}

async function openRevision(driver, message) {
  const item = await locate(
    driver,
    By.xpath(`//*[@data-testid='revision-item'][contains(normalize-space(.), '${message}')]`),
    20000,
    `revision item missing: ${message}`,
  );
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", item);
  await new Promise(resolve => setTimeout(resolve, 200));
  await driver.actions({ async: true }).doubleClick(item).perform();
}

async function diffTabTitles(driver) {
  return driver.executeScript(
    "return [...document.querySelectorAll(\"[role='tab'][title]\")].map(tab => tab.getAttribute('title'));");
}

async function waitForDiffTabs(driver, expected, timeout = 30000) {
  const deadline = Date.now() + timeout;
  let seen;
  while (Date.now() < deadline) {
    seen = await diffTabTitles(driver);
    if (JSON.stringify(seen) === JSON.stringify(expected)) return seen;
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw new Error(`diff tabs expected ${JSON.stringify(expected)}, saw ${JSON.stringify(seen)}`);
}

async function closeDiffTabs(driver) {
  const deadline = Date.now() + 10000;
  while (Date.now() < deadline) {
    const count = await driver.executeScript(
      "return document.querySelectorAll(\"[role='tab'][title]\").length;");
    if (count === 0) return;
    await driver.executeScript(`
      const tab = document.querySelector("[role='tab'][title]");
      const close = tab?.querySelector("button");
      if (close) close.click();
    `);
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw new Error("diff tabs did not close");
}

async function activateDiffTab(driver, title) {
  const selector = `[role='tab'][title="${title.replace(/"/g, '\\"')}"]`;
  const tab = await locate(driver, By.css(selector), 15000, `diff tab missing: ${title}`);
  const rect = await driver.executeScript(`
    const r = arguments[0].getBoundingClientRect();
    return { x: r.x, y: r.y, width: r.width, height: r.height };
  `, tab);
  await driver.actions({ async: true })
    .move({ x: Math.round(rect.x + Math.min(18, rect.width / 2)), y: Math.round(rect.y + rect.height / 2) })
    .click()
    .perform();
  try {
    await driver.wait(async () => driver.executeScript(`
      const tab = document.querySelector(arguments[0]);
      return tab?.getAttribute("aria-selected") === "true";
    `, selector), 5000, `diff tab did not become active: ${title}`);
  } catch {
    const fallback = await locate(driver, By.css(selector), 5000);
    await driver.executeScript(`
      arguments[0].dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
      arguments[0].click();
    `, fallback);
    await driver.wait(async () => driver.executeScript(`
      const tab = document.querySelector(arguments[0]);
      return tab?.getAttribute("aria-selected") === "true";
    `, selector), 5000, `diff tab did not become active: ${title}`);
  }
}

async function waitForDiffView(driver, title, timeout = 15000) {
  const deadline = Date.now() + timeout;
  let view = null;
  while (Date.now() < deadline) {
    view = await driver.executeScript(`
      const views = [...document.querySelectorAll("[data-testid='diff-view']")]
        .filter(element => element.offsetParent !== null);
      const view = views[0];
      if (!view) return null;
      const collect = selector => [...view.querySelectorAll(selector)]
        .map(element => element.textContent || "").join("\\n");
      return {
        title: (view.querySelector("h3")?.textContent || "").trim(),
        headers: [...view.querySelectorAll("h4")].map(element => (element.textContent || "").trim()),
        left: collect("[data-testid='diff-left']"),
        right: collect("[data-testid='diff-right']"),
      };
    `);
    if (view && view.title === title) return view;
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw new Error(`visible diff view did not become ${JSON.stringify(title)}; saw ${JSON.stringify(view)}`);
}

async function visibleFeedback(driver) {
  return driver.executeScript(`
    return [...document.querySelectorAll("[role='alert'], [role='status']")]
      .filter(element => element.offsetParent !== null)
      .map(element => ({
        role: element.getAttribute("role"),
        text: (element.textContent || "").trim(),
      }));
  `);
}

async function waitForFeedback(driver, role, contains, timeout = 20000) {
  const deadline = Date.now() + timeout;
  let feedback = [];
  while (Date.now() < deadline) {
    feedback = await visibleFeedback(driver);
    const match = feedback.find(item => item.role === role && item.text.includes(contains));
    if (match) return match;
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw new Error(`visible ${role} containing ${JSON.stringify(contains)} not found; saw ${JSON.stringify(feedback)}`);
}

async function visibleToasts(driver) {
  return driver.executeScript(`
    return [...document.querySelectorAll("li[data-sonner-toast]")]
      .filter(element => {
        const rect = element.getBoundingClientRect();
        return rect.width > 0 && rect.height > 0;
      })
      .map(element => ({
        type: element.getAttribute("data-type"),
        text: (element.innerText || element.textContent || "").trim(),
      }));
  `);
}

async function waitForToast(driver, contains, timeout = 15000) {
  const deadline = Date.now() + timeout;
  let toasts = [];
  while (Date.now() < deadline) {
    toasts = await visibleToasts(driver);
    const match = toasts.find(toast => toast.text.includes(contains));
    if (match) return match;
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw new Error(`visible toast containing ${JSON.stringify(contains)} not found; saw ${JSON.stringify(toasts)}`);
}

async function pencilState(driver, bookPath) {
  return driver.executeScript(`
    const row = [...document.querySelectorAll("li[data-testid='book-item']")]
      .find(li => li.getAttribute("data-book-path") === arguments[0]);
    const pencil = row?.querySelector("button[aria-label='View local changes']") ?? null;
    return { row: Boolean(row), present: Boolean(pencil), disabled: pencil ? pencil.disabled : null };
  `, bookPath);
}

function expectIncludes(haystack, needles, label) {
  for (const needle of needles) {
    assert.ok(haystack.includes(needle),
      `${label}: expected ${JSON.stringify(needle)} in visible diff text\\n---\\n${haystack}`);
  }
}

function expectExcludes(haystack, needles, label) {
  for (const needle of needles) {
    assert.ok(!haystack.includes(needle),
      `${label}: did not expect ${JSON.stringify(needle)} in visible diff text\\n---\\n${haystack}`);
  }
}

let driver = null;
let stage = "init";
try {
  for (const candidate of [
    vitePort,
    ...Array.from({ length: 10 }, (_, index) => basePort + index),
  ]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }

  stage = "build";
  await buildTauriBinary(path.join(ui, "src-tauri", "Cargo.toml"));
  vite = start(process.execPath,
    [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1",
      "--port", String(vitePort), "--strictPort"],
    { cwd: ui });
  await ready(viteUrl, vite);

  stage = "revision-root";
  driver = await bootSession(basePort, "changes-a");
  await switchTab(driver, "Changes");
  await driver.wait(async () => (await driver.findElements(By.css("[data-testid='revision-item']"))).length >= 7,
    15000, "commit history did not load");

  await openRevision(driver, "root initial library");
  await waitForDiffTabs(driver, ["English Edition", "French Edition", "story.md"]);
  await activateDiffTab(driver, "English Edition");
  const rootEnglish = await waitForDiffView(driver, "English Edition");
  expectIncludes(rootEnglish.right, [
    "title: English Edition",
    "English one initial.",
    "English two initial.",
    "Shared guidance initial.",
    "English guidance initial.",
    "cover.jpg added",
  ], "root English virtual book");
  expectExcludes(rootEnglish.left, ["English one initial."], "root English left side");
  expectExcludes(rootEnglish.right, [".iriebook/translation", "snapshots/"],
    "root English virtual book storage paths");

  await activateDiffTab(driver, "French Edition");
  const rootFrench = await waitForDiffView(driver, "French Edition");
  expectIncludes(rootFrench.right, [
    "title: French Edition",
    "French one initial.",
    "Shared guidance initial.",
    "French guidance initial.",
  ], "root French virtual book");

  await activateDiffTab(driver, "story.md");
  const rootStory = await waitForDiffView(driver, "story.md");
  expectIncludes(rootStory.right, [
    "title: Original Story",
    "accent: red",
    "Original blurb.",
    "Copyright original.",
    "images: []",
    "\"style\":\"default\"",
    "Original prose line one.",
    "Shared guidance initial.",
    "cover.jpg added",
  ], "root original virtual book");
  expectExcludes(rootStory.left, ["Original prose line one."], "root original left side");
  await closeDiffTabs(driver);
  console.log("ROOT ok: one virtual book per edition/book folds metadata, companions, manuscript, guidance and added asset notes");

  stage = "revision-fold";
  await openRevision(driver, "revise original and both editions");
  await waitForDiffTabs(driver, ["English Edition", "French Edition", "story.md"]);
  await activateDiffTab(driver, "English Edition");
  const english = await waitForDiffView(driver, "English Edition");
  expectIncludes(english.left, ["title: English Edition", "English one initial."], "revised English left");
  expectIncludes(english.right, [
    "title: English Edition Revised",
    "English one revised.",
    "English guidance revised.",
    "Shared guidance revised.",
    "cover.jpg changed",
  ], "revised English right");
  expectExcludes(english.right, [".iriebook", "snapshots/"], "revised English virtual book");

  await activateDiffTab(driver, "French Edition");
  const french = await waitForDiffView(driver, "French Edition");
  expectIncludes(french.left, ["French one initial."], "revised French left");
  expectIncludes(french.right, ["French one revised.", "Shared guidance revised."], "revised French right");

  await activateDiffTab(driver, "story.md");
  const story = await waitForDiffView(driver, "story.md");
  expectIncludes(story.left, ["title: Original Story", "Original prose line one."], "revised original left");
  expectIncludes(story.right, [
    "title: Original Story Revised",
    "Original prose revised.",
    "Shared guidance revised.",
    "cover.jpg changed",
  ], "revised original right");
  await closeDiffTabs(driver);
  console.log("FOLD ok: metadata, chapter snapshots, shared/edition guidance and changed assets aggregate into one tab per edition/book");

  stage = "revision-error";
  await openRevision(driver, "corrupt edition manifest");
  const revisionAlert = await waitForFeedback(driver, "alert", "Failed to load changes");
  assert.match(revisionAlert.text, /Failed to load changes:/);
  assert.match(revisionAlert.text, /edition manifest/);
  assert.deepEqual(await diffTabTitles(driver), [], "failed revision must not open diff tabs");
  console.log(`ERROR ok: revision failure surfaced inline: ${revisionAlert.text}`);

  stage = "revision-empty";
  await openRevision(driver, "empty change note");
  const emptyStatus = await waitForFeedback(driver, "status", "No manuscript changes in this commit");
  assert.match(emptyStatus.text, /No manuscript changes in this commit/);
  assert.deepEqual(await diffTabTitles(driver), [], "empty revision must not open diff tabs");
  const alertsAfterEmpty = (await visibleFeedback(driver)).filter(item => item.role === "alert");
  assert.deepEqual(alertsAfterEmpty, [], "empty feedback must clear the previous error alert");
  console.log("EMPTY ok: revision with no displayed changes showed inline empty feedback and opened no tabs");

  stage = "revision-added";
  await openRevision(driver, "add new book");
  await waitForDiffTabs(driver, ["book.md"]);
  await activateDiffTab(driver, "book.md");
  const added = await waitForDiffView(driver, "book.md");
  expectIncludes(added.right, ["# Added Book", "Fresh addition.", "title: Added Book"], "added book right");
  expectExcludes(added.left, ["Fresh addition."], "added book left");
  await closeDiffTabs(driver);
  console.log("ADDED ok: added book revision compared the absent side as empty and folded metadata");

  stage = "revision-deleted";
  await openRevision(driver, "delete added book");
  await waitForDiffTabs(driver, ["book.md"]);
  await activateDiffTab(driver, "book.md");
  const deleted = await waitForDiffView(driver, "book.md");
  expectIncludes(deleted.left, ["# Added Book", "Fresh addition.", "title: Added Book"], "deleted book left");
  expectExcludes(deleted.right, ["Fresh addition."], "deleted book right");
  await closeDiffTabs(driver);
  console.log("DELETED ok: deleted book revision compared the absent side as empty and kept metadata visible");

  await driver.quit();
  driver = null;

  stage = "local-snapshot-only";
  updateLocalSnapshotOnly(englishFolder, "## Chapter One\n\nEnglish one local snapshot edit.\n");
  driver = await bootSession(basePort + 2, "changes-b");
  const sourceBeforeSnapshot = await pencilState(driver, sourceBookPath);
  const frenchBeforeSnapshot = await pencilState(driver, frenchBookPath);
  const englishSnapshotPencil = await pencilState(driver, englishBookPath);
  assert.deepEqual(sourceBeforeSnapshot, { row: true, present: false, disabled: null },
    "snapshot-only edition change must not light the source book");
  assert.deepEqual(frenchBeforeSnapshot, { row: true, present: false, disabled: null },
    "snapshot-only edition change must not light another edition");
  assert.deepEqual(englishSnapshotPencil, { row: true, present: true, disabled: false },
    "snapshot-only edition change must show an enabled edition pencil");

  await press(driver, By.css(`li[data-book-path='${englishBookPath}'] button[aria-label='View local changes']`));
  await waitForDiffTabs(driver, ["English Edition (Local)"]);
  const localTitles = await diffTabTitles(driver);
  assert.ok(localTitles.every(title => !title.includes("snapshot") && !title.includes(".iriebook")),
    `snapshot/internal paths must never be tabs: ${JSON.stringify(localTitles)}`);
  await activateDiffTab(driver, "English Edition (Local)");
  const localSnapshot = await waitForDiffView(driver, "English Edition (Local)");
  assert.deepEqual(localSnapshot.headers, ["HEAD", "Working Directory"]);
  expectIncludes(localSnapshot.left, ["English one revised."], "local snapshot left");
  expectIncludes(localSnapshot.right, [
    "English one local snapshot edit.",
    "English two initial.",
  ], "local snapshot right");
  expectExcludes(localSnapshot.right, [".iriebook", "snapshots/"], "local snapshot virtual book");
  await closeDiffTabs(driver);
  console.log("LOCAL SNAPSHOT ok: snapshot/state-only change lit only the edition pencil and opened one virtual local tab");

  await driver.quit();
  driver = null;

  stage = "local-aggregate";
  write("story/metadata.yaml", "title: Original Story Local\nauthor: E2E Author\nlanguage: ro\n");
  write("story/cover.jpg", Buffer.from("original-cover-local"));
  write(`${englishFolder}/metadata.yaml`, "title: English Edition Local\nauthor: E2E Author\nlanguage: ro\n");
  write(`${englishFolder}/cover.jpg`, Buffer.from("english-cover-local"));
  driver = await bootSession(basePort + 4, "changes-c");
  const sourceLocalPencil = await pencilState(driver, sourceBookPath);
  const frenchLocalPencil = await pencilState(driver, frenchBookPath);
  const englishLocalPencil = await pencilState(driver, englishBookPath);
  assert.deepEqual(sourceLocalPencil, { row: true, present: true, disabled: false });
  assert.deepEqual(frenchLocalPencil, { row: true, present: false, disabled: null });
  assert.deepEqual(englishLocalPencil, { row: true, present: true, disabled: false });

  await press(driver, By.css(`li[data-book-path='${englishBookPath}'] button[aria-label='View local changes']`));
  await waitForDiffTabs(driver, ["English Edition (Local)", "story.md (Local)"]);
  await activateDiffTab(driver, "English Edition (Local)");
  const localEnglish = await waitForDiffView(driver, "English Edition (Local)");
  expectIncludes(localEnglish.right, [
    "title: English Edition Local",
    "English one local snapshot edit.",
    "cover.jpg changed",
  ], "local English aggregate");
  expectIncludes(localEnglish.left, [
    "title: English Edition Revised",
    "English one revised.",
  ], "local English aggregate left");
  expectExcludes(localEnglish.right, [".iriebook", "snapshots/"], "local English aggregate");

  await activateDiffTab(driver, "story.md (Local)");
  const localStory = await waitForDiffView(driver, "story.md (Local)");
  expectIncludes(localStory.right, [
    "title: Original Story Local",
    "Original prose revised.",
    "cover.jpg changed",
  ], "local original aggregate");
  expectIncludes(localStory.left, ["title: Original Story Revised"], "local original aggregate left");
  expectExcludes(localStory.left, ["cover.jpg changed"], "local original aggregate left assets");
  await closeDiffTabs(driver);
  console.log("LOCAL AGG ok: local metadata, snapshot text and asset notes aggregated into one tab per affected edition/book");

  await driver.quit();
  driver = null;

  stage = "local-empty";
  git(["reset", "--hard", "HEAD"]);
  git(["clean", "-fd"]);
  const manifestFile = path.join(library, englishFolder, ".iriebook", "translation", "edition.json");
  writeFileSync(manifestFile, readFileSync(manifestFile, "utf8") + "\n");
  driver = await bootSession(basePort + 6, "changes-d");
  const emptyPencil = await pencilState(driver, englishBookPath);
  assert.deepEqual(emptyPencil, { row: true, present: true, disabled: false });
  await press(driver, By.css(`li[data-book-path='${englishBookPath}'] button[aria-label='View local changes']`));
  const emptyToast = await waitForToast(driver, "No changes to display");
  assert.deepEqual(await diffTabTitles(driver), [], "empty local diff must not open tabs");
  console.log(`LOCAL EMPTY ok: internal-only change surfaced toast ${JSON.stringify(emptyToast.text)} and opened no tabs`);

  await driver.quit();
  driver = null;

  stage = "local-error";
  git(["reset", "--hard", "HEAD"]);
  git(["clean", "-fd"]);
  write(`${englishFolder}/.iriebook/translation/chapters.json`, "{ invalid editorial state\n");
  driver = await bootSession(basePort + 8, "changes-e");
  const errorPencil = await pencilState(driver, englishBookPath);
  assert.deepEqual(errorPencil, { row: true, present: true, disabled: false });
  await press(driver, By.css(`li[data-book-path='${englishBookPath}'] button[aria-label='View local changes']`));
  const errorToast = await waitForToast(driver, "Failed to load local changes");
  assert.match(errorToast.text, /chapters\.json/);
  assert.deepEqual(await diffTabTitles(driver), [], "failed local diff must not open tabs");
  console.log(`LOCAL ERROR ok: local failure surfaced error toast ${JSON.stringify(errorToast.text)} and opened no tabs`);

  console.log(`PASS: native virtual-book changes journey; fixtures retained at ${scratch}`);
  stage = "done";
} catch (error) {
  console.error(`[STAGE] native virtual-book changes journey failed during: ${stage}`);
  throw error;
} finally {
  if (driver) { try { await driver.quit(); } catch { /* gone */ } }
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
  if (vite) { try { vite.kill("SIGTERM"); } catch { /* gone */ } }
}
