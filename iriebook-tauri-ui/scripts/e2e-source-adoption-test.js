#!/usr/bin/env node
// Native M2 source-change/explicit-adoption journey (bounded handoff scope).
//
// Round 1: rename + reorder + insertion + deletion in the real source file,
// explicit Refresh, explicit assignments (new chapter + reuse identity),
// read-only publication-order plan, order confirmation, adoption. Verifies
// durable truth: assignment order rules publication, deleted identity is
// retained with wording preserved, fresh insertions are empty with no
// acceptance, existing acceptance survives, and source text is never adopted
// as translation wording. Then edits the newly adopted empty chapter.
// Round 2: re-insert the deleted chapter in the source and restore its
// retained identity explicitly; verifies the restored wording appears exactly
// once, retention clears, and the plan's active/retained order display holds.
//
// Domain edge cases (splits/merges/duplicates/stale evidence) stay pinned in
// Rust suites and are deliberately not duplicated here.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition } from "./e2e-translation-creation.js";
import { refreshExternalChanges } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native adoption E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH. Missing: ${nativeDriver}`);
const temp = mkdtempSync("/tmp/opencode/source-adoption-");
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
const chaptersJson = path.join(translationState, "chapters.json");
const port = Number(process.env.ADOPTION_DRIVER_PORT || 9697);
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
const chapterButtons = By.css("nav[aria-label='Chapters in publication order'] button");
const button = text => By.xpath(`//button[normalize-space()='${text}']`);
const savedFact = By.css("[data-testid='editor-saved']");
const acceptedFact = By.css("[data-testid='editor-accepted']");
const retainedFact = By.css("[data-testid='editor-retained']");
const sourceStaleFact = By.css("[data-testid='editor-source-stale']");
const adoption = By.css("section[data-testid='editor-source-adoption']");
const assignmentSelect = index => By.css(`[data-testid='editor-source-assignment-${index}']`);
const planRegion = By.css("section[data-testid='editor-source-publication-order']");
const activeOrderItems = By.css("ol[data-testid='editor-source-active-order'] li");
const retainedOrderItems = By.css("ol[data-testid='editor-source-retained-order'] li");
const confirmCheckbox = By.xpath(`//label[normalize-space()='I confirm both the active and retained publication order']//input[@type='checkbox']`);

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
  try { return await driver.findElements(By.css("li[data-testid='book-item']")); }
  catch (error) { if (error.name === "StaleElementReferenceError") return []; throw error; }
}
async function selectValue(select) {
  return driver.executeScript("return arguments[0].value", select);
}
async function selectLabel(select) {
  return driver.executeScript("return arguments[0].options[arguments[0].selectedIndex].textContent", select);
}
async function chooseOption(select, value) {
  // Native <select> popups are not operable through WebKitWebDriver; drive the
  // element's own change event and verify the committed value on the select.
  await driver.executeScript(
    "const s=arguments[0]; s.value=arguments[1];"
    + "s.dispatchEvent(new Event('input',{bubbles:true}));"
    + "s.dispatchEvent(new Event('change',{bubbles:true}));", select, value);
  await driver.wait(async () => (await selectValue(select)) === value, 5000,
    `Assignment select did not take ${value}`);
}
async function visibleTranslationEditor() {
  const contents = await driver.findElements(By.css(".cm-content[aria-label='Translation Markdown']"));
  for (const content of contents) {
    try { if (await content.isDisplayed()) return content; } catch { /* Re-render; retry. */ }
  }
  return null;
}
async function typeIntoCodeMirror(content, text) {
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
async function typeChapterWording(chapterHeading, text) {
  await (await locate(chapterButton(chapterHeading))).click();
  await driver.wait(async () => (await visibleTranslationEditor()) !== null, 5000, "Translation editor did not become visible");
  await typeIntoCodeMirror(await visibleTranslationEditor(), text);
  await driver.wait(async () => (await (await locate(savedFact)).getText()).trim() === "Saved",
    15000, `Autosave never settled after editing ${chapterHeading}`);
}
async function readState() {
  const parsed = JSON.parse(readFileSync(chaptersJson, "utf8"));
  return { chapters: parsed.chapters ?? parsed, structure: parsed.source_structure ?? null };
}
const snapshotContent = hash => readFileSync(path.join(translationState, "snapshots", `${hash}.md`), "utf8");
// SHA-256 of the empty string: a fresh chapter's untouched working snapshot.
const EMPTY_SHA = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
async function textsOf(locator) {
  return Promise.all((await driver.findElements(locator)).map(item => item.getText()));
}
// Preview -> explicit assignments -> read-only plan -> assert displayed order
// -> confirm BOTH orders -> adopt -> the region closes.
async function adoptRound(assignments, planChecks) {
  await press(button("Preview refreshed source structure"));
  for (const { index } of assignments) await locate(assignmentSelect(index), 10000, `Assignment select ${index} missing`);
  for (const { index, value, expectLabel } of assignments) {
    const select = await locate(assignmentSelect(index));
    assert.equal(await selectValue(select), "", `Assignment ${index} was preselected`);
    await chooseOption(select, value);
    if (expectLabel) {
      assert.match(await selectLabel(select), expectLabel,
        `Assignment ${index} option label must identify the operation`);
    }
  }
  await press(button("Preview publication order"));
  await locate(planRegion, 10000, "Publication order plan did not appear");
  if (planChecks) await planChecks();
  const confirm = await locate(confirmCheckbox);
  assert.ok(!(await confirm.isSelected()), "Order confirmation must start unchecked");
  const adoptButton = await locate(button("Adopt explicitly assigned source structure"));
  assert.ok(!(await adoptButton.isEnabled()), "Adopt must be disabled before order confirmation");
  await confirm.click();
  await driver.wait(until.elementIsEnabled(adoptButton), 5000, "Adopt must enable after order confirmation");
  assert.ok(await adoptButton.isEnabled(), "Adopt must enable after order confirmation");
  await press(button("Adopt explicitly assigned source structure"));
  await driver.wait(async () => !(await driver.findElements(adoption)).length, 20000, "Adoption region did not close");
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

  // ---- Fixture: original with two chapters, edition with edited wording ---
  await createTranslationEdition(driver, { name: "Adoption Test", folder: "en", returnToBooks: false });
  await locate(workspace, 20000, "Bilingual editorial workspace did not open");

  await typeChapterWording("Chapter One", "Local wording for chapter one.");
  await (await locate(button("Accept chapter"))).click();
  await driver.wait(async () => (await (await locate(acceptedFact)).getText()).trim() === "Accepted",
    15000, "Chapter One acceptance fact did not update");
  await typeChapterWording("Chapter Two", "Local wording for chapter two.");
  assert.equal((await (await locate(acceptedFact)).getText()).trim(), "Not accepted", "Chapter Two must start unaccepted");
  const before = (await readState()).chapters;
  const ch1id = before[0].id;
  const ch2id = before[1].id;
  assert.equal(before[0].acceptances.length, 1, "Chapter One acceptance record missing before adoption");
  console.log("PASS 1: edition ready; chapter wording saved, chapter one accepted, identities captured");

  // ---- Round 1: rename + reorder + insertion + deletion in the source -----
  writeFileSync(original, "## Chapter Three\nThird source text.\n\n## Chapter One Renamed\nFirst source text changed.\n");
  await refreshExternalChanges(press);
  await locate(adoption, 15000, "Source adoption region did not appear after source change + Refresh");
  await locate(sourceStaleFact, 10000, "Source-stale fact missing after source change");
  await adoptRound([
    { index: 0, value: "new" },
    { index: 1, value: ch1id },
  ], async () => {
    const active = await textsOf(activeOrderItems);
    assert.equal(active.length, 2, "Plan must list both active chapters");
    assert.match(active[0], /1\. Chapter Three — New identity allocated/, "New section not first in the active plan");
    assert.match(active[1], /2\. Chapter One Renamed — /, "Renamed section missing from the active plan");
    assert.ok(active[1].includes(ch1id), "Active plan must show the reused identity UUID");
    const retained = await textsOf(retainedOrderItems);
    assert.deepEqual(retained, [ch2id], "Deleted identity must be displayed as retained");
  });
  console.log("PASS 2: rename/reorder/insert/delete adopted via explicit assignments and confirmed order");

  // ---- Durable round-1 truth ----------------------------------------------
  const state1 = await readState();
  const after1 = state1.chapters;
  const structure1 = state1.structure;
  assert.equal(after1.length, 3, "Adoption did not produce three chapters");
  const ch3newId = after1[0].id;
  assert.notEqual(ch3newId, ch1id);
  assert.deepEqual(after1.map(chapter => chapter.id), [ch3newId, ch1id, ch2id],
    "Active chapters must follow assignment order, retained identity last");
  assert.deepEqual(structure1.chapters.map(entry => entry.id), [ch3newId, ch1id],
    "Adopted source structure must record the active assignment order");
  assert.equal(structure1.chapters[1].heading, "Chapter One Renamed",
    "The renamed source heading must be recorded on the reused identity's structure entry");
  assert.deepEqual(structure1.retained.map(entry => entry.id), [ch2id],
    "Deleted identity must stay retained in the adopted structure");
  assert.equal(after1[0].working, EMPTY_SHA, "Fresh chapter must start with empty wording");
  assert.equal(after1[0].acceptances.length, 0, "Fresh chapter must have no acceptance");
  assert.equal(after1[1].acceptances.length, 1, "Adoption must preserve the existing acceptance record");
  const ch2WorkingBefore = after1[2].working;
  const canonical1 = readFileSync(manuscript, "utf8");
  const ch1At = canonical1.indexOf("Local wording for chapter one.");
  const ch2At = canonical1.indexOf("Local wording for chapter two.");
  assert.notEqual(ch1At, -1, "Retained-order canonical lost chapter one wording");
  assert.notEqual(ch2At, -1, "Retention lost chapter two wording");
  assert.ok(ch1At < ch2At, "Retained chapter must publish after active chapters");
  assert.ok(!canonical1.includes("Third source text"), "Source wording must not be adopted as translation");
  assert.ok(!canonical1.includes("First source text changed"), "Renamed source body must not be adopted as translation");
  console.log("PASS 3: disk truth - assignment order, retention, preserved acceptance, no source-wording adoption");

  // ---- Edit the newly adopted empty chapter --------------------------------
  const navLabels = (await Promise.all((await driver.findElements(chapterButtons)).map(buttonElement => buttonElement.getAttribute("aria-label"))))
    .filter(label => label !== "Metadata");
  assert.equal(navLabels.length, 3, `Expected three chapter buttons after adoption, found ${navLabels.length}`);
  assert.deepEqual(navLabels.sort(), ["Chapter One Renamed", "Chapter Three", "Chapter Two"].sort(),
    `Unexpected chapter buttons after adoption: ${JSON.stringify(navLabels)}`);
  // The adopted new chapter carries the observed section's heading.
  await (await locate(chapterButton("Chapter Three"))).click();
  await typeIntoCodeMirror(await visibleTranslationEditor(), "Wording for the newly adopted chapter.");
  await driver.wait(async () => (await (await locate(savedFact)).getText()).trim() === "Saved", 15000,
    "Newly adopted chapter edit did not settle");
  const editedWorking = (await readState()).chapters[0].working;
  assert.notEqual(editedWorking, EMPTY_SHA, "New chapter working snapshot did not advance past empty");
  assert.equal(snapshotContent(editedWorking), "Wording for the newly adopted chapter.", "New chapter wording not persisted");
  console.log("PASS 4: newly adopted empty chapter is editable and durable");

  // ---- Round 2: restore the retained identity from a re-insertion ---------
  writeFileSync(original, "## Chapter Three\nThird source text.\n\n## Chapter Two\nSecond source text.\n\n## Chapter One Renamed\nFirst source text changed.\n");
  await refreshExternalChanges(press);
  await locate(adoption, 15000, "Adoption region did not reappear for the restoration round");
  await adoptRound([
    { index: 0, value: ch3newId },
    { index: 1, value: ch2id, expectLabel: /Restore retained chapter identity/ },
    { index: 2, value: ch1id },
  ], async () => {
    const active = await textsOf(activeOrderItems);
    assert.equal(active.length, 3, "Plan must list all three active chapters");
    assert.match(active[0], /1\. Chapter Three — /);
    assert.match(active[1], /2\. Chapter Two — /);
    assert.match(active[2], /3\. Chapter One Renamed — /);
    assert.ok(active[0].includes(ch3newId) && active[1].includes(ch2id) && active[2].includes(ch1id),
      "Active plan must display the assigned identities");
    assert.equal((await driver.findElements(retainedOrderItems)).length, 0, "Nothing may remain retained in the plan");
  });
  console.log("PASS 5: retained identity restored explicitly in a second adoption round");

  // ---- Durable round-2 truth ----------------------------------------------
  const state2 = await readState();
  const after2 = state2.chapters;
  const structure2 = state2.structure;
  assert.deepEqual(after2.map(chapter => chapter.id), [ch3newId, ch2id, ch1id],
    "Restored publication order must match the confirmed plan");
  assert.deepEqual(structure2.chapters.map(entry => entry.id), [ch3newId, ch2id, ch1id],
    "Adopted structure must record the restoration order");
  assert.equal(structure2.chapters[1].heading, "Chapter Two",
    "The re-inserted heading must be recorded on the restored identity");
  assert.equal(structure2.retained.length, 0, "No identity may stay retained after restoration");
  assert.equal(after2[1].acceptances.length, 0, "Restored chapter must keep no acceptance");
  assert.equal(after2[1].working, ch2WorkingBefore,
    "Restoration must not rewrite the retained chapter's working snapshot");
  assert.equal(snapshotContent(after2[1].working), "Local wording for chapter two.",
    "Restored chapter must keep its preserved wording");
  assert.equal(after2[1].id, ch2id, "Restored chapter must keep its stable identity");
  const canonical2 = readFileSync(manuscript, "utf8");
  const order = [
    canonical2.indexOf("Wording for the newly adopted chapter."),
    canonical2.indexOf("Local wording for chapter two."),
    canonical2.indexOf("Local wording for chapter one."),
  ];
  for (const at of order) assert.notEqual(at, -1, "Canonical manuscript lost a chapter wording after restoration");
  assert.ok(order[0] < order[1] && order[1] < order[2], "Canonical order must follow the confirmed plan");
  assert.equal(canonical2.split("Local wording for chapter two.").length - 1, 1,
    "Restored wording must appear exactly once - no duplication on restoration");
  console.log("PASS 6: restoration kept identity/wording exactly once; canonical follows the confirmed order");

  // ---- UI facts after restoration ------------------------------------------
  await (await locate(chapterButton("Chapter Two"))).click();
  assert.equal((await driver.findElements(retainedFact)).length, 0, "Restored chapter must not show the retained fact");
  assert.equal((await (await locate(acceptedFact)).getText()).trim(), "Not accepted", "Restored chapter acceptance fact wrong");
  await (await locate(chapterButton("Chapter One Renamed"))).click();
  assert.equal((await (await locate(acceptedFact)).getText()).trim(), "Accepted", "Preserved acceptance fact lost after adoptions");
  console.log(`PASS: native source-change/adoption journey; fixtures retained at ${temp}`);
} finally {
  try { if (driver) await driver.quit(); }
  finally { for (const child of owned.reverse()) child.kill("SIGTERM"); }
}
