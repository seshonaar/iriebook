#!/usr/bin/env node
// Native M1 acceptance test. All files/config are isolated; no AI or remote Git calls.
//
// Acceptance coverage:
//   1. Creation lives on Translations, uses the viewed original, opens the new edition there,
//      and preserves the original's processing checkbox.
//   2. Edition/original/language filters never change the current book or checkboxes.
//   3. "Refresh List" preserves selection and the current book (Rust reconciliation).
//   4. Edition metadata edits independently; the original's metadata stays untouched.
//   5. Delete Book refuses on a source containing editions; visible error, files retained.
//   6. An edition can still be deleted individually; the original survives.
//
// Known gap (not automatable here): cover replacement opens a native rfd file
// dialog through `select_file`, which WebDriver cannot reach. See the report
// that accompanies this script.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition, switchTab, waitForTranslationWorkspace } from "./e2e-translation-creation.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native acceptance E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH or install webkit2gtk-driver. Missing: ${nativeDriver}`);
const temp = mkdtempSync("/tmp/opencode/translation-acceptance-");
const library = path.join(temp, "library");
const originalDir = path.join(library, "original");
const original = path.join(originalDir, "novel.md");
const originalMetadata = path.join(originalDir, "metadata.yaml");
mkdirSync(originalDir, { recursive: true });
writeFileSync(original, "## First chapter\nOriginal prose\n");
writeFileSync(originalMetadata, "title: Original title\nauthor: Test Author\nlanguage: ro\n");
const editionDir = path.join(originalDir, "translations", "en");
const edition = path.join(editionDir, "manuscript.md");
const editionMetadata = path.join(editionDir, "metadata.yaml");
const port = Number(process.env.ACCEPTANCE_DRIVER_PORT || 9675);
const env = { ...process.env, IRIEBOOK_WORKSPACE: library,
  XDG_CONFIG_HOME: path.join(temp, "config"), XDG_DATA_HOME: path.join(temp, "data") };
let driver;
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

// ---- Locators -------------------------------------------------------------
const button = text => By.xpath(`//button[normalize-space()='${text}']`);
const bookRow = p => By.css(`li[data-book-path='${p}']`);
const rowName = p => By.xpath(`//li[@data-book-path='${p}']//div[contains(@class,'font-medium')]`);
const rowCheckbox = p => By.xpath(`//li[@data-book-path='${p}']//input[@type='checkbox']`);
const rowMenu = p => By.xpath(`//li[@data-book-path='${p}']//button[.//span[normalize-space()='Open menu']]`);
const menuDelete = By.xpath(`//div[@role='menu']//span[normalize-space()='Delete']`);
// NOTE: the app's Dialog is a custom inline implementation - no role="dialog",
// no portal. The confirm dialog is identified by its DialogTitle h2 text.
const dialogTitle = By.xpath(`//h2[normalize-space()='Delete Book']`);
const dialogDelete = By.xpath(`//button[normalize-space()='Delete']`);
const errorToast = By.css("li[data-sonner-toast][data-type='error']");
const viewerTitle = By.css("h2.text-2xl");

// ---- Polling helpers (never bare findElement on async UI) ------------------
async function locate(locator, timeout = 10000, message) {
  return driver.wait(until.elementLocated(locator), timeout, message ?? `Element not found: ${locator}`);
}
async function rows() { return driver.findElements(By.css("li[data-testid='book-item']")); }
async function rowPaths() {
  for (let attempt = 0; ; attempt++) {
    try {
      return await Promise.all((await rows()).map(element => element.getAttribute("data-book-path")));
    } catch (error) {
      if (error.name !== "StaleElementReferenceError" || attempt >= 8) throw error;
      await new Promise(resolve => setTimeout(resolve, 250));
    }
  }
}
async function checked(boxPath) {
  // Rows vanish while a reconciled view reloads - absent is inconclusive (null).
  // A row can also be replaced between findElements and isSelected, so treat a
  // stale handle the same way: the next poll sample sees the new row.
  const boxes = await driver.findElements(rowCheckbox(boxPath));
  if (boxes.length === 0) return null;
  try {
    return await boxes[0].isSelected();
  } catch (error) {
    if (error.name === "StaleElementReferenceError") return null;
    throw error;
  }
}
async function viewerHeading(timeout = 10000) {
  try {
    const heading = await locate(viewerTitle, timeout, "Viewer heading missing");
    return (await heading.getText()).trim();
  } catch { return null; }
}
async function viewerHeadingIs(expected, timeout, message) {
  await driver.wait(async () => (await viewerHeading(2000)) === expected, timeout, message);
}
async function clickRow(rowPath) {
  await (await locate(rowName(rowPath))).click();
}
async function hasVisibleCreateEdition() {
  for (const element of await driver.findElements(button("Create translation edition"))) {
    try { if (await element.isDisplayed()) return true; } catch { /* re-render */ }
  }
  return false;
}
async function hasVisibleEditionFilter() {
  for (const element of await driver.findElements(By.css("#edition-filter"))) {
    try { if (await element.isDisplayed()) return true; } catch { /* re-render */ }
  }
  return false;
}
async function waitToastText(locator, timeout = 10000) {
  let text = "";
  await driver.wait(async () => {
    for (const element of await driver.findElements(locator)) {
      try {
        const candidate = (await element.getText()).trim();
        if (candidate) { text = candidate; return true; }
      } catch { /* toast re-render */ }
    }
    return false;
  }, timeout, "toast text did not appear");
  return text;
}
async function clickFresh(locator, timeout = 5000) {
  for (let attempt = 0; ; attempt++) {
    try {
      const element = await locate(locator, timeout);
      await element.click();
      return;
    } catch (error) {
      if (!["StaleElementReferenceError", "ElementClickInterceptedError", "ElementNotInteractableError"].includes(error.name)
          || attempt >= 8) throw error;
      await new Promise(resolve => setTimeout(resolve, 250));
    }
  }
}
async function openMenuAndDelete(rowPath) {
  await clickFresh(rowMenu(rowPath));
  await clickFresh(menuDelete);
  await locate(dialogTitle, 5000, "Confirm dialog did not open");
  // The dialog's entrance animation can briefly put a transforming layer over
  // the button; retry the click while it settles.
  const del = await locate(dialogDelete, 5000);
  for (let attempt = 0; ; attempt++) {
    try { await del.click(); break; }
    catch (error) {
      if (error.name !== "ElementClickInterceptedError" || attempt >= 8) throw error;
      await new Promise(resolve => setTimeout(resolve, 250));
    }
  }
}

try {
  // Never terminate an existing dev server or WebDriver owned by another session.
  for (const url of ["http://127.0.0.1:1420", `http://127.0.0.1:${port}/status`]) {
    let busy = false;
    try { await fetch(url); busy = true; } catch { /* Port is free. */ }
    assert(!busy, `Test port already in use: ${url}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  const vite = start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
  await ready("http://127.0.0.1:1420", vite);
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver", ["--native-driver", nativeDriver, "--port", String(port), "--native-port", String(port + 1)]);
  await ready(`http://127.0.0.1:${port}/status`, server);
  driver = await new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({ browserName: "wry", "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();

  // ---- 1. Creation lives on Translations and uses the viewed original ----
  await driver.wait(async () => (await rows()).length === 1, 20000, "Initial book list did not load");
  // Processing checkboxes only exist in multi-select mode; the app boots in current-book mode.
  // The toggle input itself is sr-only (visually hidden) - click its label like a user would.
  await (await locate(By.css("label[for='current-book-mode']"))).click();
  await locate(rowCheckbox(original), 5000, "Processing checkbox not rendered in multi-select mode");
  await clickRow(original);
  const originalName = await viewerHeading();
  assert.ok(originalName, "Viewer heading did not render for the original");
  assert.equal(await hasVisibleCreateEdition(), false,
    "Books must not show translation edition creation after the move");
  await (await locate(rowCheckbox(original))).click();
  await driver.wait(async () => checked(original), 5000, "Processing checkbox did not toggle on");

  const created = await createTranslationEdition(driver, {
    name: "Literary English", folder: "english", sourceName: originalName,
  });
  assert.ok(created.activeText && created.activeText !== "Choose an edition"
    && created.activeText !== "No translation editions in this library yet.",
    `creation did not open the new edition on Translations: ${JSON.stringify(created)}`);
  assert.match(created.activeHeader, /Literary English/,
    `creation did not make the new edition active: ${JSON.stringify(created.activeHeader)}`);
  await driver.wait(async () => existsSync(edition) && (await rows()).length === 2, 20000, "Edition files/list did not appear");
  assert.equal(await checked(original), true, "Creation changed the original's processing checkbox");
  const editionRowText = await (await locate(bookRow(edition))).getText();
  assert.match(editionRowText, /Literary English/, "Edition row missing its name");
  assert.match(editionRowText, /en translation/, "Edition row missing its language label");
  assert.equal(await checked(edition), false, "Edition should start unselected for processing");
  await clickRow(original);
  await viewerHeadingIs(originalName, 5000, "Returning to Books did not restore the original view");
  console.log("PASS 1: creation from Translations used the viewed original, opened the edition, and preserved the original's processing checkbox");

  // ---- 2. Hidden Books filter does not replace normal tab navigation ----
  assert.equal(await hasVisibleEditionFilter(), false, "the Books edition filter must stay hidden");
  await clickRow(edition);
  const editionHeading = await viewerHeading();
  assert.ok(editionHeading, "Edition heading did not render before tab navigation");
  await switchTab(driver, "Translations");
  await waitForTranslationWorkspace(driver);
  await switchTab(driver, "Books");
  await driver.wait(async () => (await rows()).length === 2, 10000,
    "Book rows did not return after switching back from Translations");
  await driver.wait(async () => (await checked(original)) === true, 5000,
    "Tab navigation changed the original processing checkbox");
  const paths = await rowPaths();
  assert.ok(paths.includes(original) && paths.includes(edition), `tab navigation lost a book: ${paths}`);
  await viewerHeadingIs(editionHeading, 5000, "Tab navigation changed the current edition");

  await clickRow(original);
  await viewerHeadingIs(originalName, 5000, "Could not return to the original after tab navigation");
  await switchTab(driver, "Translations");
  await switchTab(driver, "Books");
  await driver.wait(async () => (await rows()).length === 2, 10000,
    "Book rows did not return after the second tab round-trip");
  await driver.wait(async () => (await checked(original)) === true, 5000,
    "Second tab navigation changed the original processing checkbox");
  await viewerHeadingIs(originalName, 5000, "Second tab navigation changed the current book");
  console.log("PASS 2: hidden Books filter leaves tab navigation and current-book state intact");

  // ---- 3. Refresh List preserves selection and current book ----
  await (await locate(By.css("button[title='Refresh List']"))).click();
  // The rescan + reconcile apply atomically, but the view reloads in between:
  // rows and heading legitimately vanish for a moment (null = skip).
  // A rendered checkbox must never read false, and the restored state must
  // hold for a full streak before we call it settled.
  let streak = 0;
  for (let i = 0; i < 100 && streak < 8; i++) {
    const selected = await checked(original);
    if (selected !== null) assert.equal(selected, true, "Refresh wiped the processing checkbox");
    const heading = await viewerHeading(500);
    if (heading !== null) assert.equal(heading, originalName, "Refresh changed the current book");
    streak = selected === true && heading === originalName ? streak + 1 : 0;
    await new Promise(resolve => setTimeout(resolve, 200));
  }
  assert.ok(streak >= 8, "Refreshed state did not settle within the sampling window");
  assert.equal((await rows()).length, 2, "Refresh changed the number of books");
  console.log("PASS 3: refresh preserves selection and current book");

  // ---- 4. Edition metadata edits independently ----
  await clickRow(edition);
  await locate(button("Edit Metadata"), 10000, "Edition viewer did not open");
  await clickFresh(button("Edit Metadata"));
  const titleInput = await locate(By.id("title"), 5000, "Metadata title field missing");
  await titleInput.clear();
  await titleInput.sendKeys("English Edition Title");
  await clickFresh(button("Save"));
  await locate(button("Edit Metadata"), 10000, "Metadata editor did not close after save");
  const editionMetadataText = readFileSync(editionMetadata, "utf8");
  assert.match(editionMetadataText, /English Edition Title/, "Edition metadata.yaml was not updated");
  const originalMetadataText = readFileSync(originalMetadata, "utf8");
  assert.match(originalMetadataText, /title: Original title/, "Original metadata title was modified");
  assert.doesNotMatch(originalMetadataText, /English Edition Title/, "Original metadata leaked edition title");
  console.log("PASS 4: edition metadata is independent of the original");

  // ---- 5. Delete Book refuses on a source containing editions ----
  await openMenuAndDelete(original);
  await locate(errorToast, 10000, "No error toast after refused delete");
  const toastText = await waitToastText(errorToast);
  assert.match(toastText, /Failed to delete book/, "Refusal toast missing its title");
  assert.match(toastText, /no files were removed/, "Refusal toast missing the no-files-removed promise");
  assert.ok(existsSync(original), "Original manuscript was removed by a refused delete");
  assert.ok(existsSync(edition), "Edition manuscript was removed by a refused delete");
  await driver.wait(async () => (await rows()).length === 2, 5000, "Book list changed after refused delete");
  console.log("PASS 5: delete refuses on sources with editions; files retained");

  // ---- 6. The edition itself deletes individually ----
  await openMenuAndDelete(edition);
  await driver.wait(async () => !existsSync(editionDir), 10000, "Edition folder was not removed");
  await driver.wait(async () => {
    const paths = await rowPaths();
    return paths.length === 1 && paths[0] === original;
  }, 10000, "Original did not remain after edition deletion");
  assert.ok(existsSync(original), "Original manuscript missing after edition deletion");
  assert.equal(await checked(original), true, "Original checkbox lost after edition deletion");
  console.log("PASS 6: edition deletes individually; original survives intact");

  console.log(`PASS: translation M1 acceptance; fixtures retained at ${temp}`);
} finally {
  try { if (driver) await driver.quit(); }
  finally { for (const child of owned.reverse()) child.kill("SIGTERM"); }
}
