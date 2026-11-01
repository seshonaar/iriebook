#!/usr/bin/env node
// Native M2 settled library-switch journey (bounded handoff scope).
//
// ENVIRONMENT BLOCKER (documented, not bypassed): the production entry is the
// rfd folder chooser - a native Wayland modal outside the webview DOM. This
// desktop is Wayland-native: the chooser window is invisible to X11 tooling
// (xdotool finds zero windows by pid even with GDK_BACKEND=x11) and the open
// modal stalls the WebDriver endpoint, so the dialog cannot be driven or even
// observed here. The journey therefore drives the app's own registered
// editorial_switch_library IPC with exact hand-built buffers - the same ONE
// request the folder handler dispatches - proving the shared-Rust workflow
// with durable disk truth. The presentation contract that depends on the
// folder handler's post-switch dispatches (catalog refresh, Reconnect button
// rendering) remains covered by the React suite; see the evidence report.
//
// Phases on ONE app process (cached-owner return requires it):
// SETUP   rootA: edition created, wording settled, chapter accepted.
// REFUSAL blocked settlement + pending input -> switch fails, old owner keeps
//         root, canonical/revision/acceptance untouched, destination untouched.
// SWITCH  A->B succeeds: pending buffer settled BEFORE departing (canonical
//         gains the full buffered text, revision advances, acceptance
//         survives), destination catalog returned under rootB, source owner
//         suspended (ordinary settle refuses).
// RETURN  B->A: cached owner reused (revision/branches unchanged, no
//         re-open), ordinary settle still refuses until the explicit
//         read-only editorial_reconnect, which itself writes nothing, after
//         which ordinary settlement works again.

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { spawn, execSync } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";

const sha256 = text => createHash("sha256").update(text).digest("hex");
const draftsOf = stateDir => {
  const dir = path.join(stateDir, "drafts");
  if (!existsSync(dir)) return [];
  return readdirSync(dir).filter(f => f.endsWith(".json")).map(f => ({ id: f.slice(0, -5), raw: readFileSync(path.join(dir, f), "utf8") }));
};
const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native switch E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH. Missing: ${nativeDriver}`);
const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-switch-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.SWITCH_DRIVER_PORT || 9717);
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

function makeRoot(name, chapters) {
  const library = path.join(scratch, name);
  const book = path.join(library, "original");
  mkdirSync(book, { recursive: true });
  writeFileSync(path.join(book, "novel.md"), chapters);
  writeFileSync(path.join(book, "metadata.yaml"), `title: ${name} title\nauthor: Test Author\nlanguage: ro\n`);
  return { library };
}
const rootA = makeRoot("root-a", "## Chapter One\nFirst source text.\n\n## Chapter Two\nSecond source text.\n");
const rootB = makeRoot("root-b", "## Chapter Alpha\nAlpha source text.\n\n## Chapter Beta\nBeta source text.\n");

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
  const drv = start("tauri-driver", ["--native-driver", nativeDriver, "--port", String(port), "--native-port", String(port + 1)],
    { env: { ...env, IRIEBOOK_WORKSPACE: rootA.library } });
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`http://127.0.0.1:${port}/status`)).ok) break; } catch {} await new Promise(r => setTimeout(r, 100)); }
  const driver = await new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({ browserName: "wry", "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
  liveDriver = driver;


  const editionDir = path.join(rootA.library, "original", "translations", "switch-en");
  const editionBookPath = path.join(editionDir, "manuscript.md");
  const manuscript = editionBookPath;
  const stateDir = path.join(editionDir, ".iriebook", "translation");
  const chaptersJson = path.join(stateDir, "chapters.json");
  const locate = (loc, t = 10000, m) => driver.wait(until.elementLocated(loc), t, m ?? `Element not found: ${loc}`);
  const visibleTranslationEditor = async () => {
    for (const c of await driver.findElements(By.css(".cm-content[aria-label='Translation Markdown']"))) {
      try { if (await c.isDisplayed()) return c; } catch { /* re-render */ }
    }
    return null;
  };
  const callEditorial = async (cmd, args) => JSON.parse(await driver.executeScript(
    `return window.__TAURI_INTERNALS__.invoke('${cmd}', ${JSON.stringify(args)})`
      + `.then(v => JSON.stringify(v)).catch(e => JSON.stringify({ __invoke_error: String(e) }));`));

  // ---- SETUP: rootA edition with settled wording and an acceptance --------
  await driver.wait(async () => (await driver.findElements(By.css("li[data-testid='book-item']"))).length === 1,
    20000, "Initial book list did not load");
  await (await locate(By.xpath("(//li[@data-book-path])[1]//div[contains(@class,'font-medium')]"))).click();
  await (await locate(By.xpath("//button[normalize-space()='Create translation edition']"))).click();
  await (await locate(By.css("input[id$='-name']"))).sendKeys("Switch edition");
  await (await locate(By.css("input[id$='-folder']"))).sendKeys("switch-en");
  await (await locate(By.css("input[id$='-target']"))).sendKeys("en");
  await (await locate(By.xpath("//button[normalize-space()='Create edition']"))).click();
  await locate(By.css("li[data-sonner-toast][data-type='success']"), 6000, "Edition creation toast not shown");
  await driver.wait(async () => (await driver.findElements(By.css("li[data-testid='book-item']"))).length === 2,
    20000, "Edition row did not appear");
  await (await locate(By.xpath(`//li[@data-book-path='${editionBookPath}']//div[contains(@class,'font-medium')]`))).click();
  await (await locate(By.xpath("//button[normalize-space()='Translations']"))).click();
  await locate(By.css("section[aria-label='Bilingual editorial workspace']"), 20000, "workspace did not open");
  await driver.wait(async () => existsSync(chaptersJson), 10000, "editorial state not initialized");

  const content = await visibleTranslationEditor();
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'})", content);
  await content.click();
  await driver.actions().sendKeys("Departing settled wording.").perform();
  await driver.wait(async () => (await (await locate(By.css("[data-testid='editor-saved']"))).getText()).trim() === "Saved",
    15000, "setup autosave never settled");
  await (await locate(By.xpath("//button[normalize-space()='Accept chapter']"))).click();
  await driver.wait(async () => (await (await locate(By.css("[data-testid='editor-accepted']"))).getText()).trim() === "Accepted",
    15000, "setup acceptance did not complete");

  const s1 = JSON.parse(readFileSync(chaptersJson, "utf8"));
  const editionId = s1.edition_id;
  const ch1 = (s1.chapters ?? s1)[0];
  const s1Revision = s1.revision;
  const s1ManuscriptHash = sha256(readFileSync(manuscript, "utf8"));
  console.log("SETUP ok: settled wording, acceptance 1, identities captured");

  // ---- REFUSAL: settlement failure keeps the old owner and the disk --------
  // Block only the transaction root: the checkpoint still advances (the
  // buffer is consumed into an advanced dirty checkpoint), but its canonical
  // publication cannot start. The switch batch must then be refused with the
  // advanced checkpoint retained - exactly the partial-acknowledgment shape.
  chmodSilent(`chmod 555 ${JSON.stringify(stateDir)}`);
  chmodSilent(`chmod 755 ${JSON.stringify(path.join(stateDir, "drafts"))} ${JSON.stringify(path.join(stateDir, "snapshots"))}`);
  await driver.actions().sendKeys("Refusal kept wording.").perform();
  await locate(By.css("section[aria-label='Bilingual editorial workspace'] p[role='alert']"), 8000,
    "refusal-phase autosave failure alert did not appear");
  const buffered = "Departing settled wording.Refusal kept wording.";
  const advanced = draftsOf(stateDir).find(draft => draft.raw.includes(sha256(buffered)));
  assert.ok(advanced, "failed publication must leave an advanced checkpoint holding the buffer");
  const advancedRevision = JSON.parse(advanced.raw).revision;
  assert.notEqual(advancedRevision, s1Revision, "the advanced checkpoint must carry a new revision token");
  // Modal-free switch while still blocked: the batch flush must fail.
  const refusal = await callEditorial("editorial_switch_library", { request: {
    workspace_path: rootA.library, destination: rootB.library,
    editors: [{ edition_id: editionId, expected_revision: advancedRevision, edit: null }] } });
  assert.ok(!refusal.__invoke_error, `switch IPC failed: ${refusal.__invoke_error}`);
  assert.ok(refusal.error, "refused switch must return an operation error");
  assert.ok((refusal.books ?? []).length === 0, "refused switch must not return a destination catalog");
  chmodSilent(`chmod 755 ${JSON.stringify(stateDir)}`);
  assert.ok(!readFileSync(manuscript, "utf8").includes("Refusal kept wording."),
    "refused switch must not settle the buffer into the canonical manuscript");
  const afterRefusal = JSON.parse(readFileSync(chaptersJson, "utf8"));
  assert.equal(afterRefusal.revision, s1Revision, "refused switch must not advance the canonical revision");
  assert.equal((afterRefusal.chapters ?? afterRefusal)[0].acceptances.length, 1, "refused switch must not touch acceptance");
  assert.ok(!existsSync(path.join(rootB.library, "original", ".iriebook")),
    "refused switch must leave the destination library untouched");
  assert.ok(draftsOf(stateDir).some(draft => draft.raw.includes(sha256(buffered))),
    "refused switch must retain the advanced dirty checkpoint");
  console.log("REFUSAL ok: old owner kept, canonical/revision/acceptance and destination untouched, advanced checkpoint retained");

  // ---- SWITCH A->B: advanced checkpoint settled before departing -----------
  const switched = await callEditorial("editorial_switch_library", { request: {
    workspace_path: rootA.library, destination: rootB.library,
    editors: [{ edition_id: editionId, expected_revision: advancedRevision, edit: null }] } });
  assert.ok(!switched.__invoke_error, `switch IPC failed: ${switched.__invoke_error}`);
  assert.ok(!switched.error, `switch failed: ${switched.error}`);
  assert.ok((switched.books ?? []).some(book => JSON.stringify(book).includes("root-b")),
    "switch result must carry the destination catalog");
  const settledOutcome = (switched.settlements ?? []).find(outcome => outcome.edition_id === editionId);
  assert.ok(settledOutcome?.settlement, "switch must acknowledge the settled editor");
  const acknowledgedRevision = settledOutcome.settlement.workspace.revision;
  assert.notEqual(acknowledgedRevision, s1Revision, "settlement before departure must advance the revision");
  const canonicalNow = readFileSync(manuscript, "utf8");
  assert.ok(canonicalNow.includes(buffered), "switch must settle the exact pending buffer before publishing");
  const afterSwitch = JSON.parse(readFileSync(chaptersJson, "utf8"));
  assert.notEqual(afterSwitch.revision, s1Revision, "departure must advance the canonical revision");
  assert.equal((afterSwitch.chapters ?? afterSwitch)[0].acceptances.length, 1, "departure must preserve acceptance");
  const diskRevision = afterSwitch.revision;
  console.log("SWITCH ok: buffer settled before departing; revision advanced; acceptance preserved; destination catalog returned");

  // ---- Qualification: rootA-qualified requests cannot hit another library -
  // rootB owns the session after departure, so a rootA-qualified settlement
  // is refused at EditorialLibraries::for_library qualification, before any
  // session or token is examined. (The cached-source Arc suspension itself
  // stays Rust-pinned; this asserts the machine-local request qualification.)
  const crossLibrary = await callEditorial("editorial_settle", { request: {
    edition_id: editionId, expected_revision: acknowledgedRevision, edit: null, intent: { type: "save" } },
    libraryPath: rootA.library });
  const crossLibraryText = JSON.stringify(crossLibrary);
  assert.ok(crossLibrary.__invoke_error,
    `a rootA-qualified settlement while rootB is active must be refused at qualification: ${crossLibraryText.slice(0, 220)}`);
  console.log("QUALIFICATION ok: rootA-qualified settlement refused while rootB owns the session");

  // ---- RETURN B->A: cached owner reused; reconnect gates settlement --------
  const returned = await callEditorial("editorial_switch_library", { request: {
    workspace_path: rootB.library, destination: rootA.library, editors: [] } });
  assert.ok(!returned.__invoke_error, `return switch IPC failed: ${returned.__invoke_error}`);
  assert.ok(!returned.error, `return switch failed: ${returned.error}`);
  assert.ok((returned.books ?? []).some(book => JSON.stringify(book).includes("switch-en")),
    "return result must carry the rootA catalog with the edition");
  const beforeReturnRevision = JSON.parse(readFileSync(chaptersJson, "utf8")).revision;
  const beforeReturnManuscript = sha256(readFileSync(manuscript, "utf8"));
  assert.equal(beforeReturnRevision, diskRevision, "return must reuse the cached owner, not re-open a branch");

  // Back on the owning library with the authoritative acknowledged revision,
  // the reconnect gate itself is what refuses ordinary settlement.
  const stillDetached = await callEditorial("editorial_settle", { request: {
    edition_id: editionId, expected_revision: acknowledgedRevision, edit: null, intent: { type: "save" } },
    libraryPath: rootA.library });
  const stillDetachedText = JSON.stringify(stillDetached);
  assert.ok(stillDetached.__invoke_error && /reconnect/i.test(stillDetached.__invoke_error),
    `settlement with the acknowledged revision must be gated as reconnect-required: ${stillDetachedText.slice(0, 220)}`);

  const reconnected = await callEditorial("editorial_reconnect", { libraryPath: rootA.library,
    request: { edition_id: editionId, expected_revision: acknowledgedRevision } });
  assert.ok(!reconnected.__invoke_error, `reconnect IPC failed: ${reconnected.__invoke_error}`);
  // Raw invoke resolves with the unwrapped command value (the {status,data}
  // wrapper belongs to the generated bindings layer, not to IPC).
  assert.ok(reconnected && reconnected.revision, `reconnect failed: ${JSON.stringify(reconnected).slice(0, 200)}`);
  assert.equal(reconnected.revision, acknowledgedRevision, "reconnect must return the same owned session revision");
  const reconnectWorkspaceChapter = (reconnected.chapters ?? []).find(c => c.id === ch1.id);
  assert.ok(reconnectWorkspaceChapter, "reconnected workspace lost the chapter identity");
  assert.equal(sha256(readFileSync(manuscript, "utf8")), beforeReturnManuscript,
    "read-only reconnect must not write the canonical manuscript");
  assert.equal(JSON.parse(readFileSync(chaptersJson, "utf8")).revision, beforeReturnRevision,
    "read-only reconnect must not advance the revision");

  const resumedSettle = await callEditorial("editorial_settle", { request: {
    edition_id: editionId, expected_revision: acknowledgedRevision, edit: null, intent: { type: "save" } },
    libraryPath: rootA.library });
  const resumedText = JSON.stringify(resumedSettle);
  const resumedOk = !resumedSettle.__invoke_error && resumedSettle.operation_error == null
    && resumedSettle.workspace != null && resumedSettle.workspace.requires_reconnect === false;
  assert.ok(resumedOk, `settlement must work after reconnect: ${resumedText.slice(0, 200)}`);
  assert.equal((JSON.parse(readFileSync(chaptersJson, "utf8")).chapters ?? JSON.parse(readFileSync(chaptersJson, "utf8")))[0].acceptances.length, 1,
    "post-reconnect settlement must preserve acceptance");
  console.log("RETURN ok: cached owner reused, settlement gated until read-only reconnect, then normal again");
  console.log(`PASS: settled library-switch journey; fixtures retained at ${scratch}`);
  liveDriver = driver;
  await driver.quit();
} finally {
  try { if (liveDriver) await liveDriver.quit(); } catch { /* already gone */ }
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
