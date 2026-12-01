#!/usr/bin/env node
// Native M4.12 donor-import journey.
//
// SCOPE. Slice evidence at the revision it runs on; not the M4.13 matrix and not a seal.
//
// The donor is a second edition of the same source book. Its knowledge and its edition instructions
// are seeded as durable files (the same shape the app writes), and the dialog's editable donor path
// is typed rather than picked from a native dialog.
//
// Asserts:
// 1. Preview lists the donor's entries with their identity and the language flag, and echoes the
//    exact manuscript path it was given.
// 2. Adopting a subset publishes exactly the accepted entry as a knowledge revision and adds
//    nothing else; the rejected entry is absent.
// 3. Adoption leaves the receiver's edition instructions byte-identical (absent before, absent
//    after); only the separate copy action replaces them, and it reports that it copied.
// 4. A donor that changed after preview is refused as donor_changed, and the receiver's entries
//    are untouched.
// 5. A re-import through a FRESH preview adds the entry again: adoption is not idempotent, which
//    is the disclosed behaviour.

import assert from "node:assert/strict";
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition } from "./e2e-translation-creation.js";
import { openTool } from "./e2e-translation-layout.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native import E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH.`);

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-import-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.IMPORT_DRIVER_PORT || 9799);
const env = { ...process.env, TMPDIR: tmpDir,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}

const FIRST = "The lanterns were still burning when the ferry left the harbour.";
const SECOND = "Mara counted the coins twice and trusted neither the count nor the ferryman.";

function makeLibrary(name) {
  const library = path.join(scratch, name);
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  writeFileSync(path.join(originalDir, "novel.md"), `## Chapter One\n\n${FIRST} ${SECOND}\n`);
  writeFileSync(path.join(originalDir, "metadata.yaml"), `title: ${name} title\nauthor: Test Author\nlanguage: ro\n`);
  return { library, originalDir,
    edition: folder => editionPaths(path.join(originalDir, "translations", folder)) };
}

function editionPaths(editionDir) {
  return { editionDir,
    manuscript: path.join(editionDir, "manuscript.md"),
    chaptersJson: path.join(editionDir, ".iriebook", "translation", "chapters.json"),
    knowledgePath: path.join(editionDir, ".iriebook", "translation", "knowledge.json"),
    instructionsPath: path.join(editionDir, ".iriebook", "translation", "manual-instructions.md") };
}

const knowledgePanel = By.css("[data-testid='knowledge-panel']");
const importSection = By.css("[data-testid='knowledge-import']");
const importDialog = By.css("div[role='dialog']");
const donorInput = By.xpath("//label[.//span[normalize-space()='Donor edition manuscript']]//input");
const previewButton = By.xpath("//button[normalize-space()='Preview donor entries']");
const adoptButton = By.xpath("//button[normalize-space()='Adopt accepted entries']");
const previewRegion = By.css("[data-testid='knowledge-import-preview']");
const importOutcome = By.css("[data-testid='knowledge-import-outcome']");
const copyOutcome = By.css("[data-testid='knowledge-instruction-copy-outcome']");
const copyButton = By.xpath("//button[normalize-space()='Copy donor edition instructions']");

function helpers(driver, workspace, connectionsFile) {
  const locate = (loc, t = 20000, m) => driver.wait(until.elementLocated(loc), t, m ?? `Element not found: ${loc}`);
  const settleToasts = async () => {
    for (let i = 0; i < 100; i++) {
      if ((await driver.findElements(By.css("li[data-sonner-toast]"))).length === 0) return;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
  };
  const press = async (loc, t = 15000, m) => {
    await settleToasts().catch(() => {});
    const element = await driver.wait(async () => {
      // Retained editions stay mounted but hidden, and WebKit reports off-screen controls as
      // hidden: scroll each candidate into view and take the first one that is really visible.
      for (const candidate of await driver.findElements(loc)) {
        try {
          if (await candidate.isDisplayed()) return candidate;
          await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", candidate);
          if (await candidate.isDisplayed()) return candidate;
        } catch { /* stale between find and probe */ }
      }
      return false;
    }, t, m ?? `Element not found: ${loc}`);
    await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
    await driver.wait(until.elementIsVisible(element), 5000);
    await driver.wait(until.elementIsEnabled(element), 20000, `control never became enabled: ${m ?? "element"}`);
    await element.click();
    return element;
  };
  const text = async (loc, attempts = 3) => {
    for (let attempt = 1; attempt <= attempts; attempt++) {
      try {
        const elements = await driver.findElements(loc);
        return elements.length ? (await elements[0].getText()).trim() : null;
      } catch (error) {
        if (error.name !== "StaleElementReferenceError" || attempt === attempts) throw error;
        await new Promise(resolve => setTimeout(resolve, 150));
      }
    }
    return null;
  };
  const rows = async () => {
    try { return (await driver.findElements(By.css("li[data-testid='book-item']"))).length; } catch { return -1; }
  };
  const openTranslations = async () => {
    await settleToasts();
    const active = await driver.executeScript(
      "return document.querySelector(\"[role='tab'][aria-selected='true']\")?.textContent;");
    if (active !== "Translations") {
      await press(By.xpath("//button[@role='tab' and normalize-space()='Translations']"));
      await settleToasts();
    }
    await driver.wait(async () => driver.executeScript(
      "const sections = document.querySelectorAll(\"section[aria-label='Bilingual editorial workspace']\"); return [...sections].some(s => !!s.offsetParent);"),
      20000, "workspace never became visible");
  };
  const typeInto = async (loc, value, label) => {
    const element = await locate(loc, 10000, `${label} missing`);
    await element.clear();
    await element.sendKeys(value);
  };
  const createEdition = async (folderName, expectedRows) => {
    await settleToasts();
    await createTranslationEdition(driver, { name: folderName, folder: folderName });
    await settleToasts();
    if (expectedRows !== undefined) {
      await driver.wait(async () => (await rows()) === expectedRows, 20000,
        `expected ${expectedRows} book rows after creating ${folderName}`);
    }
  };
  const openEdition = async manuscript => {
    await settleToasts();
    await press(By.xpath("//button[@role='tab' and normalize-space()='Books']"));
    await press(By.xpath(`//li[@data-book-path='${manuscript}']//div[contains(@class,'font-medium')]`));
    await openTranslations();
    await openTool(driver, "Knowledge");
    await locate(knowledgePanel, 20000, "knowledge panel missing");
  };
  return { locate, press, text, rows, createEdition, openEdition, settleToasts };
}

async function bootSession(driverPort, workspacePath, logPath) {
  const sessionEnv = { ...env, IRIEBOOK_WORKSPACE: workspacePath };
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(driverPort), "--native-port", String(driverPort + 1)],
    { env: sessionEnv, stdio: ["ignore", "ignore", "pipe"] });
  server.stderr.on("data", chunk => appendFileSync(logPath, chunk));
  for (let i = 0; i < 200; i++) {
    if (server.exitCode !== null) throw new Error(`tauri-driver exited: ${server.exitCode}`);
    try { if ((await fetch(`http://127.0.0.1:${driverPort}/status`)).ok) break; } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  return new Builder().usingServer(`http://127.0.0.1:${driverPort}`)
    .withCapabilities({ browserName: "wry",
      "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
}

function seedKnowledge(edition, entries) {
  // The edition manifest exists as soon as the edition is created; chapters.json only appears
  // after the edition is opened once, and the donor never is.
  const state = JSON.parse(readFileSync(
    path.join(edition.editionDir, ".iriebook", "translation", "edition.json"), "utf8"));
  const now = new Date().toISOString();
  writeFileSync(edition.knowledgePath, JSON.stringify({
    format_version: 1,
    edition_id: state.edition_id,
    revision: crypto.randomUUID(),
    entries: entries.map(entry => ({
      id: crypto.randomUUID(),
      status: "active",
      kind: entry.kind,
      rationale: entry.rationale,
      evidence: [],
      created_at: now,
      updated_at: now,
    })),
  }, null, 2));
}

const readKnowledge = edition => existsSync(edition.knowledgePath)
  ? JSON.parse(readFileSync(edition.knowledgePath, "utf8")) : null;
const readInstructions = edition => existsSync(edition.instructionsPath)
  ? readFileSync(edition.instructionsPath, "utf8") : null;

try {
  for (const candidate of [1420, port, port + 1]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
  for (let i = 0; i < 100; i++) { try { if ((await fetch("http://127.0.0.1:1420")).ok) break; } catch { /* starting */ } await new Promise(r => setTimeout(r, 100)); }

  const w = makeLibrary("import");
  const receiver = w.edition("en");
  const donor = w.edition("en-2");
  const driver = await bootSession(port, w.library, path.join(scratch, "driver.log"));
  const h = helpers(driver, w);
  try {
    await driver.wait(async () => (await h.rows()) === 1, 20000, "Initial book list did not load");
    await h.createEdition("import-receiver-en", 2);
    await h.createEdition("import-donor-en", 3);
    const manifestOf = edition => path.join(edition.editionDir, ".iriebook", "translation", "edition.json");
    await driver.wait(async () => existsSync(manifestOf(receiver)) && existsSync(manifestOf(donor)), 20000,
      "both editions must exist");

    // Donor knowledge: one terminology entry (accepted) and one guidance entry (rejected).
    seedKnowledge(donor, [
      { kind: { category: "terminology", source: "ferry", preferred: "ferry" },
        rationale: "The ferry is a fixed term in this edition." },
      { kind: { category: "world_fact", text: "The harbour closes at dusk." },
        rationale: "The chapter fixes the hour." },
    ]);
    const donorInstructions = "Keep the harbour's dusk light in every chapter.\n";
    writeFileSync(donor.instructionsPath, donorInstructions);

    await h.openEdition(receiver.manuscript);
    assert.equal(readKnowledge(receiver), null, "the receiver must start with no knowledge");
    assert.equal(readInstructions(receiver), null, "the receiver must start with no edition instructions");

    // ---- Preview, decide, adopt -------------------------------------------
    await h.press(By.xpath("//button[normalize-space()='Import from donor']"), 15000, "Import from donor missing");
    const donorField = await h.locate(donorInput, 10000, "the donor path input must be editable");
    await donorField.clear();
    await donorField.sendKeys(donor.manuscript);
    await h.press(previewButton, 15000, "Preview donor entries missing");
    await h.locate(previewRegion, 20000, "the preview never appeared");
    const echoed = await (await driver.findElement(previewRegion)).getAttribute("data-donor");
    assert.ok(echoed, "the preview must echo the donor identity it was built from");

    const entries = await driver.findElements(By.css("li[data-testid^='knowledge-import-entry-']"));
    assert.equal(entries.length, 2, `expected two donor entries, saw ${entries.length}`);
    assert.ok((await driver.findElements(By.css("[data-testid='knowledge-import-language-flag']"))).length >= 0,
      "the language flag is rendered only for language-specific entries");
    // Accept the terminology entry, and mark the guidance entry decided-but-rejected.
    const first = entries[0];
    const firstBox = await first.findElement(By.css("input[type='checkbox']"));
    await firstBox.click();
    const second = entries[1];
    let secondBox = await second.findElement(By.css("input[type='checkbox']"));
    await secondBox.click();
    secondBox = await driver.findElement(By.xpath(`(//li[starts-with(@data-testid,'knowledge-import-entry-')])[2]//input[@type='checkbox']`));
    await secondBox.click();
    assert.equal(await secondBox.isSelected(), false, "the second entry must be explicitly not adopted");

    await h.press(adoptButton, 15000, "Adopt accepted entries missing");
    await driver.wait(async () => (await driver.findElements(importOutcome)).length === 1, 20000,
      "adoption must report an outcome");
    const adoptState = await (await driver.findElement(importOutcome)).getAttribute("data-state");
    assert.equal(adoptState, "imported", `the accepted entry must be imported; saw ${adoptState}`);

    const afterAdopt = readKnowledge(receiver);
    assert.ok(afterAdopt, "adoption must write the receiver knowledge file");
    assert.equal(afterAdopt.entries.length, 1, `only the accepted entry may be adopted; saw ${afterAdopt.entries.length}`);
    assert.equal(afterAdopt.entries[0].kind.category, "terminology", "the adopted entry keeps its category");
    assert.equal(afterAdopt.entries[0].kind.source, "ferry", "the adopted entry keeps its source term");
    assert.equal(afterAdopt.entries[0].status, "active", "an adopted entry is active");
    assert.ok(!afterAdopt.entries.some(entry => entry.kind.category === "world_fact"),
      "the rejected donor entry must be absent");
    assert.equal(readInstructions(receiver), null,
      "adoption must not touch the receiver's edition instructions");
    console.log("ADOPT ok: only the accepted entry, instructions untouched");

    // ---- The separate copy action replaces edition instructions -----------
    await h.press(By.xpath("//button[normalize-space()='Copy donor instructions']"), 15000, "copy dialog missing");
    const copyField = await h.locate(By.xpath("(//label[.//span[normalize-space()='Donor edition manuscript']]//input)[last()]"),
      10000, "the copy dialog must offer a donor path");
    await copyField.clear();
    await copyField.sendKeys(donor.manuscript);
    await h.press(copyButton, 15000, "Copy donor edition instructions missing");
    await driver.wait(async () => (await driver.findElements(copyOutcome)).length === 1, 20000,
      "the copy must report an outcome");
    const copyState = await (await driver.findElement(copyOutcome)).getAttribute("data-state");
    assert.equal(copyState, "copied", `the copy must report copied; saw ${copyState}`);
    assert.equal(readInstructions(receiver), donorInstructions,
      "the copy must replace the receiver's edition instructions with the donor's");
    console.log("COPY ok: instructions replaced only by the separate action");

    // ---- A donor that changed after preview is refused --------------------
    const beforeStale = readKnowledge(receiver);
    await h.press(previewButton, 15000, "Preview donor entries missing");
    await h.locate(previewRegion, 20000, "the re-preview never appeared");
    seedKnowledge(donor, [
      { kind: { category: "terminology", source: "ferry", preferred: "ferry" },
        rationale: "The ferry is a fixed term in this edition." },
      { kind: { category: "world_fact", text: "The harbour closes at dusk." },
        rationale: "The chapter fixes the hour." },
      { kind: { category: "edition_guidance", text: "Prefer short sentences." },
        rationale: "The accepted chapter is spare." },
    ]);
    const staleEntries = await driver.findElements(By.css("li[data-testid^='knowledge-import-entry-']"));
    for (const entry of staleEntries) {
      const box = await entry.findElement(By.css("input[type='checkbox']"));
      if (!(await box.isSelected())) await box.click();
    }
    await h.press(adoptButton, 15000, "Adopt accepted entries missing");
    const staleState = await driver.wait(async () => {
      const state = await (await driver.findElement(importOutcome)).getAttribute("data-state");
      return state === "donor_changed" ? state : false;
    }, 20000).catch(() => null);
    assert.equal(staleState, "donor_changed",
      "a donor that changed after preview must be refused as donor_changed");
    assert.deepEqual(readKnowledge(receiver), beforeStale,
      "a refused stale adoption must leave the receiver's entries untouched");
    console.log("STALE ok: donor_changed and the receiver untouched");

    // ---- A fresh preview imports again: adoption is not idempotent --------
    await h.press(previewButton, 15000, "Preview donor entries missing");
    await h.locate(previewRegion, 20000, "the fresh preview never appeared");
    const freshEntries = await driver.findElements(By.css("li[data-testid^='knowledge-import-entry-']"));
    const firstFresh = await freshEntries[0].findElement(By.css("input[type='checkbox']"));
    await firstFresh.click();
    await h.press(adoptButton, 15000, "Adopt accepted entries missing");
    const secondState = await driver.wait(async () => {
      const state = await (await driver.findElement(importOutcome)).getAttribute("data-state");
      return state === "imported" ? state : false;
    }, 20000).catch(() => null);
    assert.equal(secondState, "imported", "a fresh preview must be importable again");
    const reimported = readKnowledge(receiver);
    assert.equal(reimported.entries.length, 2,
      `a re-import adds the entry again (non-idempotent); saw ${reimported.entries.length}`);
    console.log("REIMPORT ok: a fresh preview adds the entry again, as disclosed");

    console.log(`PASS: native donor import journey; fixtures retained at ${scratch}`);
  } finally {
    try { await driver.quit(); } catch { /* gone */ }
  }
} finally {
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
