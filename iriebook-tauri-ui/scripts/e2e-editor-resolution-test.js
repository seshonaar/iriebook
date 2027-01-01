#!/usr/bin/env node
// Native M2 external-edit resolution journey (bounded P2 handoff scope).
//
// Exercises the real WebKit editing path against the mounted Translations
// bilingual surface: type local wording (autosave settle), externally modify
// the canonical manuscript on disk, explicitly Refresh, resolve one chapter to
// the local checkpoint wording and another through the manual CodeMirror field,
// then verify durable disk truth: canonical bytes, preserved immutable review
// evidence, and no acceptance added by resolution.
//
// Deliberately NOT covered here (pinned at lower levels): stale-review
// invalidation, ordering/ack races, recovery prompts. See the handoff report.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition } from "./e2e-translation-creation.js";
import { chooseSelectOption } from "./e2e-controls.js";
import { refreshExternalChanges } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native editor E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH. Missing: ${nativeDriver}`);
const temp = mkdtempSync("/tmp/opencode/editor-resolution-");
const library = path.join(temp, "library");
const originalDir = path.join(library, "original");
const original = path.join(originalDir, "novel.md");
mkdirSync(originalDir, { recursive: true });
writeFileSync(original, "## Chapter One\nFirst source text.\n\n## Chapter Two\nSecond source text.\n");
writeFileSync(path.join(originalDir, "metadata.yaml"), "title: Original title\nauthor: Test Author\nlanguage: ro\n");
const editionDir = path.join(originalDir, "translations", "en");
const editionBookPath = path.join(editionDir, "manuscript.md");
const manuscript = path.join(editionDir, "manuscript.md");
const translationState = path.join(editionDir, ".iriebook", "translation");
const port = Number(process.env.RESOLUTION_DRIVER_PORT || 9695);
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
const workspace = By.css("section[aria-label='Bilingual editorial workspace']");
const chapterButton = text => By.xpath(`//nav[@aria-label='Chapters in publication order']//button[@aria-label='${text}']`);
const button = text => By.xpath(`//button[normalize-space()='${text}']`);
const savedFact = By.css("[data-testid='editor-saved']");
const acceptedFact = By.css("[data-testid='editor-accepted']");
const rowName = p => By.xpath(`//li[@data-book-path='${p}']//div[contains(@class,'font-medium')]`);
const review = By.css("section[data-testid='editor-review-pending']");
const alert = By.css("p[role='alert']");
const visibleTranslationEditors = async () => {
  let contents = [];
  try { contents = await driver.findElements(By.css(".cm-content[aria-label='Translation Markdown']")); }
  catch (error) { if (error.name === "StaleElementReferenceError") return []; throw error; }
  const visible = [];
  for (const content of contents) {
    try { if (await content.isDisplayed()) visible.push(content); }
    catch { /* Stale mid-check: the widget tree re-rendered; skip. */ }
  }
  return visible;
};

// ---- Helpers --------------------------------------------------------------
async function locate(locator, timeout = 10000, message) {
  return driver.wait(until.elementLocated(locator), timeout, message ?? `Element not found: ${locator}`);
}
async function press(locator, timeout = 15000, message) {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      for (const element of await driver.findElements(locator)) {
        try {
          if (!(await element.isDisplayed())) continue;
          await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
          await driver.wait(until.elementIsVisible(element), 2000);
          await driver.wait(until.elementIsEnabled(element), 2000);
          try {
            await element.click();
          } catch (error) {
            if (!String(error.name).includes("ElementClickIntercepted")
              && !String(error.name).includes("ElementNotInteractable")) throw error;
            await new Promise(resolve => setTimeout(resolve, 200));
            await driver.executeScript("arguments[0].click();", element);
          }
          return element;
        } catch (error) {
          lastError = error;
          if (!String(error.name).includes("StaleElementReference")
            && !String(error.name).includes("NoSuchElement")
            && error.name !== "TimeoutError") throw error;
        }
      }
    } catch (error) {
      lastError = error;
      if (!String(error.name).includes("StaleElementReference") && !String(error.name).includes("NoSuchElement")) throw error;
    }
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw lastError ?? new Error(message ?? `Element not found: ${locator}`);
}
async function rows() {
  // The list re-renders during reconcile; a mid-find stale element means retry.
  try { return await driver.findElements(By.css("li[data-testid='book-item']")); }
  catch (error) { if (error.name === "StaleElementReferenceError") return []; throw error; }
}
async function typeIntoCodeMirror(content, text) {
  // Real WebKit editing path: bring the editor into view, wait until it is
  // interactable, then use trusted click for focus and trusted keys.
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
async function cmText(content) { return (await content.getText()).trim(); }
async function waitSavedFact(text, timeout = 15000) {
  await driver.wait(async () => (await (await locate(savedFact)).getText()).trim() === text, timeout, `Save fact never became "${text}"`);
}

try {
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

  // ---- Fixture: an original with two H2 chapters, one edition -------------
  await createTranslationEdition(driver, { name: "Resolution Test", folder: "en", returnToBooks: false });
  await locate(workspace, 20000, "Bilingual editorial workspace did not open");
  await locate(chapterButton("Chapter One"), 10000, "Source chapters missing from the editor");
  assert.ok(!(await driver.findElements(review)).length, "Review region must not exist before Refresh");
  console.log("PASS 1: editor opens on the edition with source chapter structure");

  // ---- Local edit through the real CodeMirror path, autosave settles -----
  await (await locate(chapterButton("Chapter One"))).click();
  const editors = await visibleTranslationEditors();
  assert.equal(editors.length, 1, `Expected one visible translation editor, found ${editors.length}`);
  await typeIntoCodeMirror(editors[0], "Local wording for chapter one.");
  await waitSavedFact("Saved");
  console.log("PASS 2: typed local wording settled through autosave");

  // ---- Competing external canonical revision ------------------------------
  writeFileSync(manuscript, "## Chapter One\nExternal canonical wording for chapter one.\n\n## Chapter Two\nExternal canonical wording for chapter two.\n");
  await refreshExternalChanges(press);
  await locate(review, 15000, "Review region did not appear after external edit + Refresh");
  const reviewElement = await locate(review);
  const fieldsets = await reviewElement.findElements(By.css("ol li fieldset"));
  assert.equal(fieldsets.length, 2, `Expected two observed chapter fieldsets, found ${fieldsets.length}`);
  const legends = await Promise.all((await reviewElement.findElements(By.css("ol li fieldset legend"))).map(legend => legend.getText()));
  assert.match(legends[0], /Chapter One/, "First observed chapter is not Chapter One");
  assert.match(legends[1], /Chapter Two/, "Second observed chapter is not Chapter Two");
  assert.match(await (await locate(By.xpath("//section[@data-testid='editor-review-pending']//h4[normalize-space()='External translation observation']/following-sibling::pre[1]"))).getText(),
    /External canonical wording/, "External manuscript observation missing from review");
  console.log("PASS 3: Refresh captured the competing revision with both observed chapters");

  // ---- Incomplete resolution is refused; the form survives ----------------
  const choiceSelectors = index => By.css(
    `section[data-testid='editor-review-pending'] ol li:nth-child(${index + 1}) button[role='combobox']`);
  const triggers = await driver.findElements(By.css(
    "section[data-testid='editor-review-pending'] ol li button[role='combobox']"));
  assert.equal(triggers.length, 2, "Expected one wording choice per observed chapter");
  await chooseSelectOption(driver, choiceSelectors(0), "Local checkpoint wording",
    "wording choice for chapter one");
  await (await locate(button("Save explicit chapter resolution"))).click();
  await locate(alert, 10000, "Incomplete resolution produced no visible error");
  assert.ok((await (await locate(alert)).getText()).length > 0, "Refusal error was empty");
  assert.ok(await (await locate(review)).isDisplayed(), "Review form did not survive the refused resolution");
  console.log("PASS 4: incomplete resolution refused visibly, evidence and form preserved");

  // ---- Complete: manual WebKit-typed wording for chapter two --------------
  await chooseSelectOption(driver, choiceSelectors(1), "Assign external or manual wording",
    "wording choice for chapter two");
  const manual = await locate(By.css("section[aria-label='External or manual chapter wording'] .cm-content"), 10000,
    "Manual wording editor did not appear");
  await typeIntoCodeMirror(manual, "Manually assigned wording for chapter two.");
  const saveResolution = await locate(button("Save explicit chapter resolution"));
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", saveResolution);
  await driver.wait(until.elementIsVisible(saveResolution), 5000, "Save explicit chapter resolution never became visible");
  await driver.wait(until.elementIsEnabled(saveResolution), 5000, "Save explicit chapter resolution never became enabled");
  await saveResolution.click();
  try {
    await driver.wait(async () => !(await driver.findElements(review)).length, 15000, "Review region did not close after resolution");
  } catch (error) {
    const alerts = await driver.findElements(alert);
    const alertText = alerts.length ? await alerts[0].getText() : "(no alert)";
    console.log("RESOLVE-DEBUG alert:", JSON.stringify(alertText));
    throw error;
  }
  await driver.wait(async () => {
    for (const element of await driver.findElements(alert)) {
      try { if (await element.isDisplayed() && (await element.getText()).trim()) return false; } catch { /* re-render */ }
    }
    return true;
  }, 10000, "Resolution error was not cleared on success");
  console.log("PASS 5: explicit resolution accepted both choices and closed the review");

  // ---- Durable disk truth --------------------------------------------------
  const canonical = readFileSync(manuscript, "utf8");
  const localAt = canonical.indexOf("Local wording for chapter one.");
  const manualAt = canonical.indexOf("Manually assigned wording for chapter two.");
  assert.notEqual(localAt, -1, "Canonical manuscript lost the local checkpoint wording");
  assert.notEqual(manualAt, -1, "Canonical manuscript lost the manually assigned wording");
  assert.ok(localAt < manualAt, "Canonical manuscript is not in observed chapter order");
  assert.ok(!canonical.includes("External canonical wording"), "Canonical manuscript adopted unassigned external wording");
  const localTranslation = path.join(editionDir, ".iriebook", "local", "translation");
  const reviewsDir = path.join(localTranslation, "refresh-reviews");
  const reviewFiles = readdirSync(reviewsDir).filter(name => name.endsWith(".json"));
  assert.ok(reviewFiles.length >= 1, "Immutable refresh review evidence missing");
  const snapshotDirs = [path.join(translationState, "snapshots"), path.join(localTranslation, "snapshots")];
  const evidence = reviewFiles.map(name => readFileSync(path.join(reviewsDir, name), "utf8")).join("\n");
  const hashes = [...new Set(evidence.match(/\b[0-9a-f]{64}\b/g) || [])];
  for (const hash of hashes) {
    assert.ok(snapshotDirs.some(dir => existsSync(path.join(dir, `${hash}.md`))), `Review snapshot missing: ${hash}`);
  }
  const externalSnapshot = hashes.flatMap(hash => snapshotDirs.map(dir => path.join(dir, `${hash}.md`)))
    .filter(file => existsSync(file)).map(file => readFileSync(file, "utf8"))
    .find(content => content.includes("External canonical wording"));
  assert.ok(externalSnapshot, "Competing external wording was not preserved as immutable evidence");
  const chapters = JSON.parse(readFileSync(path.join(translationState, "chapters.json"), "utf8"));
  const chapterStates = chapters.chapters ?? chapters;
  for (const chapter of chapterStates) {
    const acceptances = chapter.acceptances ?? [];
    assert.equal(acceptances.length, 0, "Resolution must not add acceptance records");
  }
  assert.equal(await (await locate(acceptedFact)).getText(), "Not accepted", "UI claims acceptance after resolution");
  const reloaded = await visibleTranslationEditors();
  assert.equal(reloaded.length, 1, "Expected exactly one visible translation editor after reload");
  assert.match(await cmText(reloaded[0]), /Local wording for chapter one/, "Editor widget did not reload resolved wording");
  console.log("PASS 6: canonical bytes, preserved competing evidence, and no-acceptance verified on disk");

  console.log(`PASS: native external-edit resolution journey; fixtures retained at ${temp}`);
} finally {
  try { if (driver) await driver.quit(); }
  finally { for (const child of owned.reverse()) child.kill("SIGTERM"); }
}
