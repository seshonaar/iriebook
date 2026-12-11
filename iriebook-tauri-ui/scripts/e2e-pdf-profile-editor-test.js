#!/usr/bin/env node
// Native acceptance for the friendly per-book PDF profile editor (a9bbc7e).
//
// The PDF Profile tab used to show a single raw "Edit profile.json" button.
// This journey drives the real app and the real book artifact:
//
//   summary      the tab shows the inherited profile card and one friendly
//                entry point; the raw JSON action lives in the three-dots menu
//   load         the editor opens with all five cards and a live preview;
//                Advanced starts collapsed; Save is disabled until dirty
//   edit         one change per card: page/type, margins, title lines,
//                bibliographic copyright, and the advanced engine
//   save         Save writes the book's profile.json (the durable truth) and
//                reopening shows the saved values
//   cancel       Cancel leaves the artifact byte-identical
//   discard      Discard restores the loaded document without writing
//   reset        Reset restores the profile defaults in the draft, not on disk
//   invalid      an unreadable measurement is refused by the backend, the
//                dialog stays open, and the artifact is untouched
//   isolation    the per-book edit does not change the global profile or
//                another book's profile
//   running      Edit PDF profile is disabled while a publication run is in
//                progress and enabled again afterwards
//
// No production code is modified. The only substitutions are an isolated
// workspace/HOME, a fake xdg-open that records the raw JSON target, and the
// real pandoc/poppler tools.

import assert from "node:assert/strict";
import {
  copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, statSync,
  writeFileSync,
} from "node:fs";
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { homedir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const workspaceRoot = path.resolve(ui, "..");
const coverFixture = path.join(ui, "scripts/fixtures/cover-preview.jpg");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
const port = Number(process.env.PDF_PROFILE_EDITOR_DRIVER_PORT || 9693);
const vitePort = 1420;

for (const [label, file] of [
  ["WebKitWebDriver", nativeDriver],
  ["cover fixture", coverFixture],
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

const temp = mkdtempSync("/tmp/opencode/pdf-profile-editor-");
const library = path.join(temp, "library");
const fakeHome = path.join(temp, "home");
mkdirSync(fakeHome, { recursive: true });
const realFonts = path.join(homedir(), ".local/share/fonts");
if (existsSync(realFonts)) {
  mkdirSync(path.join(fakeHome, ".local/share"), { recursive: true });
  spawnSync("ln", ["-s", realFonts, path.join(fakeHome, ".local/share/fonts")]);
}

// Record every external open so the raw profile.json action can be asserted
// without launching a real desktop editor.
const openedLog = path.join(temp, "xdg-open.log");
const binDir = path.join(temp, "bin");
mkdirSync(binDir, { recursive: true });
writeFileSync(path.join(binDir, "xdg-open"),
  `#!/bin/sh\nprintf '%s\\n' "$1" >> "${openedLog}"\n`, { mode: 0o755 });

const env = {
  ...process.env,
  HOME: fakeHome,
  PATH: `${binDir}:${process.env.PATH}`,
  IRIEBOOK_WORKSPACE: library,
};

function sha256(file) {
  return createHash("sha256").update(readFileSync(file)).digest("hex");
}

// ---- Fixtures --------------------------------------------------------------

function longManuscript(title) {
  const paragraphs = [title, ""];
  for (let index = 1; index <= 6000; index++) {
    paragraphs.push(`Paragraph ${index} walks a quiet road through the ordinary afternoon.`, "");
  }
  return paragraphs.join("\n");
}

const BOOKS = {
  editor_book: {
    title: "Editor Book",
    content: longManuscript("# Editor Book"),
  },
  other_book: {
    title: "Other Book",
    content: "# Other Book\n\nA short and balanced manuscript.\n",
  },
};

function seedBook(key, spec) {
  const dir = path.join(library, key);
  const manuscript = path.join(dir, `${key}.md`);
  mkdirSync(dir, { recursive: true });
  writeFileSync(manuscript, spec.content);
  writeFileSync(path.join(dir, "metadata.yaml"),
    `title: ${spec.title}\nauthor: Acceptance Author\nlanguage: en\n`);
  copyFileSync(coverFixture, path.join(dir, "cover.jpg"));
  return {
    ...spec,
    key,
    book: dir,
    manuscript,
    profilePath: path.join(dir, "profiles", "pdf", "bookbite", "profile.json"),
  };
}

function seedLibrary() {
  mkdirSync(library, { recursive: true });
  return Object.fromEntries(
    Object.entries(BOOKS).map(([key, spec]) => [key, seedBook(key, spec)]),
  );
}

function readProfile(book) {
  assert(existsSync(book.profilePath), `${book.key}: profile.json is missing`);
  return JSON.parse(readFileSync(book.profilePath, "utf8"));
}

// ---- Process / driver helpers ---------------------------------------------

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "inherit", env, ...options });
  child.on("error", error => console.error(`[pdf-profile-editor] ${binary}: ${error.message}`));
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

async function waitFor(predicate, timeout, message) {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      if (await predicate()) return;
    } catch (error) {
      lastError = error;
    }
    await sleep(100);
  }
  throw lastError ?? new Error(message);
}

async function bodyText(driver) {
  return driver.executeScript("return document.body.innerText");
}

async function setInput(driver, locator, value, label) {
  const deadline = Date.now() + 20000;
  while (Date.now() < deadline) {
    try {
      const element = await driver.findElement(locator);
      await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
      await driver.executeScript(`
        const element = arguments[0];
        const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
        setter.call(element, arguments[1]);
        element.dispatchEvent(new Event("input", { bubbles: true }));
        element.dispatchEvent(new Event("change", { bubbles: true }));
      `, element, value);
      const current = await driver.executeScript("return arguments[0].value", element);
      if (current === value) return element;
    } catch (error) {
      if (!["StaleElementReferenceError", "NoSuchElementError",
        "ElementNotInteractableError"].includes(error.name)) throw error;
    }
    await sleep(100);
  }
  throw new Error(`${label} did not take ${JSON.stringify(value)}`);
}

async function setSelect(driver, testId, value) {
  const result = await driver.executeScript(`
    const element = document.querySelector(arguments[0]);
    if (!element) return false;
    element.value = arguments[1];
    element.dispatchEvent(new Event("change", { bubbles: true }));
    return element.value === arguments[1];
  `, byTestId(testId), value);
  assert.equal(result, true, `${testId} did not take ${value}`);
}

async function fieldValue(driver, selector) {
  return driver.executeScript(`
    const element = document.querySelector(arguments[0]);
    return element ? element.value : null;
  `, selector);
}

async function toggleSwitch(driver, testId) {
  const input = await driver.findElement(By.css(byTestId(testId)));
  await driver.executeScript("arguments[0].click()", input);
  await sleep(100);
  return input;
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

async function openPdfProfileTab(driver) {
  await clickControl(driver, By.xpath(
    "//button[@role='tab' and normalize-space(.)='PDF Profile']"), "PDF Profile tab");
  await driver.wait(until.elementLocated(By.css(byTestId("pdf-profile-summary"))), 15000,
    "the PDF profile summary did not render");
}

async function openEditor(driver) {
  await clickControl(driver, By.css(byTestId("pdf-profile-edit-open")), "Edit PDF profile");
  await driver.wait(until.elementLocated(By.css(byTestId("pdf-profile-editor"))), 20000,
    "the PDF profile editor did not open");
}

async function scrollEditorBody(driver, position = "bottom") {
  await driver.executeScript(`
    const body = document.querySelector(arguments[0]);
    if (!body) return false;
    body.scrollTop = arguments[1] === "bottom" ? body.scrollHeight : 0;
    body.dispatchEvent(new Event("scroll", { bubbles: true }));
    return true;
  `, byTestId("pdf-profile-editor-body"), position);
  await sleep(150);
}

async function assertPinnedEditorShell(driver) {
  const info = await driver.executeScript(`
    const body = document.querySelector(arguments[0]);
    const editor = document.querySelector(arguments[1]);
    const title = [...document.querySelectorAll("h2")]
      .find(element => element.textContent.trim() === "PDF profile");
    const controls = {
      save: document.querySelector(arguments[2]),
      reset: document.querySelector(arguments[3]),
      cancel: document.querySelector(arguments[4]),
      discard: document.querySelector(arguments[5]),
    };
    const rect = element => {
      if (!element) return null;
      const box = element.getBoundingClientRect();
      return { top: box.top, bottom: box.bottom, left: box.left, right: box.right };
    };
    return {
      body: Boolean(body),
      editorInside: Boolean(body && editor && body.contains(editor)),
      titleOutside: Boolean(body && title && !body.contains(title)),
      controlsOutside: Object.fromEntries(
        Object.entries(controls).map(([key, element]) =>
          [key, Boolean(body && element && !body.contains(element))])),
      scrollable: Boolean(body && body.scrollHeight > body.clientHeight + 4),
      rects: {
        body: rect(body), title: rect(title),
        save: rect(controls.save), reset: rect(controls.reset),
        cancel: rect(controls.cancel), discard: rect(controls.discard),
      },
      enabled: {
        save: Boolean(controls.save && !controls.save.disabled),
        reset: Boolean(controls.reset && !controls.reset.disabled),
        cancel: Boolean(controls.cancel && !controls.cancel.disabled),
        discard: Boolean(controls.discard && !controls.discard.disabled),
      },
      windowY: window.scrollY,
      documentY: document.documentElement.scrollTop,
    };
  `,
  byTestId("pdf-profile-editor-body"),
  byTestId("pdf-profile-editor"),
  byTestId("pdf-profile-save"),
  byTestId("pdf-profile-reset"),
  byTestId("pdf-profile-cancel"),
  byTestId("pdf-profile-discard"));

  assert.equal(info.body, true, "shell: the scrolling body should exist");
  assert.equal(info.editorInside, true, "shell: the form should live inside the scrolling body");
  assert.equal(info.titleOutside, true, "shell: the title should stay outside the scrolling body");
  for (const [control, outside] of Object.entries(info.controlsOutside)) {
    assert.equal(outside, true, `shell: ${control} should stay outside the scrolling body`);
  }
  assert.equal(info.scrollable, true, "shell: the form body should actually scroll");
  assert.equal(info.enabled.save, false, "shell: Save starts disabled");
  assert.equal(info.enabled.reset, true, "shell: Reset starts enabled");
  assert.equal(info.enabled.cancel, true, "shell: Cancel starts enabled");
  assert.equal(info.enabled.discard, false, "shell: Discard starts disabled");

  await scrollEditorBody(driver, "bottom");
  const after = await driver.executeScript(`
    const body = document.querySelector(arguments[0]);
    const title = [...document.querySelectorAll("h2")]
      .find(element => element.textContent.trim() === "PDF profile");
    const ids = {
      save: arguments[1], reset: arguments[2], cancel: arguments[3], discard: arguments[4],
    };
    const visible = element => {
      if (!element) return false;
      const box = element.getBoundingClientRect();
      return box.top >= 0 && box.bottom <= window.innerHeight
        && box.left >= 0 && box.right <= window.innerWidth
        && box.width > 0 && box.height > 0;
    };
    return {
      scrollTop: body.scrollTop,
      maxScroll: body.scrollHeight - body.clientHeight,
      windowY: window.scrollY,
      documentY: document.documentElement.scrollTop,
      titleVisible: visible(title),
      controlsVisible: Object.fromEntries(
        Object.entries(ids).map(([key, id]) =>
          [key, visible(document.querySelector(id))])),
    };
  `,
  byTestId("pdf-profile-editor-body"),
  byTestId("pdf-profile-save"),
  byTestId("pdf-profile-reset"),
  byTestId("pdf-profile-cancel"),
  byTestId("pdf-profile-discard"));

  assert(after.scrollTop > 0 && after.scrollTop >= after.maxScroll - 2,
    `shell: the body should scroll to its end, saw ${after.scrollTop}/${after.maxScroll}`);
  assert.equal(after.windowY, info.windowY,
    "shell: the page behind the dialog must not scroll");
  assert.equal(after.documentY, info.documentY,
    "shell: the document behind the dialog must not scroll");
  assert.equal(after.titleVisible, true, "shell: the title should stay visible after scrolling");
  for (const [control, visible] of Object.entries(after.controlsVisible)) {
    assert.equal(visible, true, `shell: ${control} should stay visible after scrolling`);
  }
  console.log("[EVIDENCE] shell: header and action bar pinned, form body scrolled, page did not move");
}

async function assertDefaultTitlePage(driver, label) {
  assert.equal(await fieldValue(driver, byTestId("pdf-profile-title-line-0")), "Editura Celestium",
    `${label}: the default title page should start with Editura Celestium`);
  assert.match(await fieldValue(driver, byTestId("pdf-profile-title-line-1")),
    /^Oradea \| \d{4}$/,
    `${label}: the default title page should carry the imprint city and year`);
}

async function waitEditorClosed(driver) {
  await waitFor(async () =>
    (await driver.findElements(By.css(byTestId("pdf-profile-editor")))).length === 0,
  15000, "the PDF profile editor did not close");
}

async function openPublicationSettings(driver) {
  await press(driver, "publication-settings-open");
  await driver.wait(until.elementLocated(By.css(byTestId("publication-settings"))), 10000,
    "the publication settings dialog did not open");
}

async function closePublicationSettings(driver) {
  await clickControl(driver, By.xpath(
    "//button[.//span[normalize-space(.)='Close']]"), "publication settings close");
  await waitFor(async () =>
    (await driver.findElements(By.css(byTestId("publication-settings")))).length === 0,
  10000, "the publication settings dialog did not close");
}

async function chooseBookbite(driver) {
  await openPublicationSettings(driver);
  await press(driver, "pdf-profile-selector-trigger");
  await driver.wait(until.elementLocated(
    By.css(byTestId("pdf-profile-option-bookbite"))), 10000,
  "the Bookbite profile option did not open");
  await clickControl(driver, By.css(byTestId("pdf-profile-option-bookbite")), "Bookbite");
  await waitFor(async () => {
    const trigger = await driver.findElement(By.css(byTestId("pdf-profile-selector-trigger")));
    return (await trigger.getText()).includes("Bookbite (148mm x 210mm)");
  }, 10000, "the global profile did not switch to Bookbite");
  await closePublicationSettings(driver);
}

async function setEpubOnly(driver) {
  await openPublicationSettings(driver);
  for (const [id, want] of [["publish-azw3", false], ["publish-epub", true], ["publish-pdf", false]]) {
    const input = await driver.findElement(By.id(id));
    const checked = await driver.executeScript("return arguments[0].checked", input);
    if (checked !== want) {
      await clickControl(driver, By.css(`label[for='${id}']`), id);
      await sleep(150);
    }
  }
  await closePublicationSettings(driver);
}

// ---- Main -----------------------------------------------------------------

let driver;
try {
  const books = seedLibrary();

  for (const [label, url] of [
    ["Vite", `http://127.0.0.1:${vitePort}`],
    ["tauri-driver", `http://127.0.0.1:${port}/status`],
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
    By.css("li[data-testid='book-item']"))).length === Object.keys(BOOKS).length, 30_000,
  "the seeded books did not load");
  // A shorter window guarantees the long editor form has a scrollable body.
  try {
    await driver.manage().window().setRect({ width: 1280, height: 800 });
  } catch {
    // The driver may not support resizing; the shell assertion still checks.
  }

  await chooseBookbite(driver);
  console.log("[EVIDENCE] setup: global profile is Bookbite");

  // ---- 1. Summary and entry points ---------------------------------------
  // Force a fresh detail mount after the profile switch; the summary's fetch
  // can otherwise race the global selection and keep the old profile.
  await viewBook(driver, books.other_book);
  await viewBook(driver, books.editor_book);
  await openPdfProfileTab(driver);
  await waitFor(async () => {
    const button = await driver.findElement(By.css(byTestId("pdf-profile-edit-open")));
    return button.isEnabled();
  }, 20000, "the friendly editor button never became enabled");
  // The profile can be fetched once before the global selection settles; wait
  // for the summary to reflect the chosen profile before asserting it.
  await waitFor(async () => {
    const text = await (await driver.findElement(
      By.css(byTestId("pdf-profile-summary")))).getText();
    return /Bookbite/.test(text);
  }, 20000, "the summary never showed the chosen Bookbite profile");
  const summaryText = await (await driver.findElement(
    By.css(byTestId("pdf-profile-summary")))).getText();
  assert.match(summaryText, /Bookbite/, "summary: should name Bookbite");
  assert.match(summaryText, /148mm\s*×\s*210mm/, "summary: should show the inherited trim size");
  assert.match(summaryText, /The PDF profile is chosen once for the whole library\./,
    "summary: should explain the global choice");
  assert.equal((await driver.findElements(By.xpath(
    "//button[contains(normalize-space(.), 'Edit profile.json')]"))).length, 0,
  "summary: the old in-tab JSON button must be gone");
  console.log("[EVIDENCE] summary: Bookbite 148mm x 210mm, friendly entry point, no old JSON button");

  // Raw JSON action in the three-dots menu.
  await clickControl(driver, By.xpath(
    "//button[.//span[contains(normalize-space(.), 'More options')]]"), "more options");
  await driver.wait(until.elementLocated(By.css(byTestId("pdf-profile-edit-json"))), 10000,
    "the three-dots menu should expose Edit profile.json");
  const raw = await driver.findElement(By.css(byTestId("pdf-profile-edit-json")));
  assert(await raw.isEnabled(), "menu: Edit profile.json should be enabled");
  await clickControl(driver, By.css(byTestId("pdf-profile-edit-json")), "Edit profile.json");
  await waitFor(() => existsSync(openedLog) && readFileSync(openedLog, "utf8")
    .includes(books.editor_book.profilePath), 15000,
  "menu: Edit profile.json did not open the book's profile.json");
  console.log("[EVIDENCE] menu: Edit profile.json opens the materialised profile.json");

  // ---- 2. Load: five cards, preview, advanced collapsed, Save disabled ---
  await openEditor(driver);
  await assertPinnedEditorShell(driver);
  for (const id of [
    "pdf-profile-page-section",
    "pdf-profile-margins-section",
    "pdf-profile-title-page-section",
    "pdf-profile-copyright-section",
    "pdf-profile-advanced-section",
    "pdf-profile-preview",
    "pdf-profile-preview-page",
  ]) {
    assert.equal((await driver.findElements(By.css(byTestId(id)))).length, 1,
      `load: ${id} should be present`);
  }
  assert.equal((await driver.findElements(By.css(byTestId("pdf-profile-enabled")))).length, 0,
    "load: Advanced should start collapsed");
  assert.equal(await (await driver.findElement(By.css(byTestId("pdf-profile-save")))).isEnabled(), false,
    "load: Save should be disabled until dirty");
  assert.equal((await driver.findElements(By.css(byTestId("pdf-profile-unsaved")))).length, 0,
    "load: no unsaved badge should show initially");
  await assertDefaultTitlePage(driver, "load");
  const initial = readProfile(books.editor_book);
  assert.equal(initial.page.width, "148mm", "load: the materialised profile should be the Bookbite default");
  assert.equal(initial.title_page.bottom_lines[0].text, "Editura Celestium",
    "load: the materialised default should use the imprint");
  assert.match(initial.title_page.bottom_lines[1].text, /^Oradea \| \d{4}$/,
    "load: the materialised default should use the imprint city and year");
  console.log("[EVIDENCE] load: five cards, preview, Advanced collapsed, Save disabled, neutral default title page");

  // ---- 3. Edit one value per card ----------------------------------------
  await setInput(driver, By.css(byTestId("pdf-profile-page-width")), "152", "page width");
  await setSelect(driver, "pdf-profile-font-family", "DejaVu Serif");
  await setInput(driver, By.css(byTestId("pdf-profile-font-size")), "12", "font size");
  const spacingSet = await driver.executeScript(`
    const input = document.querySelector("input[aria-label='Line spacing']");
    if (!input) return false;
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
    setter.call(input, "1.5");
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
    return true;
  `);
  assert.equal(spacingSet, true, "edit: the line spacing control was missing");
  await waitFor(async () =>
    (await fieldValue(driver, "input[aria-label='Line spacing']")) === "1.5",
  10000, "edit: line spacing should take 1.5");
  const justified = await toggleSwitch(driver, "pdf-profile-justified");
  assert.equal(await driver.executeScript("return arguments[0].checked", justified), false,
    "edit: justify should be off");

  await setInput(driver, By.css(byTestId("pdf-profile-inner-margin")), "2.5", "inner margin");
  await setInput(driver, By.css(byTestId("pdf-profile-outer-margin")), "2", "outer margin");
  await setInput(driver, By.css(byTestId("pdf-profile-top-margin")), "2", "top margin");
  await setInput(driver, By.css(byTestId("pdf-profile-bottom-margin")), "2", "bottom margin");

  const beforeAdd = await driver.executeScript(`
    return [...document.querySelectorAll("[data-testid^='pdf-profile-title-line-']")]
      .filter(element => /^pdf-profile-title-line-\\d+$/.test(element.getAttribute("data-testid")))
      .length;
  `);
  await press(driver, "pdf-profile-title-line-add");
  await setInput(driver, By.css(byTestId(`pdf-profile-title-line-${beforeAdd}`)),
    "Acceptance Colophon", "new title line");
  assert.equal(await (await driver.findElement(
    By.css(byTestId(`pdf-profile-title-line-${beforeAdd}`)))).getAttribute("placeholder"),
  "Editura Celestium", "edit: the title-line hint should use the imprint example");

  await press(driver, "pdf-profile-copyright-bibliographic");
  await driver.wait(until.elementLocated(By.id("pdf-profile-author-heading")), 10000,
    "edit: bibliographic fields did not appear");
  for (const [id, placeholder] of [
    ["pdf-profile-author-heading", "DOE, JANE"],
    ["pdf-profile-title-suffix", " / Jane Doe"],
    ["pdf-profile-isbn", "978-0-00-000000-0"],
    ["pdf-profile-catalog", "821.0"],
  ]) {
    assert.equal(await (await driver.findElement(By.id(id))).getAttribute("placeholder"),
      placeholder, `edit: ${id} should use the neutral example ${placeholder}`);
  }
  assert.equal(await fieldValue(driver, "#pdf-profile-author-heading"), "ACCEPTANCE AUTHOR",
    "edit: bibliographic mode should seed the author heading from metadata");
  assert.equal(await fieldValue(driver, "#pdf-profile-record-title"), "Editor Book",
    "edit: bibliographic mode should seed the title from metadata");
  console.log("[EVIDENCE] edit: placeholder hints use neutral examples");
  await setInput(driver, By.id("pdf-profile-isbn"), "978-0-00-000000-2", "ISBN");
  await setInput(driver, By.id("pdf-profile-catalog"), "821.0", "catalog number");

  await press(driver, "pdf-profile-advanced-toggle");
  await waitFor(async () =>
    (await driver.findElements(By.css(byTestId("pdf-profile-enabled")))).length === 1,
  10000, "edit: Advanced should expand");
  await setSelect(driver, "pdf-profile-engine", "lualatex");

  await waitFor(async () =>
    (await driver.findElements(By.css(byTestId("pdf-profile-unsaved")))).length === 1,
  10000, "edit: the unsaved badge should appear");
  assert.equal(await (await driver.findElement(By.css(byTestId("pdf-profile-save")))).isEnabled(), true,
    "edit: Save should be enabled once dirty");
  const preview = await driver.executeScript(`
    const page = document.querySelector("[data-testid='pdf-profile-preview-page']");
    const body = page?.querySelector("p");
    const title = document.querySelector("[data-testid='pdf-profile-preview-title-lines']");
    const style = body ? getComputedStyle(body) : null;
    return {
      aspect: page?.style.aspectRatio ?? "",
      font: style?.fontFamily ?? "",
      align: style?.textAlign ?? "",
      title: title?.innerText ?? "",
    };
  `);
  assert.match(preview.aspect, /152/, `edit: preview aspect should use the new width, saw ${preview.aspect}`);
  assert.match(preview.font, /DejaVu Serif/, "edit: preview should use the chosen font");
  assert.equal(preview.align, "left", "edit: preview should mirror the justification switch");
  assert.match(preview.title, /Acceptance Colophon/, "edit: preview should show the new title line");
  console.log("[EVIDENCE] edit: page, margins, title, copyright and advanced all changed; preview follows");

  // ---- 4. Save writes the durable artifact -------------------------------
  await press(driver, "pdf-profile-save");
  await waitEditorClosed(driver);
  const saved = readProfile(books.editor_book);
  assert.equal(saved.page.width, "152mm", "save: width");
  assert.equal(saved.page.height, "210mm", "save: height");
  assert.equal(saved.render.font_family, "DejaVu Serif", "save: font family");
  assert.equal(saved.render.font_size, "12pt", "save: font size");
  assert.equal(saved.render.line_spacing, 1.5, "save: line spacing");
  assert.equal(saved.render.justified, false, "save: justification");
  assert.equal(saved.render.inner_margin, "2.5cm", "save: inner margin");
  assert.equal(saved.render.outer_margin, "2cm", "save: outer margin");
  assert.equal(saved.render.top_margin, "2cm", "save: top margin");
  assert.equal(saved.render.bottom_margin, "2cm", "save: bottom margin");
  assert(saved.title_page.bottom_lines.some(line => line.text === "Acceptance Colophon"),
    "save: the new title line should be durable");
  assert.equal(saved.title_page.bottom_lines[0].text, "Editura Celestium",
    "save: the imprint default should survive");
  assert.match(saved.title_page.bottom_lines[1].text, /^Oradea \| \d{4}$/,
    "save: the imprint city and year should survive");
  assert.equal(saved.copyright.type, "biblioteca_nationala_romaniei", "save: copyright mode");
  assert.equal(saved.copyright.isbn, "978-0-00-000000-2", "save: profile ISBN");
  assert.equal(saved.copyright.catalog_number, "821.0", "save: catalog number");
  assert.equal(saved.render.pdf_engine, "lualatex", "save: advanced engine");
  assert.equal(saved.readonly, true, "save: the artifact keeps its readonly metadata");
  assert.equal(readFileSync(books.editor_book.profilePath, "utf8").endsWith("\n"), true,
    "save: the artifact should keep a trailing newline");
  console.log("[EVIDENCE] save: profile.json holds every edited value");

  await openEditor(driver);
  assert.equal(await fieldValue(driver, byTestId("pdf-profile-page-width")), "152",
    "reopen: width should be the saved value");
  assert.equal(await fieldValue(driver, byTestId("pdf-profile-font-family")), "DejaVu Serif",
    "reopen: font should be the saved value");
  assert.equal(await fieldValue(driver, "#pdf-profile-isbn"), "978-0-00-000000-2",
    "reopen: ISBN should be the saved value");
  await press(driver, "pdf-profile-advanced-toggle");
  assert.equal(await fieldValue(driver, byTestId("pdf-profile-engine")), "lualatex",
    "reopen: engine should be the saved value");
  await press(driver, "pdf-profile-cancel");
  await waitEditorClosed(driver);
  console.log("[EVIDENCE] reopen: the saved values come back");

  // ---- 5. Cancel and Discard leave disk untouched ------------------------
  const savedHash = sha256(books.editor_book.profilePath);
  await openEditor(driver);
  await setInput(driver, By.css(byTestId("pdf-profile-page-width")), "155", "cancel width");
  await scrollEditorBody(driver, "bottom");
  await press(driver, "pdf-profile-cancel");
  await waitEditorClosed(driver);
  assert.equal(sha256(books.editor_book.profilePath), savedHash,
    "cancel: the artifact must stay byte-identical");

  await openEditor(driver);
  await setInput(driver, By.css(byTestId("pdf-profile-page-width")), "156", "discard width");
  await scrollEditorBody(driver, "bottom");
  await press(driver, "pdf-profile-discard");
  assert.equal(await fieldValue(driver, byTestId("pdf-profile-page-width")), "152",
    "discard: the draft should return to the loaded document");
  assert.equal((await driver.findElements(By.css(byTestId("pdf-profile-unsaved")))).length, 0,
    "discard: the unsaved badge should clear");
  assert.equal(await (await driver.findElement(By.css(byTestId("pdf-profile-save")))).isEnabled(), false,
    "discard: Save should disable again");
  await press(driver, "pdf-profile-cancel");
  await waitEditorClosed(driver);
  assert.equal(sha256(books.editor_book.profilePath), savedHash,
    "discard: the artifact must stay byte-identical");
  console.log("[EVIDENCE] cancel/discard: draft closed or reverted, disk unchanged");

  // ---- 6. Reset restores the profile defaults in the draft ---------------
  await openEditor(driver);
  await scrollEditorBody(driver, "bottom");
  await press(driver, "pdf-profile-reset");
  await waitFor(async () => (await fieldValue(driver, byTestId("pdf-profile-page-width"))) === "148",
    10000, "reset: width should return to the Bookbite default");
  assert.equal(await fieldValue(driver, byTestId("pdf-profile-font-family")), "Liberation Serif",
    "reset: font should return to the default");
  await assertDefaultTitlePage(driver, "reset");
  assert.equal((await driver.findElements(By.css(byTestId("pdf-profile-unsaved")))).length, 1,
    "reset: resetting is a dirty draft");
  await press(driver, "pdf-profile-cancel");
  await waitEditorClosed(driver);
  assert.equal(sha256(books.editor_book.profilePath), savedHash,
    "reset: cancel must leave the artifact untouched");
  console.log("[EVIDENCE] reset: defaults restored in the draft, disk unchanged");

  // ---- 7. Invalid measurement refused with the dialog open ---------------
  await openEditor(driver);
  await driver.executeScript(`
    const input = document.querySelector(arguments[0]);
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
    setter.call(input, "abc");
    input.dispatchEvent(new Event("input", { bubbles: true }));
  `, byTestId("pdf-profile-page-width"));
  await waitFor(async () => (await driver.executeScript(`
    const input = document.querySelector(arguments[0]);
    return input?.getAttribute("aria-invalid");
  `, byTestId("pdf-profile-page-width"))) === "true",
  10000, "invalid: the field should mark itself");
  assert.match(await bodyText(driver), /Use a number with a unit/,
    "invalid: the field should explain the expected shape");
  await scrollEditorBody(driver, "bottom");
  await press(driver, "pdf-profile-save");
  await driver.wait(until.elementLocated(By.css(byTestId("pdf-profile-problems"))), 15000,
    "invalid: the backend problems should be listed");
  const problems = await driver.executeScript(`
    const body = document.querySelector(arguments[0]);
    const problems = document.querySelector(arguments[1]);
    if (!body || !problems) return { outside: false, visible: false, bodyScroll: 0 };
    const box = problems.getBoundingClientRect();
    return {
      outside: !body.contains(problems),
      visible: box.top >= 0 && box.bottom <= window.innerHeight
        && box.left >= 0 && box.right <= window.innerWidth,
      bodyScroll: body.scrollTop,
    };
  `, byTestId("pdf-profile-editor-body"), byTestId("pdf-profile-problems"));
  assert.equal(problems.outside, true,
    "invalid: the problems must render in the fixed action bar, not the form body");
  assert.equal(problems.visible, true,
    "invalid: the problems must stay visible without scrolling the form");
  assert(problems.bodyScroll > 0,
    "invalid: the form body should still be scrolled while the problems stay pinned");
  assert.match(await (await driver.findElement(
    By.css(byTestId("pdf-profile-problems")))).getText(),
  /Page width must be a length/,
  "invalid: the problem should name the unreadable measurement");
  assert.equal((await driver.findElements(By.css(byTestId("pdf-profile-editor")))).length, 1,
    "invalid: the dialog must stay open");
  assert.equal(sha256(books.editor_book.profilePath), savedHash,
    "invalid: a refused save must not touch the artifact");
  await press(driver, "pdf-profile-cancel");
  await waitEditorClosed(driver);
  console.log("[EVIDENCE] invalid: backend refused, dialog stayed open, disk untouched");

  // ---- 8. Per-book isolation ---------------------------------------------
  await viewBook(driver, books.other_book);
  await openPdfProfileTab(driver);
  await openEditor(driver);
  assert.equal(await fieldValue(driver, byTestId("pdf-profile-page-width")), "148",
    "isolation: the other book should keep the profile default");
  await press(driver, "pdf-profile-cancel");
  await waitEditorClosed(driver);
  assert.equal(readProfile(books.editor_book).page.width, "152mm",
    "isolation: the first book's saved width must survive");
  await openPublicationSettings(driver);
  assert.match(await (await driver.findElement(
    By.css(byTestId("pdf-profile-selector-trigger")))).getText(),
  /Bookbite \(148mm x 210mm\)/,
  "isolation: the global profile should stay Bookbite");
  await closePublicationSettings(driver);
  console.log("[EVIDENCE] isolation: other book and global profile unchanged");

  // ---- 9. Editing is disabled during a run -------------------------------
  await setEpubOnly(driver);
  await viewBook(driver, books.editor_book);
  await openPdfProfileTab(driver);
  const editButton = await driver.findElement(By.css(byTestId("pdf-profile-edit-open")));
  assert(await editButton.isEnabled(), "running: the editor should start enabled");
  await press(driver, "generate-ebook");
  await waitFor(async () => {
    const button = await driver.findElement(By.css(byTestId("pdf-profile-edit-open")));
    return !(await button.isEnabled());
  }, 15000, "running: Edit PDF profile should be disabled while processing");
  await waitFor(async () => {
    const buttons = await driver.findElements(By.css(byTestId("generate-ebook")));
    return buttons.length > 0 && await buttons[0].isEnabled();
  }, 240000, "running: the publication did not finish");
  assert.equal(await (await driver.findElement(
    By.css(byTestId("pdf-profile-edit-open")))).isEnabled(), true,
  "running: Edit PDF profile should be enabled after the run");
  console.log("[EVIDENCE] running: editor disabled during the run, enabled afterwards");

  console.log(`[SUCCESS] PDF profile editor acceptance passed (workspace ${library})`);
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
}
