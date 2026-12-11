#!/usr/bin/env node
// Native acceptance for the global PDF profile (e0babbb).
//
// The PDF page profile used to live per book (config.json + a picker inside the
// book's PDF Profile tab). It is now one publication option, chosen in the top
// bar and carried by the session to every publication entry point.
//
// This journey drives the real Tauri app, the real publication pipeline, the
// real session file, and a fake Google Docs/OAuth pair. It covers:
//
//   fresh        no saved session -> top selector shows Draft2Digital
//   select       Draft2Digital -> Bookbite, persisted through the session
//   publish      a book whose config.json still says pdf.active_profile =
//                draft_2_digital publishes a Bookbite PDF (yard/bookbite),
//                148mm x 210mm, and the output list shows the profile PDF
//   tab          the book's PDF Profile tab shows the inherited Bookbite size,
//                keeps Edit profile.json, and offers no per-book choice
//   single sync  one Google Docs sync rebuilds a Bookbite PDF
//   batch sync   a two-book batch rebuilds both Bookbite PDFs
//   restart      relaunching from the saved session restores Bookbite
//   artwork      legacy profile artwork is byte-identical after publishing
//
// The cover-wrap profile ISBN is exercised by the existing
// e2e-cover-isbn-barcode.js journey, which is run alongside this one.
//
// No production code is modified. The only substitutions are an isolated
// workspace/HOME, a fake xdg-open for the OAuth page, the fake Google servers,
// and the real pandoc/poppler binaries.

import assert from "node:assert/strict";
import {
  copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync,
  writeFileSync,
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
const coverFixture = path.join(ui, "scripts/fixtures/cover-preview.jpg");
const oauthBrowser = path.join(ui, "scripts/fake-oauth-browser.js");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
const port = Number(process.env.PDF_PROFILE_DRIVER_PORT || 9692);
const vitePort = 1420;
const oauthPort = 8787;
const docsPort = 8788;

for (const [label, file] of [
  ["WebKitWebDriver", nativeDriver],
  ["cover fixture", coverFixture],
  ["fake OAuth browser", oauthBrowser],
]) {
  assert(existsSync(file), `${label} is missing: ${file}`);
}
for (const [tool, args] of [
  ["pdfinfo", ["-v"]],
  ["pandoc", ["--version"]],
]) {
  const probe = spawnSync(tool, args, { encoding: "utf8" });
  assert(probe.error === undefined, `Native acceptance requires ${tool}`);
}

const temp = mkdtempSync("/tmp/opencode/pdf-profile-global-");
const library = path.join(temp, "library");
const fakeHome = path.join(temp, "home");
const sessionPath = path.join(fakeHome, ".local/state/iriebook-ui/session.json");
mkdirSync(path.dirname(sessionPath), { recursive: true });

// designcraft and fontconfig look under HOME; keep the app isolated but let it
// see the installed font tree.
const realFonts = path.join(homedir(), ".local/share/fonts");
if (existsSync(realFonts)) {
  mkdirSync(path.join(fakeHome, ".local/share"), { recursive: true });
  spawnSync("ln", ["-s", realFonts, path.join(fakeHome, ".local/share/fonts")]);
}

// A fake xdg-open lets the app complete the OAuth loopback flow without a real
// desktop browser while HOME stays temporary (so the session file is isolated).
const binDir = path.join(temp, "bin");
mkdirSync(binDir, { recursive: true });
writeFileSync(path.join(binDir, "xdg-open"),
  `#!/bin/sh\nexec node "${oauthBrowser}" "$1"\n`, { mode: 0o755 });

const env = {
  ...process.env,
  HOME: fakeHome,
  PATH: `${binDir}:${process.env.PATH}`,
  IRIEBOOK_WORKSPACE: library,
  GOOGLE_OAUTH_AUTH_URL: `http://127.0.0.1:${oauthPort}/o/oauth2/v2/auth`,
  GOOGLE_OAUTH_TOKEN_URL: `http://127.0.0.1:${oauthPort}/token`,
  GOOGLE_DOCS_API_URL: `http://127.0.0.1:${docsPort}/drive/v3`,
  GOOGLE_CLIENT_ID: "fake_client_id_for_testing",
  GOOGLE_CLIENT_SECRET: "fake_client_secret_for_testing",
};

// ---- Fixtures --------------------------------------------------------------

const BALANCED = [
  "# A Quiet Ledger",
  "",
  'The keeper wrote, "the lamp will burn until morning."',
  "",
  "Then the road was quiet.",
  "",
].join("\n");

const GOOGLE_DOCS = [
  { id: "profile_sync_doc", name: "Profile Sync Manuscript", content: BALANCED },
  { id: "profile_batch_doc", name: "Profile Batch Manuscript", content: BALANCED },
];

const BOOK_SPECS = {
  publish_book: { title: "Profile Publish", legacyConfig: true },
  sync_book: { title: "Profile Sync", docId: "profile_sync_doc" },
  batch_book: { title: "Profile Batch", docId: "profile_batch_doc" },
};

const LEGACY_ARTWORK = {
  draft_2_digital: Buffer.from("legacy draft artwork bytes"),
  bookbite: Buffer.from("legacy bookbite artwork bytes"),
};

function sha256(file) {
  return createHash("sha256").update(readFileSync(file)).digest("hex");
}

function seedBook(key, spec) {
  const dir = path.join(library, key);
  const manuscript = path.join(dir, `${key}.md`);
  mkdirSync(dir, { recursive: true });
  writeFileSync(manuscript, BALANCED);
  writeFileSync(path.join(dir, "metadata.yaml"),
    `title: ${spec.title}\nauthor: Acceptance Author\nlanguage: en\n`);
  // embed_cover defaults on, so a book expected to build needs a cover.
  copyFileSync(coverFixture, path.join(dir, "cover.jpg"));

  if (spec.docId) {
    writeFileSync(path.join(dir, "google-docs-sync.yaml"),
      `---\ngoogle-doc-id: ${spec.docId}\nsync-status: synced\n---\n`);
  }
  if (spec.legacyConfig) {
    writeFileSync(path.join(dir, "config.json"),
      `${JSON.stringify({ pdf: { active_profile: "draft_2_digital" } }, null, 2)}\n`);
  }

  // Artwork saved by the old per-profile workflow. Publication must not touch
  // it, whichever global profile is selected.
  let artworkHashes = null;
  if (spec.legacyConfig) {
    artworkHashes = {};
    for (const [profile, bytes] of Object.entries(LEGACY_ARTWORK)) {
      const file = path.join(dir, "profiles", "pdf", profile, "cover.jpg");
      mkdirSync(path.dirname(file), { recursive: true });
      writeFileSync(file, bytes);
      artworkHashes[profile] = sha256(file);
    }
  }

  return { ...spec, key, book: dir, manuscript, artworkHashes };
}

function seedLibrary() {
  mkdirSync(library, { recursive: true });
  return Object.fromEntries(
    Object.entries(BOOK_SPECS).map(([key, spec]) => [key, seedBook(key, spec)]),
  );
}

function profilesUnder(book, profile) {
  const dir = path.join(book.book, "yard", profile);
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter(name => name.toLowerCase().endsWith(".pdf"))
    .map(name => path.join(dir, name));
}

function profilePdf(book, profile) {
  const found = profilesUnder(book, profile);
  assert.equal(found.length, 1,
    `${book.key}: expected one ${profile} PDF in yard/${profile}, saw ${JSON.stringify(found)}`);
  return found[0];
}

function pageSizeMm(pdf) {
  const result = spawnSync("pdfinfo", [pdf], { encoding: "utf8" });
  assert.equal(result.status, 0, `pdfinfo failed for ${pdf}: ${result.stderr}`);
  const match = result.stdout.match(/Page size:\s+([\d.]+) x ([\d.]+) pts/);
  assert(match, `pdfinfo reported no page size for ${pdf}`);
  return { width: Number(match[1]) * 25.4 / 72, height: Number(match[2]) * 25.4 / 72 };
}

function assertBookbiteSize(label, pdf) {
  const size = pageSizeMm(pdf);
  assert.ok(Math.abs(size.width - 148) < 0.5,
    `${label}: expected 148mm width, saw ${size.width.toFixed(2)}mm (${pdf})`);
  assert.ok(Math.abs(size.height - 210) < 0.5,
    `${label}: expected 210mm height, saw ${size.height.toFixed(2)}mm (${pdf})`);
  return size;
}

// ---- Process / driver helpers ---------------------------------------------

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "inherit", env, ...options });
  child.on("error", error => console.error(`[pdf-profile] ${binary}: ${error.message}`));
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

async function stopChild(child, label) {
  if (!child || child.exitCode !== null) return;
  child.kill("SIGTERM");
  for (let attempt = 0; attempt < 50; attempt++) {
    if (child.exitCode !== null) return;
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  child.kill("SIGKILL");
  console.error(`[pdf-profile] ${label} did not exit after SIGTERM`);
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

async function waitFor(predicate, timeout, message) {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      if (await predicate()) return;
    } catch (error) {
      lastError = error;
    }
    await sleep(150);
  }
  throw lastError ?? new Error(message);
}

async function bodyText(driver) {
  return driver.executeScript("return document.body.innerText");
}

async function waitForBodyText(driver, text, timeout, message) {
  await waitFor(async () => (await bodyText(driver)).includes(text), timeout,
    message ?? `body never contained ${text}`);
}

async function viewBook(driver, book) {
  const row = await driver.wait(
    async () => {
      const rows = await driver.findElements(By.css(`li[data-book-path='${book.manuscript}']`));
      return rows[0] ?? null;
    }, 20000, `${book.key}: book row missing`);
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

async function waitForProcessingIdle(driver, timeout = 180000) {
  await waitFor(async () => {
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

async function setFormats(driver, { epub, pdf, azw3 }) {
  await openPublicationSettings(driver);
  // AZW3 disables the EPUB switch, so release it first.
  for (const [id, want] of [["publish-azw3", azw3], ["publish-epub", epub], ["publish-pdf", pdf]]) {
    const input = await driver.findElement(By.id(id));
    const checked = await driver.executeScript("return arguments[0].checked", input);
    if (checked !== want) {
      await clickControl(driver, By.css(`label[for='${id}']`), id);
      await sleep(150);
    }
    assert.equal(await driver.executeScript("return arguments[0].checked", input), want,
      `${id} should be ${want}`);
  }
  await closePublicationSettings(driver);
}

async function selectorText(driver) {
  return (await driver.findElement(By.css(byTestId("pdf-profile-selector-trigger")))).getText();
}

async function chooseProfile(driver, profile, label) {
  await press(driver, "pdf-profile-selector-trigger");
  await driver.wait(
    async () => (await driver.findElements(By.css(byTestId(`pdf-profile-option-${profile}`)))).length > 0,
    10000, `the ${profile} option did not open`);
  await clickControl(driver, By.css(byTestId(`pdf-profile-option-${profile}`)), `${label} option`);
  await waitFor(async () => (await selectorText(driver)).includes(label), 10000,
    `the selector never showed ${label}`);
}

async function openPdfProfileTab(driver) {
  await clickControl(driver, By.xpath(
    "//button[@role='tab' and normalize-space(.)='PDF Profile']"), "PDF Profile tab");
  await waitFor(async () => {
    const text = await bodyText(driver);
    return text.includes("The PDF profile is chosen once for the whole library.");
  }, 15000, "the PDF Profile tab did not render the inherited profile");
}

function readSession() {
  if (!existsSync(sessionPath)) return null;
  return JSON.parse(readFileSync(sessionPath, "utf8"));
}

async function createSession(binaryPath, serverPort) {
  const driver = await new Builder()
    .usingServer(`http://127.0.0.1:${serverPort}`)
    .withCapabilities({
      browserName: "wry",
      "tauri:options": { application: binaryPath },
    })
    .build();
  await driver.manage().window().maximize();
  return driver;
}

// The e2e binary deliberately returns a synthetic workspace session whenever
// IRIEBOOK_WORKSPACE is set, and no session without it. To exercise the real
// saved-session restore, build the ordinary binary (no e2e-mocks) for the
// relaunch, using the same target directory.
async function buildProductionBinary() {
  const manifest = path.join(ui, "src-tauri/Cargo.toml");
  const buildEnv = {
    ...process.env,
    CARGO_TARGET_DIR: process.env.CARGO_TARGET_DIR || path.join(workspaceRoot, "target"),
  };
  const build = spawn("cargo", ["build", "--manifest-path", manifest],
    { stdio: "inherit", env: buildEnv });
  await new Promise((resolve, reject) => {
    build.on("exit", code => code === 0
      ? resolve()
      : reject(new Error(`production build failed: ${code}`)));
    build.on("error", reject);
  });
}

// ---- Main -----------------------------------------------------------------

let driver;
let driverProc;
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

  driverProc = start(process.env.TAURI_DRIVER_PATH || "tauri-driver", [
    "--native-driver", nativeDriver,
    "--port", String(port),
    "--native-port", String(port + 1),
  ]);
  await ready(`http://127.0.0.1:${port}/status`, driverProc);

  driver = await createSession(binaryPath, port);
  await driver.wait(async () => (await driver.findElements(
    By.css("li[data-testid='book-item']"))).length === Object.keys(BOOK_SPECS).length, 30_000,
  "the seeded books did not load");

  // ---- 1. Fresh session shows the serialized default ---------------------
  // The controls moved off the main tab and menu bar into one dialog.
  const generateRect = await (await driver.findElement(
    By.css(byTestId("generate-ebook")))).getRect();
  const gearRect = await (await driver.findElement(
    By.css(byTestId("publication-settings-open")))).getRect();
  assert.ok(gearRect.x >= generateRect.x + generateRect.width - 2,
    `settings: the gear should sit right of Generate ebook, saw ${JSON.stringify({ generateRect, gearRect })}`);
  assert.ok(gearRect.x - (generateRect.x + generateRect.width) < 40,
    "settings: the gear should sit immediately right of Generate ebook");
  assert.equal((await driver.findElements(By.id("publish-pdf"))).length, 0,
    "settings: the inline format row must be gone before the dialog opens");
  assert.equal((await driver.findElements(By.css(byTestId("pdf-profile-selector")))).length, 0,
    "settings: the menu-bar profile selector must be gone");
  console.log("[EVIDENCE] settings: gear sits beside Generate ebook; inline row and menu-bar selector are gone");

  await openPublicationSettings(driver);
  for (const id of ["publish-epub", "publish-pdf", "publish-azw3", "embed-cover"]) {
    assert.equal((await driver.findElements(By.id(id))).length, 1,
      `settings: ${id} should live in the dialog`);
  }
  assert.equal((await driver.findElements(By.css(byTestId("pdf-profile-selector")))).length, 1,
    "settings: the PDF profile control should live in the dialog");

  // AZW3 implies EPUB: enabling it keeps EPUB checked and disables its switch.
  let azw3 = await driver.findElement(By.id("publish-azw3"));
  if (await driver.executeScript("return arguments[0].checked", azw3)) {
    await clickControl(driver, By.css("label[for='publish-azw3']"), "publish-azw3 off");
  }
  let epub = await driver.findElement(By.id("publish-epub"));
  assert.equal(await epub.isEnabled(), true,
    "settings: EPUB should be available while AZW3 is off");
  await clickControl(driver, By.css("label[for='publish-azw3']"), "publish-azw3 on");
  azw3 = await driver.findElement(By.id("publish-azw3"));
  epub = await driver.findElement(By.id("publish-epub"));
  assert.equal(await driver.executeScript("return arguments[0].checked", azw3), true,
    "settings: AZW3 should be on");
  assert.equal(await driver.executeScript("return arguments[0].checked", epub), true,
    "settings: enabling AZW3 should keep EPUB checked");
  assert.equal(await epub.isEnabled(), false,
    "settings: the EPUB switch should be disabled while AZW3 is on");
  await clickControl(driver, By.css("label[for='publish-azw3']"), "publish-azw3 off");
  epub = await driver.findElement(By.id("publish-epub"));
  assert.equal(await epub.isEnabled(), true,
    "settings: turning AZW3 off should re-enable EPUB");
  console.log("[EVIDENCE] settings: EPUB/PDF/AZW3 and embed cover live in the dialog; AZW3 implies EPUB");

  const fresh = await selectorText(driver);
  assert.match(fresh, /Draft2Digital \(5\.5in x 8\.5in\)/,
    `fresh: the selector should show the default profile, saw ${fresh}`);
  await closePublicationSettings(driver);
  console.log(`[EVIDENCE] fresh session: publication settings show ${fresh}`);

  // ---- 2. Select Bookbite -------------------------------------------------
  await openPublicationSettings(driver);
  await chooseProfile(driver, "bookbite", "Bookbite (148mm x 210mm)");
  const selected = await selectorText(driver);
  assert.match(selected, /Bookbite \(148mm x 210mm\)/,
    `select: the selector should show Bookbite, saw ${selected}`);
  await closePublicationSettings(driver);
  // The choice survives closing and reopening the dialog.
  await openPublicationSettings(driver);
  assert.match(await selectorText(driver), /Bookbite \(148mm x 210mm\)/,
    "select: the profile should still be Bookbite after reopening the dialog");
  await closePublicationSettings(driver);
  console.log(`[EVIDENCE] select: publication settings now show ${selected}`);

  // ---- 3. Publish a book with a legacy per-book config -------------------
  console.log("[EVIDENCE] publishing a book whose config still names draft_2_digital...");
  assert.match(readFileSync(path.join(books.publish_book.book, "config.json"), "utf8"),
    /"active_profile": "draft_2_digital"/,
    "publish: the fixture should still carry the retired per-book key");
  await viewBook(driver, books.publish_book);
  await setFormats(driver, { epub: true, pdf: true, azw3: false });
  await generateEbook(driver);
  await waitFor(async () => profilesUnder(books.publish_book, "bookbite").length === 1,
    180000, "the local publish never produced a Bookbite PDF");
  await waitForProcessingIdle(driver);
  const publishPdf = profilePdf(books.publish_book, "bookbite");
  const publishSize = assertBookbiteSize("publish/bookbite", publishPdf);
  assert.equal(profilesUnder(books.publish_book, "draft_2_digital").length, 0,
    "publish: the retired per-book key must not select the Draft2Digital output");
  assert.match(readFileSync(path.join(books.publish_book.book, "config.json"), "utf8"),
    /"active_profile": "draft_2_digital"/,
    "publish: the old config key should be ignored, not rewritten");
  console.log(`[EVIDENCE] publish: Bookbite PDF at ${path.relative(library, publishPdf)}, `
    + `${publishSize.width.toFixed(2)} x ${publishSize.height.toFixed(2)} mm`);

  // The output list should now expose the profile PDF.
  await waitFor(async () => {
    const count = await driver.executeScript(`
      return [...document.querySelectorAll("button")]
        .filter(button => button.textContent.trim() === "Bookbite").length;
    `);
    return count >= 1;
  }, 20000, "the book output list never showed the Bookbite PDF");
  const draftOutputs = await driver.executeScript(`
    return [...document.querySelectorAll("button")]
      .filter(button => button.textContent.trim() === "Draft2Digital").length;
  `);
  assert.equal(draftOutputs, 0,
    "publish: the output list must not show a Draft2Digital PDF");
  console.log("[EVIDENCE] publish: output list shows Bookbite and no Draft2Digital");

  // ---- 4. The book's PDF Profile tab inherits the global choice ----------
  await openPdfProfileTab(driver);
  const summary = await driver.findElement(By.css(byTestId("pdf-profile-summary")));
  const summaryText = await summary.getText();
  assert.match(summaryText, /Bookbite/,
    "tab: the summary should name the inherited Bookbite profile");
  assert.match(summaryText, /148mm\s*×\s*210mm/,
    `tab: the summary should show the inherited dimensions, saw ${summaryText}`);
  assert.match(summaryText, /The PDF profile is chosen once for the whole library\./,
    "tab: the summary should explain the global choice");
  const edit = await driver.findElement(By.css(byTestId("pdf-profile-edit-open")));
  assert(await edit.isEnabled(), "tab: Edit PDF profile should be enabled");
  const panelButtons = await driver.executeScript(`
    const tab = [...document.querySelectorAll("button[role='tab']")]
      .find(button => button.textContent.trim() === "PDF Profile");
    const id = tab?.getAttribute("aria-controls");
    const panel = id ? document.getElementById(id) : null;
    return panel
      ? [...panel.querySelectorAll("button")].map(button => button.textContent.trim())
      : null;
  `);
  assert.deepEqual(panelButtons, ["Edit PDF profile"],
    `tab: expected only the friendly editor button, saw ${JSON.stringify(panelButtons)}`);
  assert.equal((await driver.findElements(By.xpath(
    "//button[contains(normalize-space(.), 'Edit profile.json')]"))).length, 0,
  "tab: the old in-tab Edit profile.json button must be gone");
  const perBookOptions = await driver.findElements(
    By.css(byTestId("pdf-profile-option-draft_2_digital")));
  assert.equal(perBookOptions.length, 0,
    "tab: no per-book profile options should be present");

  // The raw document action lives in the book-detail three-dots menu.
  const moreLocator = By.xpath(
    "//button[.//span[contains(normalize-space(.), 'More options')]]");
  await clickControl(driver, moreLocator, "more options");
  await driver.wait(until.elementLocated(By.css(byTestId("pdf-profile-edit-json"))), 10000,
    "tab: the three-dots menu should expose Edit profile.json");
  const rawEdit = await driver.findElement(By.css(byTestId("pdf-profile-edit-json")));
  assert(await rawEdit.isEnabled(), "tab: Edit profile.json should be enabled");
  await driver.executeScript(
    "document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));");
  await waitFor(async () =>
    (await driver.findElements(By.css(byTestId("pdf-profile-edit-json")))).length === 0,
  10000, "tab: the three-dots menu did not close");
  console.log("[EVIDENCE] tab: summary shows Bookbite 148mm x 210mm, friendly editor enabled, raw JSON in the menu");

  // ---- 5. Google Docs single sync ----------------------------------------
  console.log("[EVIDENCE] single Google Docs sync...");
  await viewBook(driver, books.sync_book);
  const syncRow = await driver.findElement(
    By.css(`li[data-book-path='${books.sync_book.manuscript}']`));
  const syncButton = await syncRow.findElement(By.css("button[title*='sync']"));
  await driver.executeScript("arguments[0].click()", syncButton);
  await waitFor(async () => profilesUnder(books.sync_book, "bookbite").length === 1,
    180000, "the single sync never produced a Bookbite PDF");
  await waitForProcessingIdle(driver);
  const syncPdf = profilePdf(books.sync_book, "bookbite");
  assertBookbiteSize("single-sync/bookbite", syncPdf);
  assert.equal(profilesUnder(books.sync_book, "draft_2_digital").length, 0,
    "single sync: no Draft2Digital PDF should appear");
  console.log(`[EVIDENCE] single sync: Bookbite PDF at ${path.relative(library, syncPdf)}`);

  // ---- 6. Google Docs batch sync ----------------------------------------
  console.log("[EVIDENCE] two-book Google Docs batch sync...");
  await clickControl(driver, By.css("label[for='current-book-mode']"), "multi-select mode");
  for (const key of ["sync_book", "batch_book"]) {
    const row = await driver.wait(
      async () => {
        const rows = await driver.findElements(
          By.css(`li[data-book-path='${books[key].manuscript}']`));
        return rows[0] ?? null;
      }, 20000, `${key}: row missing in multi-select`);
    const checkbox = await row.findElement(By.css("input[type='checkbox']"));
    if (!(await driver.executeScript("return arguments[0].checked", checkbox))) {
      await driver.executeScript("arguments[0].click()", checkbox);
      await sleep(150);
    }
  }
  const beforeBatch = profilesUnder(books.batch_book, "bookbite").length;
  await press(driver, "sync-selected-button");
  await waitForBodyText(driver, "Successfully synced 2 books", 240000,
    "the batch sync never reported two built books");
  await waitFor(async () => profilesUnder(books.batch_book, "bookbite").length === 1,
    180000, "the batch sync never produced the second Bookbite PDF");
  await waitForProcessingIdle(driver);
  assert.equal(beforeBatch, 0, "batch: the second book should start without a PDF");
  assertBookbiteSize("batch/sync_book", profilePdf(books.sync_book, "bookbite"));
  const batchPdf = profilePdf(books.batch_book, "bookbite");
  assertBookbiteSize("batch/batch_book", batchPdf);
  for (const key of ["sync_book", "batch_book"]) {
    assert.equal(profilesUnder(books[key], "draft_2_digital").length, 0,
      `batch: ${key} must not produce a Draft2Digital PDF`);
  }
  console.log(`[EVIDENCE] batch sync: both books produced Bookbite PDFs `
    + `(${path.relative(library, batchPdf)})`);

  // ---- 7. Legacy profile artwork is untouched ----------------------------
  for (const [profile, expected] of Object.entries(books.publish_book.artworkHashes)) {
    const file = path.join(books.publish_book.book, "profiles", "pdf", profile, "cover.jpg");
    assert.equal(sha256(file), expected,
      `artwork: ${profile} profile artwork must stay byte-identical`);
  }
  console.log("[EVIDENCE] artwork: legacy profile artwork is byte-identical after publishing");

  // ---- 8. Restart from the saved session --------------------------------
  const session = await (async () => {
    let last;
    await waitFor(() => {
      last = readSession();
      return last?.publication_options?.pdf_profile === "bookbite";
    }, 10000, "the session file never saved the Bookbite selection");
    return last;
  })();
  assert.equal(session.folder_path, library,
    "restart: the saved session should point at the workspace");
  console.log("[EVIDENCE] restart: session file saved pdf_profile = bookbite");

  await driver.quit();
  driver = null;
  await stopChild(driverProc, "first tauri-driver");
  driverProc = null;

  // Relaunch with the ordinary binary so the production session loader reads
  // the file this run just saved.
  await buildProductionBinary();
  const restartEnv = { ...env };
  delete restartEnv.IRIEBOOK_WORKSPACE;
  driverProc = start(process.env.TAURI_DRIVER_PATH || "tauri-driver", [
    "--native-driver", nativeDriver,
    "--port", String(port),
    "--native-port", String(port + 1),
  ], { env: restartEnv });
  await ready(`http://127.0.0.1:${port}/status`, driverProc);

  driver = await createSession(binaryPath, port);
  await driver.wait(async () => (await driver.findElements(
    By.css("li[data-testid='book-item']"))).length === Object.keys(BOOK_SPECS).length, 30_000,
  "the restored session did not load the books");
  const restored = await (async () => {
    await openPublicationSettings(driver);
    const text = await selectorText(driver);
    await closePublicationSettings(driver);
    return text;
  })();
  assert.match(restored, /Bookbite \(148mm x 210mm\)/,
    `restart: the saved selection should come back, saw ${restored}`);
  await viewBook(driver, books.publish_book);
  await openPdfProfileTab(driver);
  const restoredSummary = await (await driver.findElement(
    By.css(byTestId("pdf-profile-summary")))).getText();
  assert.match(restoredSummary, /Bookbite/,
    "restart: the book tab should still inherit Bookbite");
  assert.match(restoredSummary, /148mm\s*×\s*210mm/,
    "restart: the book tab should still show the inherited dimensions");
  console.log(`[EVIDENCE] restart: ${restored} restored from the session file`);

  console.log(`[SUCCESS] global PDF profile acceptance passed (workspace ${library})`);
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
