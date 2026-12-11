#!/usr/bin/env node
// Native acceptance for honest build results (0729a67).
//
// The problem: a Google Docs sync whose manuscript downloads but whose ebook
// build is refused by a quote must not read as "Sync failed". The result dialog
// has to show the successful download, the missing ebook, and every refused
// mark with a highlighted excerpt and a manuscript line. Local publish must show
// the same honest result.
//
// This journey drives the real Tauri app, the real publication pipeline, and a
// fake Google Docs/OAuth pair, then reads the result dialog and the exported
// manuscript/epub. It covers:
//
//   local blocked     one unmatched double quote -> Build blocked, no download
//                     step, one finding, no ebook; then fix it -> no dialog
//   local multi       two marks on different lines under a leading H1 -> both
//                     findings in manuscript order with the file's line numbers
//   single sync       download succeeds, build is blocked -> dialog shows
//                     "Manuscript downloaded" AND "No new ebook generated"
//   add from Docs     the book is still added and its blocked report opens
//   batch sync        one built, two blocked builds, one download failure; the
//                     final counts separate them, both blocked reports queue,
//                     and the failure is a download error, not a build error
//   cover             the ebook front preview stays barcode-free
//
// No production code is modified. The only environment substitutions are the
// isolated workspace/XDG dirs, the fake Google servers, and the real
// pandoc/calibre/designcraft binaries.

import assert from "node:assert/strict";
import {
  copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync,
  statSync, writeFileSync,
} from "node:fs";
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { homedir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { startFakeOAuthServer, stopFakeOAuthServer } from "./fake-oauth-server.js";
import { startFakeGoogleDocsApi, stopFakeGoogleDocsApi } from "./fake-google-docs-api.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const workspaceRoot = path.resolve(ui, "..");
const starter = path.join(workspaceRoot, "iriebook/resources/cover-starter.designcraft");
const coverFixture = path.join(ui, "scripts/fixtures/cover-preview.jpg");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
const port = Number(process.env.BUILD_RESULTS_DRIVER_PORT || 9691);
const vitePort = 1420;
const oauthPort = 8787;
const docsPort = 8788;
const DESIGN_NAME = "IrieBook Starter";

for (const [label, file] of [
  ["WebKitWebDriver", nativeDriver],
  ["bundled starter", starter],
  ["cover fixture", coverFixture],
]) {
  assert(existsSync(file), `${label} is missing: ${file}`);
}
for (const [tool, args] of [
  ["zbarimg", ["--version"]],
  ["python3", ["-c", "import PIL, numpy"]],
]) {
  const probe = spawnSync(tool, args, { encoding: "utf8" });
  assert(probe.error === undefined, `Native acceptance requires ${tool}`);
}

const temp = mkdtempSync("/tmp/opencode/build-results-");
const library = path.join(temp, "library");
const fontDir = path.join(homedir(), ".local/share/fonts");
assert(existsSync(fontDir),
  `Starter fonts are required at ${fontDir} (see scripts/install-arch-deps.sh)`);

const env = {
  ...process.env,
  IRIEBOOK_WORKSPACE: library,
  GOOGLE_OAUTH_AUTH_URL: `http://127.0.0.1:${oauthPort}/o/oauth2/v2/auth`,
  GOOGLE_OAUTH_TOKEN_URL: `http://127.0.0.1:${oauthPort}/token`,
  GOOGLE_DOCS_API_URL: `http://127.0.0.1:${docsPort}/drive/v3`,
  GOOGLE_CLIENT_ID: "fake_client_id_for_testing",
  GOOGLE_CLIENT_SECRET: "fake_client_secret_for_testing",
};

function sha256(file) {
  return createHash("sha256").update(readFileSync(file)).digest("hex");
}

// ---- Fixtures --------------------------------------------------------------

const LOCAL_BLOCKED = [
  "# The Broken Lantern",
  "",
  'The keeper said, "the lamp will burn until morning.',
  "",
  "The road was quiet after that.",
  "",
].join("\n");

const LOCAL_BLOCKED_FIXED = [
  "# The Broken Lantern",
  "",
  'The keeper said, "the lamp will burn until morning."',
  "",
  "The road was quiet after that.",
  "",
].join("\n");

const LOCAL_MULTI = [
  "# The Mapmaker Road",
  "",
  'He said, "the map is wrong.',
  "",
  'Later she wrote, "we will not reach the pass.',
  "",
].join("\n");

const LOCAL_NEUTRAL = [
  "# Awaiting Sync",
  "",
  "This local draft is replaced by the downloaded Google Doc.",
  "",
].join("\n");

const SYNC_BLOCKED = [
  "# Synced Blocked Manuscript",
  "",
  'The download succeeded, but this sentence opens a quote "and never closes it.',
  "",
  'A later balanced "quote" is fine.',
  "",
].join("\n");

const ADD_BLOCKED = [
  "# Imported Blocked Manuscript",
  "",
  'The import finished, but this quote "never closes.',
  "",
].join("\n");

const BATCH_BUILT = [
  "# Batch Built Manuscript",
  "",
  'This manuscript is balanced with "two" complete quotes.',
  "",
  "It should rebuild without a dialog.",
  "",
].join("\n");

const BATCH_BLOCKED_ONE = [
  "# Batch Blocked One",
  "",
  'One bad mark "appears here.',
  "",
].join("\n");

const BATCH_BLOCKED_TWO = [
  "# Batch Blocked Two",
  "",
  'Another bad mark "appears here too.',
  "",
].join("\n");

const GOOGLE_DOCS = [
  { id: "sync_blocked_doc", name: "Sync Blocked Manuscript", content: SYNC_BLOCKED },
  { id: "add_blocked_doc", name: "Imported Blocked Manuscript", content: ADD_BLOCKED },
  { id: "batch_built_doc", name: "Batch Built Manuscript", content: BATCH_BUILT },
  { id: "batch_blocked_one", name: "Batch Blocked One", content: BATCH_BLOCKED_ONE },
  { id: "batch_blocked_two", name: "Batch Blocked Two", content: BATCH_BLOCKED_TWO },
  {
    id: "batch_download_failed",
    name: "Batch Download Failure",
    exportStatus: 500,
    exportError: "Simulated Google Docs export failure",
  },
];

const BOOK_SPECS = {
  local_blocked: { title: "Local Blocked", content: LOCAL_BLOCKED, cover: true },
  local_multi: { title: "Local Multi", content: LOCAL_MULTI },
  sync_blocked: { title: "Sync Blocked", content: LOCAL_NEUTRAL, docId: "sync_blocked_doc" },
  batch_built: { title: "Batch Built", content: LOCAL_NEUTRAL, docId: "batch_built_doc" },
  batch_blocked_one: { title: "Batch Blocked One", content: LOCAL_NEUTRAL, docId: "batch_blocked_one" },
  batch_blocked_two: { title: "Batch Blocked Two", content: LOCAL_NEUTRAL, docId: "batch_blocked_two" },
  batch_download_failed: { title: "Batch Download Failure", content: LOCAL_NEUTRAL, docId: "batch_download_failed" },
};

function setup(trim, bleed) {
  return {
    binding: "perfect_bound",
    printer: "Synthetic printer",
    interior_paper: "Cream 80",
    cover_stock: "Matte 300",
    cover_finish: "Matte",
    trim_mm: { width: trim[0], height: trim[1] },
    bleed_mm: { top: bleed, right: bleed, bottom: bleed, left: bleed },
    fold_safety_mm: 2.5,
    minimum_spine_lettering_mm: 6.35,
    spine: { kind: "given", width_mm: 19.05 },
  };
}

function seedBook(key, spec) {
  const dir = path.join(library, key);
  const manuscript = path.join(dir, `${key}.md`);
  mkdirSync(dir, { recursive: true });
  writeFileSync(manuscript, spec.content);
  writeFileSync(path.join(dir, "metadata.yaml"),
    `title: ${spec.title}\nauthor: Acceptance Author\nlanguage: en\n`);
  // embed_cover defaults on, so a book that is expected to build needs a cover.
  copyFileSync(coverFixture, path.join(dir, "cover.jpg"));

  if (spec.docId) {
    writeFileSync(path.join(dir, "google-docs-sync.yaml"),
      `---\ngoogle-doc-id: ${spec.docId}\nsync-status: synced\n---\n`);
  }

  const coverDir = path.join(dir, ".iriebook", "covers");
  if (spec.cover) {
    mkdirSync(coverDir, { recursive: true });
    const config = {
      format: "iriebook-designcraft-cover",
      version: 2,
      design: { name: DESIGN_NAME, sha256: sha256(starter) },
      print_setup: setup([152.4, 228.6], 3.175),
      interior_page_count: null,
      last_export: null,
      pdf_profiles: {
        draft_2_digital: {
          print_setup: setup([139.7, 215.9], 3.175),
          interior_page_count: null,
          last_export: null,
        },
        bookbite: {
          print_setup: setup([148.0, 210.0], 3.0),
          interior_page_count: null,
          last_export: null,
        },
      },
    };
    writeFileSync(path.join(coverDir, "config.json"), JSON.stringify(config, null, 2));
  }

  return {
    ...spec,
    key,
    book: dir,
    manuscript,
    coverDir,
    previewPng: path.join(coverDir, "previews", "front.png"),
  };
}

function seedLibrary() {
  mkdirSync(library, { recursive: true });
  const designs = path.join(library, "designs");
  mkdirSync(designs, { recursive: true });
  copyFileSync(starter, path.join(designs, `${DESIGN_NAME}.designcraft`));
  return Object.fromEntries(
    Object.entries(BOOK_SPECS).map(([key, spec]) => [key, seedBook(key, spec)]),
  );
}

function ebooksIn(dir) {
  const found = [];
  if (!existsSync(dir)) return found;
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) found.push(...ebooksIn(full));
    else if (entry.name.toLowerCase().endsWith(".epub")) found.push(full);
  }
  return found;
}

// ---- Process / driver helpers ---------------------------------------------

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "inherit", env, ...options });
  child.on("error", error => console.error(`[build-results] ${binary}: ${error.message}`));
  owned.push(child);
  return child;
}

async function ready(url, child) {
  for (let attempt = 0; attempt < 200; attempt++) {
    if (child.exitCode !== null) throw new Error(`Test process exited: ${child.exitCode}`);
    try {
      if ((await fetch(url)).ok) return;
    } catch {
      // Still starting.
    }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw new Error(`Test service did not start: ${url}`);
}

const byTestId = id => `[data-testid='${id}']`;
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

async function clickControl(driver, locator, label, timeout = 20000) {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      const element = await driver.findElement(locator);
      await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
      if (!(await element.isDisplayed())) {
        throw Object.assign(new Error("not visible"), { name: "ElementNotInteractableError" });
      }
      await element.click();
      return element;
    } catch (error) {
      lastError = error;
      if (!["StaleElementReferenceError", "NoSuchElementError", "ElementNotInteractableError",
        "ElementClickInterceptedError"].includes(error.name)) throw error;
      await sleep(150);
    }
  }
  throw lastError ?? new Error(`control missing: ${label}`);
}
const press = (driver, id, timeout = 20000) =>
  clickControl(driver, By.css(byTestId(id)), id, timeout);

async function waitFor(driver, predicate, timeout, message) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    if (await predicate()) return;
    await sleep(250);
  }
  throw new Error(message);
}

async function bodyText(driver) {
  return driver.executeScript("return document.body.innerText");
}

async function waitForBodyText(driver, needle, timeout = 20000) {
  const deadline = Date.now() + timeout;
  let text = "";
  while (Date.now() < deadline) {
    text = await bodyText(driver);
    if (text.includes(needle)) return;
    await sleep(250);
  }
  throw new Error(`body text never contained ${JSON.stringify(needle)}; saw: ${text.slice(-2000)}`);
}

async function viewBook(driver, book) {
  const row = await driver.wait(until.elementLocated(
    By.css(`li[data-book-path='${book.manuscript}']`)), 20000, `${book.key}: book row missing`);
  await clickControl(driver, By.xpath(
    `//li[@data-book-path='${book.manuscript}']//div[contains(@class,'cursor-pointer')]`),
    `${book.key} title`);
  return row;
}

async function generateEbook(driver) {
  const button = await driver.findElement(By.css(byTestId("generate-ebook")));
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", button);
  await button.click();
}

async function waitForProcessingIdle(driver, timeout = 120000) {
  await waitFor(driver, async () => {
    const buttons = await driver.findElements(By.css(byTestId("generate-ebook")));
    return buttons.length > 0 && await buttons[0].isEnabled();
  }, timeout, "the build did not finish");
}

async function openPublicationSettings(driver) {
  await press(driver, "publication-settings-open");
  await driver.wait(until.elementLocated(By.css(byTestId("publication-settings"))), 10000,
    "the publication settings dialog did not open");
}

async function closePublicationSettings(driver) {
  await clickControl(driver, By.xpath(
    "//button[.//span[normalize-space(.)='Close']]"), "publication settings close");
  await driver.wait(async () =>
    (await driver.findElements(By.css(byTestId("publication-settings")))).length === 0,
  10000, "the publication settings dialog did not close");
}

async function dialogCount(driver) {
  return (await driver.findElements(By.css(byTestId("build-report-dialog")))).length;
}

async function waitForBuildReport(driver, timeout = 120000) {
  await driver.wait(until.elementLocated(By.css(byTestId("build-report-dialog"))), timeout,
    "the build report dialog did not appear");
}

async function dialogText(driver) {
  const dialog = await driver.findElement(By.css(byTestId("build-report-dialog")));
  return dialog.getText();
}

async function findings(driver) {
  const rows = await driver.findElements(By.css(byTestId("build-finding")));
  const out = [];
  for (const row of rows) {
    const text = await row.getText();
    const markElements = await row.findElements(By.css(byTestId("build-finding-mark")));
    const mark = markElements.length > 0 ? await markElements[0].getText() : "";
    const match = text.match(/Manuscript line\s+(\d+)/);
    out.push({ line: match ? Number(match[1]) : null, mark, text });
  }
  return out;
}

async function closeBuildReport(driver) {
  await press(driver, "build-report-close");
  await waitFor(driver, async () => (await dialogCount(driver)) === 0, 15000,
    "the build report dialog did not close");
}

async function assertBlockedDialog(driver, label, { downloaded }) {
  const text = await dialogText(driver);
  assert.match(text, /Build blocked/, `${label}: title should say Build blocked`);
  assert.match(text, /No new ebook generated/, `${label}: status should say no new ebook generated`);
  assert.match(text, /Unmatched opening double quotation mark/,
    `${label}: finding label should name the refused opening mark`);

  const downloadedElements = await driver.findElements(By.css(byTestId("build-report-downloaded")));
  if (downloaded) {
    assert.equal(downloadedElements.length, 1, `${label}: the downloaded step must be shown`);
    assert.match(await downloadedElements[0].getText(),
      /Manuscript downloaded from Google Docs/,
      `${label}: the downloaded step must be confirmed`);
  } else {
    assert.equal(downloadedElements.length, 0,
      `${label}: a local build must not claim a Google Docs download`);
  }

  const list = await findings(driver);
  assert(list.length > 0, `${label}: the dialog must list at least one finding`);
  return { text, findings: list };
}

// ---- Main -----------------------------------------------------------------

let driver;
let oauthServer;
let docsServer;
try {
  const books = seedLibrary();

  for (const [label, url] of [
    ["Vite", `http://127.0.0.1:${vitePort}`],
    ["tauri-driver", `http://127.0.0.1:${port}/status`],
    ["fake OAuth", `http://127.0.0.1:${oauthPort}/token`],
    ["fake Docs", `http://127.0.0.1:${docsPort}/drive/v3/files`],
  ]) {
    let busy = false;
    try {
      await fetch(url);
      busy = true;
    } catch {
      // Free.
    }
    assert(!busy, `${label} already in use, refusing to disturb it: ${url}`);
  }

  oauthServer = await startFakeOAuthServer();
  docsServer = await startFakeGoogleDocsApi({ port: docsPort, docs: GOOGLE_DOCS });
  console.log(`[EVIDENCE] fake Google servers ready on ${oauthPort}/${docsPort}`);

  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  const targetDir = process.env.CARGO_TARGET_DIR
    ? path.resolve(process.env.CARGO_TARGET_DIR)
    : path.join(workspaceRoot, "target");
  const binaryPath = path.join(targetDir, "debug", "iriebook-tauri-ui");

  const vite = start(process.execPath, [
    path.join(ui, "node_modules/vite/bin/vite.js"),
    "--host", "127.0.0.1", "--port", String(vitePort), "--strictPort",
  ], { cwd: ui });
  await ready(`http://127.0.0.1:${vitePort}`, vite);

  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver", [
    "--native-driver", nativeDriver,
    "--port", String(port),
    "--native-port", String(port + 1),
  ]);
  await ready(`http://127.0.0.1:${port}/status`, server);

  driver = await new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({
      browserName: "wry",
      "tauri:options": { application: binaryPath },
    })
    .build();
  await driver.manage().window().maximize();
  await driver.wait(async () => (await driver.findElements(
    By.css("li[data-testid='book-item']"))).length === Object.keys(BOOK_SPECS).length, 30_000,
  "the seeded books did not load");

  // Only EPUB: the journey is about the result surface, not format coverage.
  await openPublicationSettings(driver);
  for (const id of ["publish-pdf", "publish-azw3"]) {
    const input = await driver.findElement(By.id(id));
    if (await driver.executeScript("return arguments[0].checked", input)) {
      await clickControl(driver, By.css(`label[for='${id}']`), id);
      await sleep(250);
    }
  }
  await closePublicationSettings(driver);
  console.log("[EVIDENCE] publication options set to EPUB only");

  // ---- 1. Local publish with one unmatched double quote -------------------
  console.log("[EVIDENCE] local publish with one unmatched double quote...");
  await viewBook(driver, books.local_blocked);
  await generateEbook(driver);
  await waitForBuildReport(driver);
  const localBlocked = await assertBlockedDialog(driver, "local_blocked", { downloaded: false });
  assert.equal(localBlocked.findings.length, 1,
    `local_blocked: expected one finding, saw ${localBlocked.findings.length}`);
  assert.equal(localBlocked.findings[0].line, 3,
    `local_blocked: finding should point at manuscript line 3, saw ${localBlocked.findings[0].line}`);
  assert.equal(localBlocked.findings[0].mark, '"',
    `local_blocked: the highlighted mark should be the double quote`);
  assert.match(localBlocked.findings[0].text, /the lamp will burn until morning/,
    "local_blocked: the finding should show the offending excerpt");
  assert.equal(ebooksIn(books.local_blocked.book).length, 0,
    "local_blocked: a refused build must not produce an ebook");
  console.log("[EVIDENCE] local_blocked: Build blocked, no download step, 1 finding on line 3, no ebook");
  await closeBuildReport(driver);
  await waitForProcessingIdle(driver);

  // Fix the quote and publish again: the success stays a log/toast success.
  writeFileSync(books.local_blocked.manuscript, LOCAL_BLOCKED_FIXED);
  await generateEbook(driver);
  await sleep(750);
  await waitForProcessingIdle(driver);
  await waitFor(driver, async () => ebooksIn(books.local_blocked.book).length > 0, 90000,
    "the fixed local build never produced an EPUB");
  assert.equal(await dialogCount(driver), 0,
    "a successful local build must not open the result dialog");
  console.log("[EVIDENCE] local success: no dialog, EPUB produced");

  // ---- 2. Two marks on different lines under an H1 ------------------------
  console.log("[EVIDENCE] local publish with two unmatched marks under an H1...");
  await viewBook(driver, books.local_multi);
  await generateEbook(driver);
  await waitForBuildReport(driver);
  const multi = await assertBlockedDialog(driver, "local_multi", { downloaded: false });
  assert.equal(multi.findings.length, 2,
    `local_multi: expected two findings, saw ${multi.findings.length}`);
  assert.deepEqual(multi.findings.map(finding => finding.line), [3, 5],
    "local_multi: findings must be in manuscript order with the H1 offset added back");
  assert.deepEqual(multi.findings.map(finding => finding.mark), ['"', '"'],
    "local_multi: both refused marks should be highlighted");
  const manuscriptLines = readFileSync(books.local_multi.manuscript, "utf8").split("\n");
  assert.match(manuscriptLines[2], /"/, "local_multi: line 3 of the file should hold the first mark");
  assert.match(manuscriptLines[4], /"/, "local_multi: line 5 of the file should hold the second mark");
  assert.notEqual(multi.findings[0].text, multi.findings[1].text,
    "local_multi: each finding should show its own excerpt");
  console.log("[EVIDENCE] local_multi: 2 findings in order on manuscript lines 3 and 5");
  await closeBuildReport(driver);
  await waitForProcessingIdle(driver);

  // ---- 3. Single Google Docs sync: downloaded + not built -----------------
  console.log("[EVIDENCE] single Google Docs sync with a blocked build...");
  await viewBook(driver, books.sync_blocked);
  const syncRow = await driver.findElement(By.css(`li[data-book-path='${books.sync_blocked.manuscript}']`));
  const syncButton = await syncRow.findElement(By.css("button[title*='sync']"));
  await driver.executeScript("arguments[0].click()", syncButton);
  await waitForBuildReport(driver, 120000);
  const single = await assertBlockedDialog(driver, "sync_blocked", { downloaded: true });
  const syncedLines = readFileSync(books.sync_blocked.manuscript, "utf8").split("\n");
  const syncedMarkLine = syncedLines.findIndex(line => line.includes('"and never closes it')) + 1;
  assert.equal(single.findings.length, 1,
    `sync_blocked: expected one finding, saw ${single.findings.length}`);
  assert.equal(single.findings[0].line, syncedMarkLine,
    `sync_blocked: finding line ${single.findings[0].line} must match the downloaded manuscript line ${syncedMarkLine}`);
  assert.equal(ebooksIn(books.sync_blocked.book).length, 0,
    "sync_blocked: a refused ebook build must not leave an ebook");
  console.log(`[EVIDENCE] sync_blocked: downloaded confirmed, no new ebook, finding on manuscript line ${syncedMarkLine}`);
  await closeBuildReport(driver);

  // ---- 4. Add from Google Docs with a blocked follow-up build ------------
  console.log("[EVIDENCE] add from Google Docs with a blocked follow-up build...");
  await clickControl(driver, By.xpath("//button[contains(normalize-space(.), 'Add book from')]"),
    "add book menu");
  await clickControl(driver, By.xpath(
    "//*[@role='menuitem' and contains(normalize-space(.), 'Google Docs')]"), "Google Docs menu item");
  await driver.wait(until.elementLocated(By.css(byTestId("google-doc-picker-dialog"))), 120000,
    "the Google Docs picker did not open");
  await clickControl(driver, By.css(byTestId("google-doc-select-button-add_blocked_doc")),
    "add blocked doc");
  await waitForBuildReport(driver, 120000);
  const added = await assertBlockedDialog(driver, "add_blocked", { downloaded: true });
  assert.equal(added.findings.length, 1,
    `add_blocked: expected one finding, saw ${added.findings.length}`);
  const addedFolder = path.join(library, "imported-blocked-manuscript");
  const addedBook = path.join(addedFolder, "imported-blocked-manuscript.md");
  assert(existsSync(addedBook),
    "add_blocked: the book must still be added even though its build was blocked");
  assert.match(readFileSync(addedBook, "utf8"), /The import finished/,
    "add_blocked: the downloaded manuscript should be on disk");
  assert.equal(ebooksIn(addedFolder).length, 0,
    "add_blocked: the blocked follow-up build must not produce an ebook");
  console.log("[EVIDENCE] add_blocked: book added, downloaded confirmed, no new ebook");
  await closeBuildReport(driver);

  // ---- 5. Batch sync: built + two blocked + one download failure ---------
  console.log("[EVIDENCE] batch sync with built, blocked and download-failed books...");
  await clickControl(driver, By.css("label[for='current-book-mode']"), "multi-select mode");
  const batchKeys = ["batch_built", "batch_blocked_one", "batch_blocked_two", "batch_download_failed"];
  for (const key of batchKeys) {
    const system = books[key];
    const row = await driver.wait(until.elementLocated(
      By.css(`li[data-book-path='${system.manuscript}']`)), 20000, `${key}: row missing in multi-select`);
    const checkbox = await row.findElement(By.css("input[type='checkbox']"));
    if (!(await driver.executeScript("return arguments[0].checked", checkbox))) {
      await driver.executeScript("arguments[0].click()", checkbox);
      await sleep(150);
    }
  }
  await press(driver, "sync-selected-button");
  await waitForBuildReport(driver, 150000);
  const earlyCounts = await bodyText(driver);
  // The batch clears the selection after rescanning, so the button being
  // disabled is not a completion signal. The all-done count toast is.
  await waitForBodyText(driver, "Downloaded 2 book(s), but the ebook was not rebuilt", 150000);
  const counts = `${earlyCounts}\n${await bodyText(driver)}`;
  assert.match(counts, /Successfully synced 1 books?/,
    `batch: built count should be 1; body: ${counts.slice(-1500)}`);
  assert.match(counts, /Downloaded 2 book\(s\), but the ebook was not rebuilt/,
    `batch: not-built count should be 2; body: ${counts.slice(-1500)}`);
  assert.match(counts, /Could not download 1 book\(s\) from Google Docs/,
    `batch: download-failed count should be 1; body: ${counts.slice(-1500)}`);

  const queued = [];
  queued.push(await assertBlockedDialog(driver, "batch first", { downloaded: true }));
  const firstText = await dialogText(driver);
  // Closing the current report immediately reveals the next queued one; wait
  // for the content to change rather than for the dialog to disappear.
  await press(driver, "build-report-close");
  await waitFor(driver, async () => {
    if ((await dialogCount(driver)) === 0) return false;
    return (await dialogText(driver)) !== firstText;
  }, 30000, "the second queued report did not appear");
  queued.push(await assertBlockedDialog(driver, "batch second", { downloaded: true }));
  const secondText = await dialogText(driver);
  await closeBuildReport(driver);
  await waitFor(driver, async () => (await dialogCount(driver)) === 0, 10000,
    "the batch report queue should drain after two blocked books");

  const blockedNames = [firstText, secondText].map(text => {
    const match = text.match(/(Batch Blocked One|Batch Blocked Two)/);
    return match ? match[1] : null;
  });
  assert.deepEqual(blockedNames.sort(),
    ["Batch Blocked One", "Batch Blocked Two"],
    `batch: both blocked reports must be reachable through the queue, saw ${JSON.stringify(blockedNames)}`);
  assert.equal(queued.length, 2, "batch: exactly two blocked reports should queue");
  assert(ebooksIn(books.batch_built.book).length > 0,
    "batch: the built book should have an EPUB");
  assert.equal(ebooksIn(books.batch_download_failed.book).length, 0,
    "batch: a download failure must not be treated as a built book");
  assert(ebooksIn(books.batch_blocked_one.book).length === 0
    && ebooksIn(books.batch_blocked_two.book).length === 0,
  "batch: blocked books must not have an EPUB");
  assert(counts.includes("Batch Download Failure"),
    "batch: the download-failed book should be named in the download error toast");
  console.log("[EVIDENCE] batch: 1 built, 2 blocked queued, 1 download failure, counts separate them");

  // ---- 6. Ebook front stays barcode-free ---------------------------------
  console.log("[EVIDENCE] previewing the ebook front after the build...");
  const row = await driver.wait(until.elementLocated(
    By.css(`li[data-book-path='${books.local_blocked.manuscript}']`)), 20000,
  "local_blocked row missing before cover preview");
  const title = await row.findElement(By.css("div.cursor-pointer"));
  await driver.executeScript("arguments[0].click()", title);
  await clickControl(driver, By.css(byTestId("cover-panel-open")), "cover panel open");
  await driver.wait(until.elementLocated(By.css(byTestId("cover-panel"))), 20000,
    "the cover panel did not open");
  const select = await driver.executeScript(`
    return [...document.querySelectorAll("[data-testid='cover-panel'] select")]
      .find(element => [...element.options].some(option => option.value === "draft_2_digital")) ?? null;
  `);
  assert(select, "cover output selector missing");
  await driver.executeScript(
    "arguments[0].value = ''; arguments[0].dispatchEvent(new Event('change', { bubbles: true }));",
    select);
  await sleep(300);
  await press(driver, "cover-ebook-preview");
  await waitFor(driver, async () =>
    existsSync(books.local_blocked.previewPng) && statSync(books.local_blocked.previewPng).size > 1000,
  60000, "the ebook front preview did not appear");
  const decoded = spawnSync("zbarimg", ["--quiet", "--raw", books.local_blocked.previewPng],
    { encoding: "utf8" });
  const barcodes = decoded.stdout.split(/\r?\n/).map(line => line.trim()).filter(Boolean);
  assert.deepEqual(barcodes, [], "the ebook front preview must not contain a barcode");
  console.log("[EVIDENCE] ebook front: preview rendered, no barcode");

  console.log(`[SUCCESS] build-results acceptance passed (workspace ${library})`);
} finally {
  try {
    await driver?.quit();
  } catch {
    // Session already closed.
  }
  for (const child of owned) {
    try {
      child.kill("SIGTERM");
    } catch {
      // Already gone.
    }
  }
  try {
    await stopFakeGoogleDocsApi(docsServer);
  } catch {
    // Already stopped.
  }
  try {
    await stopFakeOAuthServer(oauthServer);
  } catch {
    // Already stopped.
  }
}
