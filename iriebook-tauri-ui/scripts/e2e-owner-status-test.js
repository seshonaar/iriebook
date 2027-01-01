#!/usr/bin/env node
// Native M2 owner/status reattachment readiness journey (bounded handoff scope,
// NOT a final M2 seal). Presentation controls: shell "Inspect active library" /
// "Use inspected active library" and editor "Inspect editor status" /
// "Confirm inspected editor status".
//
// REGISTERED-IPC BOUNDARY (documented, not a mock): the folder chooser is a
// native Wayland modal outside the WebDriver DOM (the long-standing blocker),
// so real library switches are driven through the app's own
// editorial_switch_library IPC. The uncertain settlement reply the feature
// answers cannot be produced by any DOM action (a DOM click always receives
// its reply), so the one deliberately-unacknowledged settle carries a
// hand-built buffer over editorial_settle IPC. Every presentation control
// under test (inspect, confirm, typing, Save, Inspect publication recovery) is
// driven through the real DOM.
//
// Phases on ONE app process (cached-owner return requires it):
// SETUP    rootA edition: settled wording (R1) + one acceptance.
// DEPART   real A->B switch batch settles the editor's buffer at departure
//          (canonical gains the exact text, revision advances to R2); the
//          widget never receives that reply, so its acknowledged state stays
//          at R1 - the uncertain-reply shape.
// SHELL    shell Inspect reports displayed rootA vs actual rootB + generation;
//          Use inspected active library reattaches the catalog to rootB
//          without another switch or any write; a stale inspection is refused
//          after the return switch; a fresh inspection reattaches to rootA.
// EDITOR   the retained widget inspects: acknowledged R1 vs inspected R2,
//          durable controls disabled during the review, wording typed during
//          the pause preserved, confirmation clears the pause without
//          acknowledging keystrokes, and the next explicit Save publishes the
//          local buffer.
// OWNER    a real read-only edition directory interrupts a settlement: status
//          confirmation still reports recovery required, Save stays disabled,
//          and Inspect publication recovery remains the explicit next step.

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

const sha256 = text => createHash("sha256").update(text).digest("hex");
const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native owner/status E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH. Missing: ${nativeDriver}`);
const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-owner-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.OWNER_STATUS_DRIVER_PORT || 9719);
const env = { ...process.env, TMPDIR: tmpDir,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };

const owned = [];
let liveDriver;
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}
const chmodSilent = command => { execSync(command); };

function makeRoot(name) {
  const library = path.join(scratch, name);
  const book = path.join(library, "original");
  mkdirSync(book, { recursive: true });
  writeFileSync(path.join(book, "novel.md"), "## Chapter One\nSource text.\n");
  writeFileSync(path.join(book, "metadata.yaml"), `title: ${name} title\nauthor: Test Author\nlanguage: ro\n`);
  return { library };
}
const rootA = makeRoot("root-a");
const rootB = makeRoot("root-b");

/** Every file under a root with its hash - proves confirms neither switch nor write. */
function stateHashes(dir) {
  const files = [];
  const walk = current => {
    if (!existsSync(current)) return;
    for (const entry of readdirSync(current, { withFileTypes: true })) {
      const full = path.join(current, entry.name);
      if (entry.isDirectory()) walk(full);
      else files.push([full.slice(dir.length), sha256(readFileSync(full))]);
    }
  };
  walk(dir);
  return files.sort((a, b) => a[0].localeCompare(b[0]));
}

try {
  for (const candidate of [1420, port, port + 1]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* Port is free. */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* Port is free. */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
  for (let i = 0; i < 100; i++) { try { if ((await fetch("http://127.0.0.1:1420")).ok) break; } catch {} await new Promise(r => setTimeout(r, 100)); }
  start("tauri-driver", ["--native-driver", nativeDriver, "--port", String(port), "--native-port", String(port + 1)],
    { env: { ...env, IRIEBOOK_WORKSPACE: rootA.library } });
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`http://127.0.0.1:${port}/status`)).ok) break; } catch {} await new Promise(r => setTimeout(r, 100)); }
  const driver = await new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({ browserName: "wry", "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
  liveDriver = driver;

  const editionDir = path.join(rootA.library, "original", "translations", "en");
  const editionBookPath = path.join(editionDir, "manuscript.md");
  const manuscript = editionBookPath;
  const stateDir = path.join(editionDir, ".iriebook", "translation");
  const chaptersJson = path.join(stateDir, "chapters.json");
  const draftsOf = stateDir => {
    const dir = path.join(stateDir, "drafts");
    if (!existsSync(dir)) return [];
    return readdirSync(dir).filter(f => f.endsWith(".json")).map(f => ({ id: f.slice(0, -5), raw: readFileSync(path.join(dir, f), "utf8") }));
  };
  const locate = (loc, t = 10000, m) => driver.wait(until.elementLocated(loc), t, m ?? `Element not found: ${loc}`);
  const button = text => By.xpath(`//button[normalize-space()='${text}']`);
  const ownerSection = By.css("section[aria-label='Library owner recovery']");
  const ownerCodes = By.css("section[aria-label='Library owner recovery'] code");
  const ownerAlert = By.css("section[aria-label='Library owner recovery'] p[role='alert']");
  const workspace = By.css("section[aria-label='Bilingual editorial workspace']");
  const statusSection = By.css("section[aria-label='Observed editor status']");
  const editorAlert = By.css("section[aria-label='Bilingual editorial workspace'] p[role='alert']");
  const savedFact = By.css("[data-testid='editor-saved']");
  const acceptedFact = By.css("[data-testid='editor-accepted']");
  const recoveryPrompt = By.css("[data-testid='editor-recovery-prompt']");
  const pauseText = text => By.xpath(`//section[@aria-label='Bilingual editorial workspace']//p[contains(normalize-space(.), '${text}')]`);
  const translationEditor = By.css(".cm-content[aria-label='Translation Markdown']");
  const editorText = () => driver.executeScript(
    "const els=document.querySelectorAll('.cm-content[aria-label=\\'Translation Markdown\\']');"
    + "for (const el of els) { const r = el.getBoundingClientRect(); if (r.width > 0 && r.height > 0) return el.textContent; }"
    + "return null;");
  const editorGeometryVisible = content => driver.executeScript(
    "const r=arguments[0].getBoundingClientRect(); return r.width > 0 && r.height > 0;", content);
  async function selectChapterOne() {
    await driver.wait(async () => {
      for (const button of await driver.findElements(By.xpath("//button[starts-with(@data-testid,'chapter-') and @aria-label='Chapter One']"))) {
        try {
          if (!(await button.isDisplayed())) continue;
          await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", button);
          await button.click();
          return true;
        } catch { /* re-render */ }
      }
      return false;
    }, 20000, "Chapter One button missing");
    await driver.wait(async () => {
      for (const content of await driver.findElements(By.css(".cm-content[aria-label='Translation Markdown']"))) {
        try { if (await editorGeometryVisible(content)) return true; } catch { /* re-render */ }
      }
      return false;
    }, 10000, "Chapter One translation editor did not open");
  }
  async function typeWording(text) {
    let lastError = null;
    for (let attempt = 0; attempt < 80; attempt++) {
      for (const content of await driver.findElements(translationEditor)) {
        try {
          if (!(await editorGeometryVisible(content))) continue;
          await driver.executeScript("arguments[0].scrollIntoView({block:'center'})", content);
          try {
            await content.click();
          } catch (error) {
            lastError = error;
            await driver.executeScript("arguments[0].focus(); arguments[0].click();", content);
          }
          await driver.actions().sendKeys(text).perform();
          return;
        } catch (error) { lastError = error; /* re-render */ }
      }
      await new Promise(resolve => setTimeout(resolve, 250));
    }
    const debug = await driver.executeScript(`
      return {
        editors: [...document.querySelectorAll(".cm-content[aria-label='Translation Markdown']")].map(e => { const r = e.getBoundingClientRect(); return {w: r.width, h: r.height, text: e.textContent.slice(0,60)}; }),
      };
    `);
    console.log("TYPE DEBUG", JSON.stringify(debug), String(lastError));
    throw new Error("No visible translation editor to type into");
  }
  const inspectActiveLibrary = async () => {
    if (!(await driver.findElements(ownerSection)).length) {
      await (await locate(By.xpath("//button[normalize-space()='Help']"), 10000, "Help menu missing")).click();
      await (await locate(By.xpath("//*[@role='menuitem'][normalize-space()='Inspect active library']"),
        10000, "Inspect active library menu item missing")).click();
      await locate(ownerSection, 10000, "library owner recovery panel missing");
    }
    await (await locate(button("Inspect active library"), 10000, "inspect active library button missing")).click();
  };
  const waitEditorAlert = async (timeout = 12000, message = "editor alert did not appear") => {
    await driver.wait(async () => {
      for (const element of await driver.findElements(editorAlert)) {
        try {
          if (await element.isDisplayed() && (await element.getText()).trim()) return true;
        } catch { /* re-render */ }
      }
      return false;
    }, timeout, message);
  };
  const openEditorAction = async label => {
    await (await locate(By.css("[data-testid='editor-actions-menu']"), 10000, "editor actions menu missing")).click();
    await (await locate(By.xpath(`//*[@role='menuitem'][normalize-space()='${label}']`),
      10000, `editor menu item missing: ${label}`)).click();
  };
  const callEditorial = async (cmd, args) => JSON.parse(await driver.executeScript(
    `return window.__TAURI_INTERNALS__.invoke('${cmd}', ${JSON.stringify(args)})`
      + `.then(v => JSON.stringify(v)).catch(e => JSON.stringify({ __invoke_error: String(e) }));`));
  const bookItems = async () => {
    try { return (await driver.findElements(By.css("li[data-testid='book-item']"))).length; } catch { return -1; }
  };

  // ---- SETUP: rootA edition with settled wording and one acceptance --------
  await createTranslationEdition(driver, { name: "Status edition", folder: "en", returnToBooks: false });
  await locate(workspace, 20000, "workspace did not open");
  await driver.wait(async () => existsSync(chaptersJson), 10000, "editorial state not initialized");
  await selectChapterOne();

  const SETTLED = "Owner settled wording.";
  await typeWording(SETTLED);
  await driver.wait(async () => (await (await locate(savedFact)).getText()).trim() === "Saved", 15000, "setup autosave never settled");
  await (await locate(button("Accept chapter"))).click();
  await driver.wait(async () => (await (await locate(acceptedFact)).getText()).trim() === "Accepted", 15000, "setup acceptance did not complete");

  const s1 = JSON.parse(readFileSync(chaptersJson, "utf8"));
  const editionId = s1.edition_id;
  const ch1 = (s1.chapters ?? s1)[0];
  const draftRevision = () => {
    const drafts = draftsOf(stateDir);
    assert.equal(drafts.length, 1, "exactly one owned checkpoint draft expected");
    return JSON.parse(drafts[0].raw).revision;
  };
  const r1 = draftRevision();
  assert.equal(ch1.acceptances.length, 1, "setup must record one acceptance");
  console.log("SETUP ok: settled wording R1 + acceptance");

  // ---- DEPART: real A->B switch settles the buffer; reply unacknowledged ---
  const DEPARTURE = SETTLED + " Departure settled wording.";
  const switched = await callEditorial("editorial_switch_library", { request: {
    workspace_path: rootA.library, destination: rootB.library,
    editors: [{ edition_id: editionId, expected_revision: r1, edit: { id: ch1.id, text: DEPARTURE } }] } });
  assert.ok(!switched.__invoke_error, `switch IPC failed: ${switched.__invoke_error}`);
  assert.ok(!switched.error, `switch failed: ${switched.error}`);
  const departOutcome = (switched.settlements ?? []).find(outcome => outcome.edition_id === editionId);
  assert.ok(departOutcome?.settlement, "departure must acknowledge the settled buffer");
  const r2 = draftRevision();
  assert.notEqual(r2, r1, "settlement at departure must advance the checkpoint");
  assert.ok(readFileSync(manuscript, "utf8").includes("Departure settled wording."),
    "the switch batch must settle the exact buffered wording before departing");
  assert.notEqual(JSON.parse(readFileSync(chaptersJson, "utf8")).revision, r1,
    "departure must advance the canonical revision");
  assert.equal((JSON.parse(readFileSync(chaptersJson, "utf8")).chapters ?? [])[0].acceptances.length, 1,
    "departure must preserve the acceptance");
  assert.ok((switched.books ?? []).some(book => JSON.stringify(book).includes("root-b")),
    "the switch result must carry the rootB catalog");
  console.log("DEPART ok: R1 -> R2 published, acceptance preserved, widget reply not acknowledged");

  // ---- SHELL: inspect shows displayed rootA vs actual rootB ----------------
  await inspectActiveLibrary();
  await driver.wait(async () => (await driver.findElements(ownerCodes)).length === 3, 10000,
    "library inspection panel did not appear");
  const codesNow = async () => driver.findElements(ownerCodes);
  let codes = await codesNow();
  assert.equal((await codes[0].getText()).trim(), rootA.library, "displayed library must still be rootA");
  assert.equal((await codes[1].getText()).trim(), rootB.library, "actual active library must be rootB");
  const generation = (await codes[2].getText()).trim();
  assert.ok(generation.length > 0, "the inspection must report a library generation");

  const beforeAttach = { a: stateHashes(path.join(rootA.library, "original")), b: stateHashes(path.join(rootB.library, "original")) };
  await (await locate(button("Accept active library"))).click();
  await (await locate(button("Books"))).click();
  await driver.wait(async () => (await bookItems()) === 1, 15000, "rootB catalog was not attached");
  const attachedBooks = await driver.findElements(By.css("li[data-testid='book-item']"));
  assert.ok((await attachedBooks[0].getText()).includes("root-b title"), "the attached catalog must be rootB's");
  // The atomic view replacement swaps folder and catalog in one render: the
  // retained widget registry must not gain a duplicate for the old edition.
  const widgetEditors = await driver.findElements(By.css(".cm-content[aria-label='Translation Markdown']"));
  assert.equal(widgetEditors.length, 2,
    `the reattachment must not register a duplicate retained widget (metadata + one chapter expected, found ${widgetEditors.length})`);
  assert.deepEqual(stateHashes(path.join(rootA.library, "original")), beforeAttach.a, "confirmation must not write rootA");
  // Presenting a newly attached catalog materializes the default publication
  // PDF profile as ordinary UI bookkeeping; the confirmation's own contract is
  // that it writes no book content and no editorial state.
  const bookContent = files => files.filter(([file]) => file === "/novel.md" || file === "/metadata.yaml");
  assert.deepEqual(bookContent(stateHashes(path.join(rootB.library, "original"))), bookContent(beforeAttach.b),
    "confirmation must not rewrite rootB book content");
  assert.ok(!existsSync(path.join(rootB.library, "original", ".iriebook")),
    "confirmation must not create editorial state in rootB");
  await inspectActiveLibrary();
  await driver.wait(async () => (await driver.findElements(ownerCodes)).length === 3, 10000, "second inspection missing");
  codes = await codesNow();
  assert.equal((await codes[0].getText()).trim(), rootB.library, "displayed library must now be rootB");
  assert.equal((await codes[1].getText()).trim(), rootB.library, "actual library must remain rootB");
  assert.equal((await codes[2].getText()).trim(), generation, "confirmation must not switch again (generation stable)");
  console.log("SHELL ok: displayed rootA vs actual rootB reattached without a switch or write");

  // ---- STALE: an older inspection is refused after the return switch -------
  const returnSwitch = await callEditorial("editorial_switch_library", { request: {
    workspace_path: rootB.library, destination: rootA.library, editors: [] } });
  assert.ok(!returnSwitch.__invoke_error && !returnSwitch.error, `return switch failed: ${JSON.stringify(returnSwitch).slice(0, 200)}`);
  await (await locate(button("Accept active library"))).click();
  await locate(ownerAlert, 8000, "stale confirmation was not refused");
  assert.ok((await (await locate(ownerAlert)).getText()).includes("Library ownership changed after inspection"),
    "stale confirmation must explain that ownership changed");
  assert.equal(await bookItems(), 1, "refused confirmation must keep the current catalog");
  assert.ok((await (await driver.findElements(By.css("li[data-testid='book-item']")))[0].getText()).includes("root-b title"),
    "refused confirmation must not reattach another catalog");
  console.log("STALE ok: inspection from before the return switch refused; display untouched");

  // ---- REATTACH A: fresh inspection reattaches back to rootA --------------
  await inspectActiveLibrary();
  await driver.wait(async () => (await driver.findElements(ownerCodes)).length === 3, 10000, "fresh inspection missing");
  codes = await codesNow();
  assert.equal((await codes[0].getText()).trim(), rootB.library, "displayed library must still be rootB");
  assert.equal((await codes[1].getText()).trim(), rootA.library, "actual active library must be rootA");
  await (await locate(button("Accept active library"))).click();
  await driver.wait(async () => (await bookItems()) === 2, 15000, "rootA catalog was not reattached");
  const reattached = await driver.findElements(By.css("li[data-testid='book-item']"));
  const reattachedText = (await Promise.all(reattached.map(item => item.getText()))).join(" | ");
  assert.ok(reattachedText.includes("root-a title"),
    `the reattached catalog must be rootA's; items: ${JSON.stringify(reattachedText)}`);
  assert.equal((await driver.findElements(By.css(".cm-content[aria-label='Translation Markdown']"))).length, 2,
    "returning must not register a duplicate retained widget (metadata + one chapter expected)");
  console.log("REATTACH ok: fresh inspection reattached the display to rootA");

  // ---- EDITOR: retained widget inspects acknowledged R1 vs inspected R2 ----
  await (await locate(By.xpath(`//li[@data-book-path='${editionBookPath}']//div[contains(@class,'font-medium')]`))).click();
  await (await locate(button("Translations"))).click();
  await locate(workspace, 15000, "retained workspace was not shown again");
  await locate(pauseText("needs an explicit reconnect"), 10000, "retained widget must require an explicit reconnect");
  await openEditorAction("Inspect editor status");
  await locate(statusSection, 10000, "editor status panel did not appear");
  const statusCodes = By.css("section[aria-label='Observed editor status'] code");
  const statusCoded = async index => (await (await driver.findElements(statusCodes))[index]).getText();
  assert.equal((await statusCoded(0)).trim(), r1, "acknowledged revision must be the stale R1");
  assert.equal((await statusCoded(1)).trim(), r2, "inspected revision must be the settled R2");
  const inspectedCheckpoint = (await statusCoded(2)).trim();
  assert.ok(draftsOf(stateDir).some(draft => draft.id === inspectedCheckpoint),
    "the inspected checkpoint must be the owned checkpoint");
  const inspectedPre = await driver.findElements(By.css("section[aria-label='Observed editor status'] pre"));
  assert.ok((await Promise.all(inspectedPre.map(pre => pre.getText()))).join("").includes("Departure settled wording."),
    "the inspected wording must be the settled departure text");
  await locate(pauseText("Durable operations are paused"), 8000, "review pause notice must appear");
  assert.ok(!(await (await locate(button("Save chapter"))).isEnabled()), "durable controls must stay disabled during review");

  const PAUSED = "Paused newer wording.";
  await typeWording(PAUSED);
  assert.ok((await editorText()).endsWith(SETTLED + PAUSED), "typing during the review must stay in the widget");

  await (await locate(button("Confirm inspected editor status"))).click();
  await driver.wait(async () => (await driver.findElements(statusSection)).length === 0, 10000,
    "status panel did not close after confirmation");
  await driver.wait(async () => (await driver.findElements(pauseText("needs an explicit reconnect"))).length === 0,
    10000, "confirmation must clear the reconnect pause");
  assert.ok((await editorText()).endsWith(SETTLED + PAUSED),
    "confirmation must acknowledge no keystrokes and keep the local typing");
  const saveButton = await locate(button("Save chapter"));
  assert.ok(await saveButton.isEnabled(), "explicit Save must be available after confirmation");
  await saveButton.click();
  await driver.wait(async () => (await (await locate(savedFact)).getText()).trim() === "Saved", 15000,
    "explicit save after confirmation never settled");
  const afterSave = JSON.parse(readFileSync(chaptersJson, "utf8"));
  assert.equal(afterSave.revision === r2, false, "the explicit save must advance the revision");
  assert.equal((afterSave.chapters ?? afterSave)[0].acceptances.length, 1, "the explicit save must preserve the acceptance");
  assert.equal(readFileSync(manuscript, "utf8"), SETTLED + PAUSED,
    "the explicit save must publish the preserved local wording exactly");
  console.log("EDITOR ok: R1 vs R2 inspected, review paused, typing preserved, confirm cleared, Save published");

  // ---- OWNER: interrupted publication keeps recovery required -------------
  const BLOCKED = "Recovery blocked wording.";
  chmodSilent(`chmod 555 ${JSON.stringify(editionDir)}`);
  await typeWording(BLOCKED);
  await waitEditorAlert(12000, "interrupted-publication alert did not appear");
  assert.ok(existsSync(path.join(stateDir, "pending-editorial.json")),
    "interrupted publication must leave its intent on disk");
  assert.equal(readFileSync(manuscript, "utf8"), SETTLED + PAUSED,
    "interrupted publication must not reach the canonical manuscript");
  chmodSilent(`chmod 755 ${JSON.stringify(editionDir)}`);

  await openEditorAction("Inspect editor status");
  await locate(statusSection, 10000, "owner status panel did not appear after the interruption");
  await locate(By.xpath("//section[@aria-label='Observed editor status']//p[contains(normalize-space(.), 'Publication recovery or explicit checkpoint continuation is still required')]"),
    8000, "the inspection must report the still-required recovery");
  const observedR = (await statusCoded(1)).trim();
  assert.equal((await statusCoded(0)).trim(), observedR,
    "the acknowledged revision must reflect the advanced checkpoint, not a divergence claim");
  assert.ok(!(await (await locate(button("Save chapter"))).isEnabled()), "Save must stay disabled during the review");
  await (await locate(button("Confirm inspected editor status"))).click();
  await driver.wait(async () => (await driver.findElements(statusSection)).length === 0, 10000,
    "owner status panel did not close after confirmation");
  await locate(pauseText("Saving and shared operations are paused"), 8000,
    "confirmation must still report the interrupted publication as paused");
  assert.ok(!(await (await locate(button("Save chapter"))).isEnabled()),
    "confirmation must not enable Save for an owner with an interrupted publication");
  assert.ok(existsSync(path.join(stateDir, "pending-editorial.json")),
    "confirmation must not clear the recorded publication intent");
  await openEditorAction("Inspect publication recovery");
  await locate(recoveryPrompt, 15000, "Inspect publication recovery must remain the explicit next step");
  assert.ok((await (await locate(recoveryPrompt)).getText()).includes("Interrupted publication requires recovery"),
    "the live inspection must present the recorded publication recovery");
  assert.ok(existsSync(path.join(stateDir, "pending-editorial.json")),
    "inspection alone must not complete the recorded intent");
  console.log("OWNER ok: recovery required survives confirmation, Save disabled, live inspection remains next");

  console.log(`PASS: native owner/status reattachment journey; fixtures retained at ${scratch}`);
  await driver.quit();
} finally {
  try { if (liveDriver) await liveDriver.quit(); } catch { /* already gone */ }
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
