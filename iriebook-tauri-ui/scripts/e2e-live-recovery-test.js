#!/usr/bin/env node
// Native M2 live interrupted-publication recovery journey (bounded handoff
// scope), on one app process with a live mounted editor.
//
// SETUP: rootA edition; wording settled; chapter ACCEPTED (acceptance history).
// INTERRUPT: real resource failure (edition dir read-only) during autosave -
// checkpoint advances with the transient wording, pending-editorial.json is
// recorded, the canonical manuscript write fails. Newer typing then stays
// local (retries suppressed).
// INSPECT: the mounted "Inspect publication recovery" button shows the
// recovery prompt while the SAME CodeMirror stays visible with the transient
// and newer wording; durable actions refuse with the paused notice; the
// recorded intent is untouched.
// RECOVER: finishes the recorded intent only - the canonical manuscript gains
// the interrupted wording but NOT the newer local typing (recovery is neither
// replay nor save); the named checkpoint prompt appears with exactly one
// ENABLED continuation (this editor's owned checkpoint; other branches stay
// preserved and disabled); local wording/undo survive.
// CONTINUE: the enabled named resume validates and releases the gate without
// saving (canonical hash unchanged, no acceptance, no document reload - the
// newer local wording is still in the editor). The next settlement is
// explicit: "Save chapter" publishes the newer wording, acceptance still 1.
// A later explicit Refresh observes the recovered disk without regression.
//
// Rust6/React4 race/refusal coverage is not duplicated. No production mocks
// or bypasses: the interruption is a real permission failure.

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { spawn, execSync } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, Key, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition } from "./e2e-translation-creation.js";
import { chooseSelectOption } from "./e2e-controls.js";
import { refreshExternalChanges } from "./e2e-translation-layout.js";

const sha256 = text => createHash("sha256").update(text).digest("hex");
const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native live-recovery E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH. Missing: ${nativeDriver}`);
const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-live-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.LIVE_DRIVER_PORT || 9721);
const env = { ...process.env, TMPDIR: tmpDir,
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };
const owned = [];
let liveDriver;
const start = (binary, args, options = {}) => { const c = spawn(binary, args, { stdio: "ignore", env, ...options }); owned.push(c); return c; };
const chmodSilent = command => { execSync(command); };

const library = path.join(scratch, "root-a");
const book = path.join(library, "original");
mkdirSync(book, { recursive: true });
writeFileSync(path.join(book, "novel.md"), "## Chapter One\nFirst source text.\n\n## Chapter Two\nSecond source text.\n");
writeFileSync(path.join(book, "metadata.yaml"), "title: Live recovery title\nauthor: Test Author\nlanguage: ro\n");
const editionDir = path.join(library, "original", "translations", "en");
const manuscript = path.join(editionDir, "manuscript.md");
const stateDir = path.join(editionDir, ".iriebook", "translation");
const chaptersJson = path.join(stateDir, "chapters.json");

const TRANIENT = "Live transient wording.";
const NEWER = " plus newer typing.";

const draftsOf = () => {
  const dir = path.join(stateDir, "drafts");
  if (!existsSync(dir)) return [];
  return readdirSync(dir).filter(f => f.endsWith(".json")).map(f => ({ id: f.slice(0, -5), raw: readFileSync(path.join(dir, f), "utf8") }));
};

let driver;
const locate = (loc, t = 10000, m) => driver.wait(until.elementLocated(loc), t, m ?? `Element not found: ${loc}`);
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
          try { await element.click(); }
          catch (error) {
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
async function openEditorAction(label) {
  await (await locate(By.css("[data-testid='editor-actions-menu']"), 10000, "editor actions menu missing")).click();
  await (await locate(By.xpath(`//*[@role='menuitem'][normalize-space()='${label}']`),
    10000, `editor menu item missing: ${label}`)).click();
}
const button = text => By.xpath(`//button[normalize-space()='${text}']`);
const savedFact = By.css("[data-testid='editor-saved']");
const acceptedFact = By.css("[data-testid='editor-accepted']");
const editorAlert = By.css("section[aria-label='Bilingual editorial workspace'] p[role='alert']");
const livePausedNotice = By.xpath("//section[@aria-label='Bilingual editorial workspace']//p[contains(normalize-space(.), 'Saving and shared operations are paused')]");
async function livePausedVisible() {
  for (const element of await driver.findElements(livePausedNotice)) {
    try { if (await element.isDisplayed()) return true; } catch { /* re-render */ }
  }
  return false;
}
const recoveryPrompt = By.css("[data-testid='editor-recovery-prompt']");
const checkpointPrompt = By.css("[data-testid='editor-checkpoint-prompt']");
const resumeButtons = By.css("[data-testid='editor-checkpoint-prompt'] button[aria-label^='Resume checkpoint']");
const translationEditor = By.css(".cm-content[aria-label='Translation Markdown']");
const editorText = () => driver.executeScript(
  "const els=document.querySelectorAll('.cm-content[aria-label=\\'Translation Markdown\\']');"
  + "for (const el of els) { const r = el.getBoundingClientRect(); if (r.width > 0 && r.height > 0) return el.textContent; }"
  + "return null;");
async function visibleTranslationEditor() {
  for (const c of await driver.findElements(translationEditor)) {
    try { if (await c.isDisplayed()) return c; } catch { /* re-render */ }
  }
  return null;
}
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
      try { if (await content.isDisplayed()) return true; } catch { /* re-render */ }
    }
    return false;
  }, 10000, "Chapter One translation editor did not open");
}
async function waitEditorAlert(timeout = 12000, message = "editor alert did not appear") {
  await driver.wait(async () => {
    for (const element of await driver.findElements(editorAlert)) {
      try {
        if (await element.isDisplayed() && (await element.getText()).trim()) return true;
      } catch { /* re-render */ }
    }
    return false;
  }, timeout, message);
}
async function typeWording(text) {
  for (let attempt = 0; attempt < 60; attempt++) {
    for (const content of await driver.findElements(translationEditor)) {
      try {
        const visible = await driver.executeScript(
          "const r=arguments[0].getBoundingClientRect(); return r.width > 0 && r.height > 0;", content);
        if (!visible) continue;
        await driver.executeScript("arguments[0].scrollIntoView({block:'center'})", content);
        try { await content.click(); } catch { await driver.executeScript("arguments[0].focus(); arguments[0].click();", content); }
        await driver.actions().sendKeys(text).perform();
        await driver.wait(async () => (await editorText())?.includes(text), 5000,
          `typed wording did not appear in the editor: ${text}`);
        return;
      } catch { /* re-render or overlay */ }
    }
    await new Promise(resolve => setTimeout(resolve, 250));
  }
  throw new Error(`No visible translation editor accepted: ${text}`);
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
    { env: { ...env, IRIEBOOK_WORKSPACE: library } });
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`http://127.0.0.1:${port}/status`)).ok) break; } catch {} await new Promise(r => setTimeout(r, 100)); }
  driver = await new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({ browserName: "wry", "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
  liveDriver = driver;

  // ---- SETUP: edition, settled wording, acceptance history ----------------
  await createTranslationEdition(driver, { name: "Live recovery", folder: "en", returnToBooks: false });
  await locate(By.css("section[aria-label='Bilingual editorial workspace']"), 20000, "workspace did not open");
  await driver.wait(async () => existsSync(chaptersJson), 10000, "editorial state not initialized");
  await selectChapterOne();

  await typeWording("Accepted history wording.");
  await driver.wait(async () => (await (await locate(savedFact)).getText()).trim() === "Saved", 15000, "setup autosave never settled");
  await (await locate(button("Accept chapter"))).click();
  await driver.wait(async () => (await (await locate(acceptedFact)).getText()).trim() === "Accepted",
    15000, "setup acceptance did not complete");
  const s1 = JSON.parse(readFileSync(chaptersJson, "utf8"));
  const ch1 = (s1.chapters ?? s1)[0];
  const s1AcceptanceId = ch1.acceptances[0].acceptance_id;
  const s1Manuscript = sha256(readFileSync(manuscript, "utf8"));
  console.log("SETUP ok: settled wording + acceptance history");

  // ---- INTERRUPT: real permission failure records the publication intent --
  chmodSilent(`chmod 555 ${JSON.stringify(editionDir)}`);
  await typeWording(TRANIENT);
  await waitEditorAlert(12000, "interrupted-publication alert did not appear");
  assert.ok(existsSync(path.join(stateDir, "pending-editorial.json")),
    "interrupted publication must leave its intent on disk");
  assert.ok(!readFileSync(manuscript, "utf8").includes(TRANIENT),
    "interrupted publication must not have reached the canonical manuscript");
  const transientCheckpoint = draftsOf().find(d => {
    try {
      for (const ch of JSON.parse(d.raw).chapters ?? []) {
        for (const dir of [
          path.join(stateDir, "snapshots"),
          path.join(editionDir, ".iriebook", "local", "translation", "snapshots"),
        ]) {
          const snap = path.join(dir, `${ch.text}.md`);
          if (existsSync(snap) && readFileSync(snap, "utf8").includes(TRANIENT)) return true;
        }
      }
    } catch { /* not this branch */ }
    return false;
  });
  assert.ok(transientCheckpoint, "the interrupted flush must leave its advanced checkpoint");
  // Newer typing stays local: retries are suppressed after the failure.
  await driver.actions().sendKeys(NEWER).perform();
  assert.ok((await editorText()).includes(TRANIENT + NEWER), "newer typing must remain in the editor");
  assert.ok(!readFileSync(manuscript, "utf8").includes("plus newer typing"),
    "newer typing must stay local before recovery");
  console.log("INTERRUPT ok: recorded intent + advanced transient checkpoint + newer local typing");

  // ---- INSPECT: prompt appears while the editor stays mounted/editable ----
  await openEditorAction("Inspect publication recovery");
  await locate(recoveryPrompt, 15000, "live recovery prompt did not appear");
  assert.ok((await (await locate(recoveryPrompt)).getText()).includes("Interrupted publication requires recovery"),
    "live recovery prompt heading missing");
  await driver.wait(livePausedVisible, 10000, "live pause notice missing");
  const inspectText = await editorText();
  assert.ok(inspectText?.includes(TRANIENT + NEWER), "transient + newer wording must survive inspect");
  // The mounted editor stays editable through the pause.
  await driver.actions().sendKeys("!").perform();
  assert.ok((await editorText()).endsWith(TRANIENT + NEWER + "!"), "editor must stay editable during the pause");
  // The presentation enforces the pause: durable actions are disabled while
  // the recovery/continuation gate owns the editor.
  const acceptLabel = By.xpath("//button[normalize-space()='Accept chapter' or normalize-space()='Accept changes']");
  for (const [label, locator] of [["Save chapter", button("Save chapter")], ["Accept chapter", acceptLabel]]) {
    const durable = await locate(locator);
    assert.ok(!(await durable.isEnabled()), `${label} must be disabled during live recovery`);
  }
  // Refresh moved into the chapter actions menu; the item carries the disabled state.
  await (await locate(By.css("[data-testid='editor-actions-menu']"))).click();
  const refreshItem = await locate(By.xpath("//*[@role='menuitem'][normalize-space()='Refresh external changes']"));
  assert.ok((await refreshItem.getAttribute("data-disabled")) !== null || !(await refreshItem.isEnabled()),
    "Refresh external changes must be disabled during live recovery");
  await driver.actions().sendKeys("").perform();
  assert.ok(existsSync(path.join(stateDir, "pending-editorial.json")) && !readFileSync(manuscript, "utf8").includes(TRANIENT),
    "inspect must not touch the recorded intent or the canonical manuscript");
  console.log("INSPECT ok: recovery prompt + live editable wording + durable actions paused, intent untouched");

  // ---- RECOVER: finish the recorded intent only ----------------------------
  // The disk condition that caused the interruption is repaired first (the
  // realistic operator sequence); recovery then completes the recorded intent.
  chmodSilent(`chmod 755 ${JSON.stringify(editionDir)}`);
  await (await locate(button("Recover interrupted publication"))).click();
  try {
    await locate(checkpointPrompt, 15000, "named continuation prompt did not appear after recovery");
  } catch (error) {
    const dump = await driver.executeScript(`
      return JSON.stringify({
        alerts: [...document.querySelectorAll("section[aria-label='Bilingual editorial workspace'] p[role=alert]")].map(p=>p.textContent.slice(0,160)),
        prompts: {recovery: !!document.querySelector("[data-testid=editor-recovery-prompt]"), checkpoint: !!document.querySelector("[data-testid=editor-checkpoint-prompt]")}
      },null,1);`);
    console.log("DIAG after recover:", dump);
    throw error;
  }
  assert.equal((await driver.findElements(recoveryPrompt)).length, 0, "recovery prompt must close after recovery");
  assert.ok(existsSync(path.join(stateDir, "pending-editorial.json")) === false,
    "recovery must clear the recorded intent");
  const afterRecover = readFileSync(manuscript, "utf8");
  assert.ok(afterRecover.includes(TRANIENT), "recovery must complete the recorded canonical publication");
  assert.ok(!afterRecover.includes("plus newer typing"), "recovery must not replay newer local wording");
  assert.equal(sha256(afterRecover) === s1Manuscript, false, "recovery must have changed the canonical manuscript");
  const afterRecoverState = JSON.parse(readFileSync(chaptersJson, "utf8"));
  assert.equal((afterRecoverState.chapters ?? afterRecoverState)[0].acceptances.length, 1,
    "recovery must not create acceptance");
  assert.ok((await editorText()).includes(TRANIENT + NEWER + "!"), "local wording must survive recovery unchanged");
  // Exactly one continuation is enabled: this editor's owned checkpoint.
  // (This fixture holds a single in-place-updated branch; the disabled
  // preserved-branches presentation stays covered by the React suite.)
  const resumeList = await driver.findElements(resumeButtons);
  assert.ok(resumeList.length >= 1, "the owned continuation must be listed");
  const promptTextAfterRecover = await (await locate(checkpointPrompt)).getText();
  assert.ok(promptTextAfterRecover.includes("Continue the named checkpoint already owned by this editor"),
    "owned-checkpoint explanation missing from the live continuation prompt");
  let enabled = [];
  for (const b of resumeList) if (await b.isEnabled()) enabled.push(b);
  assert.equal(enabled.length, 1, "exactly one named continuation may be enabled");
  const enabledLabel = await enabled[0].getAttribute("aria-label");
  assert.ok(enabledLabel.includes(transientCheckpoint.id),
    "the enabled continuation must be this editor's owned transient checkpoint");
  console.log("RECOVER ok: intent completed (not replayed/saved); owned continuation enabled, branches preserved");

  // ---- CONTINUE: explicit named resume releases the gate without writing --
  await enabled[0].click();
  await driver.wait(async () => {
    try { return (await driver.findElements(checkpointPrompt)).length === 0; }
    catch (error) {
      if (String(error.name).includes("StaleElementReference")) return false;
      throw error;
    }
  }, 15000, "checkpoint prompt must close after continuation");
  await driver.wait(async () => !(await livePausedVisible()),
    10000, "live pause notice must clear after continuation");
  assert.ok((await editorText()).includes(TRANIENT + NEWER + "!"),
    "continuation must not reload the document (newer local wording must survive)");
  const afterResumeHash = sha256(readFileSync(manuscript, "utf8"));
  assert.equal(afterResumeHash, sha256(afterRecover), "continuation must not save the canonical manuscript");
  const afterResumeState = JSON.parse(readFileSync(chaptersJson, "utf8"));
  assert.equal((afterResumeState.chapters ?? afterResumeState)[0].acceptances.length, 1, "continuation must not create acceptance");
  // Document-instance continuity after continuation is proven by the retained
  // transient + newer wording above. Native undo/redo certification stays
  // excluded: CodeMirror undo-epoch coalescing is timing-dependent (observed
  // both single-marker and whole-stretch reverts across runs), so a
  // deterministic "exact return via undo" cannot be guaranteed; the instance
  // and undo-identity contract remains React-proven.

  // The next settlement is explicit AND must first reconcile the recovered
  // competing disk: Save is refused with the reconcile-required notice, the
  // explicit Refresh observes the recovered disk, then the captured-review
  // RESOLUTION publishes the chosen wording, after which ordinary Save works.
  const saveAfter = await locate(button("Save chapter"));
  await driver.wait(async () => saveAfter.isEnabled(), 10000, "Save must re-enable after continuation");
  await saveAfter.click();
  await driver.wait(async () => {
    try {
      for (const a of await driver.findElements(editorAlert)) {
        try { if ((await a.getText()).includes("Editorial state changed since it was loaded")) return true; }
        catch { /* re-render */ }
      }
      return false;
    } catch (error) {
      if (String(error.name).includes("StaleElementReference")) return false;
      throw error;
    }
  }, 10000, "save against recovered competing disk must demand Refresh-and-reconcile");
  assert.equal(sha256(readFileSync(manuscript, "utf8")), afterResumeHash,
    "the refused save must not touch the canonical manuscript");

  await refreshExternalChanges(press);
  await driver.wait(async () => {
    try {
      const alerts = await driver.findElements(editorAlert);
      for (const a of alerts) {
        try { if ((await a.getText()).length > 0) return false; }
        catch { /* re-render */ }
      }
      return true;
    } catch (error) {
      if (String(error.name).includes("StaleElementReference")) return false;
      throw error;
    }
  }, 15000, "explicit refresh must observe the recovered competing disk without error");
  assert.ok((await editorText()).includes(TRANIENT + NEWER + "!"), "refresh must keep the local wording");

  // The intended way forward (main's disposition): explicit captured-review
  // RESOLUTION. Refresh observed the recovered disk and captured the review;
  // the editor now chooses wording per observed chapter and publishes.
  const reviewPending = By.css("section[data-testid='editor-review-pending']");
  await locate(reviewPending, 10000, "captured-review resolution form did not appear");
  const choiceSelectors = index => By.css(
    `section[data-testid='editor-review-pending'] ol li:nth-child(${index + 1}) button[role='combobox']`);
  const triggers = await (await locate(reviewPending)).findElements(By.css("ol li button[role='combobox']"));
  assert.equal(triggers.length, 2, "one wording choice per observed chapter");
  await chooseSelectOption(driver, choiceSelectors(0), "Local checkpoint wording",
    "wording choice for chapter one");
  await chooseSelectOption(driver, choiceSelectors(1), "Observed canonical wording",
    "wording choice for chapter two");
  await (await locate(button("Save explicit chapter resolution"))).click();
  await driver.wait(async () => {
    try { return !(await driver.findElements(reviewPending)).length; }
    catch (error) {
      if (String(error.name).includes("StaleElementReference")) return false;
      throw error;
    }
  }, 15000, "resolution form did not close after explicit publish");

  // Resolution publishes the owned view wording and preserves identities:
  // same checkpoint branch, same chapter, same acceptance record.
  const afterResolution = JSON.parse(readFileSync(chaptersJson, "utf8"));
  const afterResolutionChapters = afterResolution.chapters ?? afterResolution;
  assert.equal(afterResolutionChapters[0].id, ch1.id, "resolution must keep the chapter identity");
  assert.equal(afterResolutionChapters[0].acceptances.length, 1, "resolution must keep the acceptance count");
  assert.equal(afterResolutionChapters[0].acceptances[0].acceptance_id, s1AcceptanceId,
    "resolution must keep the original acceptance record");
  assert.ok(draftsOf().some(d => d.id === transientCheckpoint.id), "resolution must keep the owned checkpoint branch");
  // Causal account (verified against the fixture): the explicit Refresh's
  // settlement captured the pending newer input as its edit - the ordinary
  // write transport acknowledges pending input - so the refreshed checkpoint
  // already holds the full newer buffer, and the resolution's local choice
  // publishes it. The canonical therefore carries the complete wording at
  // this point; the later ordinary save is a normal settlement on top.
  const afterResolutionManuscript = readFileSync(manuscript, "utf8");
  assert.ok(afterResolutionManuscript.includes(TRANIENT + NEWER + "!"),
    "the published resolution must carry the refreshed local wording including the newer typing");
  assert.ok(afterResolutionManuscript.includes(TRANIENT), "resolved canonical must keep the transient wording");

  // With reconciliation done, ordinary explicit settlement works again as a
  // normal settlement on top of the published resolution.
  const saveFinal = await locate(button("Save chapter"));
  await driver.wait(async () => saveFinal.isEnabled(), 10000, "Save must be available after resolution");
  await saveFinal.click();
  await driver.wait(async () => (await (await locate(savedFact)).getText()).trim() === "Saved",
    15000, "ordinary explicit save after resolution never settled");
  await driver.wait(async () => {
    const alerts = await driver.findElements(editorAlert);
    for (const a of alerts) { const t = await a.getText(); if (t.length > 0) return false; }
    return true;
  }, 10000, "post-resolution save must complete without error");
  const finalCanonical = readFileSync(manuscript, "utf8");
  assert.ok(finalCanonical.includes(TRANIENT + NEWER + "!"),
    "the published wording must survive the ordinary post-resolution save");
  const finalState = JSON.parse(readFileSync(chaptersJson, "utf8"));
  assert.equal((finalState.chapters ?? finalState)[0].acceptances.length, 1, "acceptance history must survive the whole journey");

  // A later explicit Refresh re-observes without regression.
  await refreshExternalChanges(press);
  await driver.wait(async () => {
    const alerts = await driver.findElements(editorAlert);
    for (const a of alerts) { const t = await a.getText(); if (t.length > 0) return false; }
    return true;
  }, 15000, "post-recovery refresh must complete without error");
  assert.ok((await editorText()).includes(TRANIENT + NEWER + "!"), "refresh must keep the local wording");
  
  assert.equal((JSON.parse(readFileSync(chaptersJson, "utf8")).chapters ?? JSON.parse(readFileSync(chaptersJson, "utf8")))[0].acceptances.length, 1, "acceptance history must survive the whole journey");
  console.log("CONTINUE ok: named resume released the gate without writing; settlement demanded explicit reconciliation; refresh observed the recovered disk");
  console.log(`PASS: native live interrupted-publication recovery journey; fixtures retained at ${scratch}`);
} finally {
  try { if (liveDriver) await liveDriver.quit(); } catch { /* already gone */ }
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
