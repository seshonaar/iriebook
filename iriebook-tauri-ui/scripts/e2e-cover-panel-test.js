#!/usr/bin/env node
// Native acceptance for the DesignCraft Cover panel.
//
// Seeds a synthetic book with a contract-compliant template and a deterministic legacy JPEG, then
// verifies the disk facts the contract makes: preview never adopts, explicit adoption changes the
// book-root cover, setup survives a restart, the wrap export is independent of the ebook cover,
// freshness flips, and a print-only spine-safety refusal does not block the ebook front.
//
// Fixtures come from scripts/designcraft-cover-fixture.py (COVER_FIXTURE_DIR). No production edit.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import { Builder, By, Key, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";

const ui = path.resolve(import.meta.dirname, "..");
const fixtureDir = process.env.COVER_FIXTURE_DIR || "/tmp/opencode/dc-native";
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
const port = Number(process.env.COVER_DRIVER_PORT || 9675);
const scratch = mkdtempSync("/tmp/opencode/cover-panel-e2e-");
const legacyJpeg = Buffer.from(
  "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAMCAgMCAgMDAwMEAwMEBQgFBQQEBQoHBwYIDAoMDAsKCwsN"
  + "DhIQDQ4RDgsLEBYQERMUFRUVDA8XGBYUGBIUFRT/2wBDAQMEBAUEBQkFBQkUDQsNFBQUFBQUFBQUFBQU"
  + "FBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBT/wAARCACAAGADAREAAhEBAxEB/8QA"
  + "FgABAQEAAAAAAAAAAAAAAAAAAAUI/8QAGRABAQEBAQEAAAAAAAAAAAAAABRhAVGh/8QAGAEBAQEBAQAA"
  + "AAAAAAAAAAAAAAMBBgf/xAAWEQEBAQAAAAAAAAAAAAAAAAAAERL/2gAMAwEAAhEDEQA/AM9yY4J7lSTA"
  + "pJgUkwKSYFJMCkmBSTApJgUkwKSYFJMCrUjUqSBSQKSBSQKSBSQKSBSQKSBSQKSBVqRqVJApIFJApIFJ"
  + "ApIFJApIFJApIFJAqxI1GkgUkCkgUkCkgUkCkgUkCkgUkCkgVak74RGknfCFJO+EKSd8IUk74QpJ3whS"
  + "TvhCknfCFJO+EKSd8IUk74QpJ3whVmRqOiQNEgaJA0SBokDRIGiQNEgaJA0SBokDSzJjUtEmBokwNEmB"
  + "okwNEmBokwNEmBokwNEmBokwNEmBpZkEaSBSQKSBSQKSBSQKSBSQKSBSQKSBVqTnnxqVJOefApJzz4FJ"
  + "OefApJzz4FJOefApJzz4FJOefApJzz4FJOefApJzz4FJOefAqzI1KkgUkCkgUkCkgUkCkgUkCkgUkCkg"
  + "VakajSQKSBSQKSBSQKSBSQKSBSQKSBSQKsy4I0lwKS4FJcCkuBSXApLgUlwKS4FJcCkuBSXAqzJrUaSa"
  + "FJNCkmhSTQpJoUk0KSaFJNCkmhSTQpJoVZlxqNJcCkuBSXApLgUlwKS4FJcCkuBSXApLgUlwKtSidJQp"
  + "KFJQpKFJQpKFJQpKFJQpKFJQqzHzxqNI+eBSPngUj54FI+eBSPngUj54FI+eBSPngUj54FI+eBSPngV/"
  + "/9k=", "base64");

let driver;
const owned = [];

function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}

async function ready(url, child) {
  for (let i = 0; i < 200; i++) {
    if (child.exitCode !== null) throw new Error(`process exited: ${child.exitCode}`);
    try { if ((await fetch(url)).ok) return; } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw new Error(`service did not start: ${url}`);
}

function seedBook(library, name, templateName, { spineWidthMm, foldSafety, pageCount = null }) {
  const book = path.join(library, name);
  mkdirSync(book, { recursive: true });
  writeFileSync(path.join(book, "novel.md"), "## One\n\nFirst synthetic chapter.\n\n## Two\n\nSecond synthetic chapter.\n");
  writeFileSync(path.join(book, "metadata.yaml"),
    `title: ${name} title\nauthor: Cover Acceptance\nlanguage: ro\n`);
  writeFileSync(path.join(book, "cover.jpg"), legacyJpeg);
  // Legacy profile artwork is an untouched sentinel: no live profile override on the EPUB path.
  const profileDir = path.join(book, "profiles", "pdf", "draft_2_digital");
  mkdirSync(profileDir, { recursive: true });
  writeFileSync(path.join(profileDir, "printcover.jpg"), legacyJpeg);
  const coverDir = path.join(book, ".iriebook", "covers");
  mkdirSync(coverDir, { recursive: true });
  const template = path.join(fixtureDir, `${templateName}.designcraft`);
  assert.ok(existsSync(template), `fixture template missing: ${template}`);
  copyFileSync(template, path.join(coverDir, "template.designcraft"));
  const sha = createHash("sha256").update(readFileSync(path.join(coverDir, "template.designcraft"))).digest("hex");
  const printSetup = {
    binding: "perfect_bound",
    printer: "Synthetic printer",
    interior_paper: "Cream 80",
    cover_stock: "Matte 300",
    cover_finish: "Matte",
    trim_mm: { width: 152.4, height: 228.6 },
    bleed_mm: { top: 3.175, right: 3.175, bottom: 3.175, left: 3.175 },
    fold_safety_mm: foldSafety,
    minimum_spine_lettering_mm: 6.35,
    spine: { kind: "given", width_mm: spineWidthMm },
  };
  const config = {
    format: "iriebook-designcraft-cover",
    version: 1,
    template: { path: ".iriebook/covers/template.designcraft", sha256: sha },
    print_setup: printSetup,
    // The EPUB view uses print_setup; each output profile keeps its own wrap.
    pdf_profiles: {
      // Draft2Digital fixes the wrap trim; the operator does not type it.
      draft_2_digital: {
        print_setup: { ...printSetup, trim_mm: { width: 139.7, height: 215.9 } },
        interior_page_count: null,
        last_export: null,
      },
    },
  };
  writeFileSync(path.join(coverDir, "config.json"), JSON.stringify(config, null, 2));
  return { book, manuscript: path.join(book, "novel.md"), cover: path.join(book, "cover.jpg"),
    coverDir, exportPdf: path.join(coverDir, "exports", "draft_2_digital", "wrap.pdf"),
    sentinel: path.join(profileDir, "printcover.jpg") };
}

const byTestId = id => `[data-testid='${id}']`;
const state = (driver, id, attribute = "data-state") =>
  driver.findElement(By.css(byTestId(id))).getAttribute(attribute);
const press = async (driver, id, timeout = 20000) => {
  const element = await driver.wait(until.elementLocated(By.css(byTestId(id))), timeout,
    `control missing: ${id}`);
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
  await driver.wait(until.elementIsVisible(element), 5000, `${id} never became visible`);
  await element.click();
  return element;
};
const setInput = async (driver, id, value) => {
  const element = await driver.findElement(By.css(byTestId(id)));
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
  await element.click();
  // A controlled number input ignores programmatic assignment in WebKit; type like a user.
  for (let i = 0; i < 6; i++) await element.sendKeys(Key.BACK_SPACE);
  await element.sendKeys(value);
  await driver.wait(async () => (await element.getAttribute("value")) === value, 5000,
    `${id} did not take ${value}`);
};

const waitState = (driver, id, expected, timeout = 30000) =>
  driver.wait(async () => (await state(driver, id)) === expected, timeout,
    `${id} never became ${expected}`);
const text = async (driver, id) => (await driver.findElement(By.css(byTestId(id)))).getText();
// Print controls only exist under a selected cover output; EPUB is the default view.
const selectOutput = async (driver, profile) => {
  const select = await driver.wait(until.elementLocated(
    By.css(`${byTestId("cover-panel")} select`)), 20000, "Cover output selector missing");
  await driver.executeScript(
    "arguments[0].value = arguments[1]; arguments[0].dispatchEvent(new Event('change', { bubbles: true }));",
    select, profile);
  await driver.wait(until.elementLocated(By.css(byTestId("cover-print-setup"))), 20000,
    `print setup missing for ${profile}`);
};

async function startDriver(library) {
  const env = { ...process.env, IRIEBOOK_WORKSPACE: library,
    XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(port), "--native-port", String(port + 1)],
    { env });
  await ready(`http://127.0.0.1:${port}/status`, server);
  return server;
}

async function boot(library, label) {
  const session = await new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({ browserName: "wry",
      "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
  await session.manage().setTimeouts({ implicit: 0 });
  await session.wait(async () => (await session.findElements(By.css("[data-testid='book-item']"))).length >= 1,
    30000, `${label}: book list did not load`);
  return session;
}

async function openCoverPanel(driver, fixture) {
  const row = await driver.wait(until.elementLocated(
    By.css(`li[data-book-path='${fixture.manuscript}']`)), 20000, "seeded book row missing");
  await (await row.findElement(By.xpath(".//div[contains(@class,'font-medium')]"))).click();
  const tab = await driver.wait(until.elementLocated(By.css(byTestId("cover-panel-open"))), 20000,
    "Cover tab missing");
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", tab);
  await tab.click();
  return driver.wait(until.elementLocated(By.css(byTestId("cover-panel"))), 20000, "Cover panel missing");
}

try {
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  const vite = start(process.execPath,
    [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"],
    { cwd: ui });
  await ready("http://127.0.0.1:1420", vite);
  // ---- Pass case -------------------------------------------------------------
  const library = path.join(scratch, "library");
  const fixture = seedBook(library, "original", "E2E", { spineWidthMm: 19.05, foldSafety: 5.0 });
  let server = await startDriver(library);
  driver = await boot(library, "first");
  await openCoverPanel(driver, fixture);

  assert.equal((await driver.findElements(By.css(byTestId("cover-effective-cover")))).length, 0,
    "the removed effective-cover label must stay absent");
  assert.equal(await state(driver, "cover-adoption-state"), "preview");
  assert.equal(await state(driver, "cover-export-state"), "never_exported");
  assert.equal((await driver.findElements(By.css(byTestId("cover-legacy-profile-artwork")))).length, 0,
    "the removed legacy profile artwork label must stay absent");
  console.log("PANEL ok: legacy cover effective, preview state, never exported");

  const legacy = readFileSync(fixture.cover);
  const sentinel = readFileSync(fixture.sentinel);
  await press(driver, "cover-ebook-preview");
  const previewImage = await driver.wait(until.elementLocated(By.css(byTestId("cover-ebook-preview-image"))),
    30000, "front preview image missing");
  const previewSrc = await previewImage.getAttribute("src");
  assert.match(previewSrc, /previews(%2F|\/)front\.png/, "the preview must point at the staged PNG");
  assert.deepEqual(readFileSync(fixture.cover), legacy, "preview must not touch cover.jpg");
  assert.deepEqual(readFileSync(fixture.sentinel), sentinel, "preview must not touch printcover.jpg");
  assert.equal(await state(driver, "cover-adoption-state"), "preview");
  const previewFile = path.join(fixture.coverDir, "previews", "front.png");
  const previewBytes = readFileSync(previewFile);
  assert.deepEqual([...previewBytes.subarray(0, 8)], [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
    "the preview must be a PNG");
  const previewWidth = previewBytes.readUInt32BE(16);
  const previewHeight = previewBytes.readUInt32BE(20);
  assert.equal(previewWidth, 864, `preview width ${previewWidth}`);
  assert.equal(previewHeight, 1296, `preview height ${previewHeight}`);
  console.log("PREVIEW ok: PNG shown, cover.jpg byte-identical, still preview");

  await press(driver, "cover-use-as-ebook");
  await waitState(driver, "cover-adoption-state", "adopted");
  const adopted = readFileSync(fixture.cover);
  assert.notDeepEqual(adopted, legacy, "adoption must change cover.jpg");
  assert.equal(adopted[0], 0xFF, "the adopted cover must be JPEG");
  assert.equal(adopted[1], 0xD8);
  assert.equal((await driver.findElements(By.css(byTestId("cover-effective-cover")))).length, 0,
    "the removed effective-cover label must stay absent");
  assert.deepEqual(readFileSync(fixture.sentinel), sentinel, "adoption must not touch printcover.jpg");
  console.log("ADOPT ok: cover.jpg replaced with the previewed JPEG");

  // Save + reopen: labels and geometry persist; page count is typed for preview/export.
  // The EPUB view is the default; printer controls appear only under a cover output.
  await selectOutput(driver, "draft_2_digital");
  await setInput(driver, "cover-page-count", "320");
  await press(driver, "cover-save-setup");
  await driver.wait(async () => (await driver.findElements(By.css(byTestId("cover-error")))).length === 0,
    15000, "save must not surface an error");

  await press(driver, "cover-wrap-preview");
  const wrap = await driver.wait(until.elementLocated(By.css(byTestId("cover-wrap-preview-result"))),
    60000, "wrap preview result missing");
  const wrapPath = await wrap.getAttribute("data-path");
  assert.ok(wrapPath && existsSync(wrapPath), "the wrap preview PDF must exist");
  assert.deepEqual(readFileSync(fixture.cover), adopted, "wrap preview must not touch the ebook cover");
  assert.deepEqual(readFileSync(fixture.sentinel), sentinel, "wrap preview must not touch printcover.jpg");
  console.log("WRAP PREVIEW ok: separate PDF, ebook cover unchanged");

  await press(driver, "cover-wrap-export");
  await waitState(driver, "cover-export-state", "current", 60000);
  assert.ok(existsSync(fixture.exportPdf), "the exported wrap PDF must exist");
  assert.deepEqual(readFileSync(fixture.cover), adopted, "export must not touch the ebook cover");
  assert.deepEqual(readFileSync(fixture.sentinel), sentinel, "export must not touch printcover.jpg");
  const facts = await text(driver, "cover-export-facts");
  assert.match(facts, /320/, "export facts must show the page count used");
  console.log("EXPORT ok: PDF written, facts show 320 pages, ebook cover unchanged");

  // Freshness: a persisted geometry input change marks the export out of date. (For a
  // printer-given spine the page count is only carried by the export snapshot, so it is not the
  // right input to vary here.)
  await setInput(driver, "cover-spine-width", "19.5");
  await press(driver, "cover-save-setup");
  await waitState(driver, "cover-export-state", "out_of_date");
  console.log("FRESHNESS ok: changed spine width marks the export out of date");

  try { await driver.quit(); } catch { /* gone */ }
  driver = null;
  const reopened = await boot(library, "second");
  await openCoverPanel(reopened, fixture);
  await selectOutput(reopened, "draft_2_digital");
  const printer = await reopened.findElement(By.css(byTestId("cover-printer")));
  assert.equal(await printer.getAttribute("value"), "Synthetic printer",
    "setup labels must survive a restart");
  const pageAfter = await reopened.findElement(By.css(byTestId("cover-page-count")));
  assert.equal(await pageAfter.getAttribute("value"), "320",
    "the page count shown must be the exported snapshot value");
  const spineAfter = await reopened.findElement(By.css(byTestId("cover-spine-width")));
  assert.equal(await spineAfter.getAttribute("value"), "19.5",
    "the changed spine width must survive the restart");
  assert.equal(await state(reopened, "cover-export-state"), "out_of_date");
  // Adoption is a per-session fact: after reload the panel starts from "preview" again, while
  // the adopted file is still the effective book-root cover.
  assert.equal(await state(reopened, "cover-adoption-state"), "preview");
  assert.deepEqual(readFileSync(fixture.cover), adopted, "the adopted cover must survive the restart");
  console.log("REOPEN ok: labels, page count, export freshness and adopted file survived");

  // ---- Refusal case: print-only spine safety must not block the front --------
  const refusalLibrary = path.join(scratch, "refusal");
  const refusal = seedBook(refusalLibrary, "original", "SAFE", { spineWidthMm: 6.35, foldSafety: 5.0 });
  try { await reopened.quit(); } catch { /* gone */ }
  try { server.kill("SIGTERM"); } catch { /* gone */ }
  await new Promise(resolve => setTimeout(resolve, 1000));
  server = await startDriver(refusalLibrary);
  const refusalDriver = await boot(refusalLibrary, "refusal");
  await openCoverPanel(refusalDriver, refusal);
  const legacyRefusal = readFileSync(refusal.cover);
  const sentinelRefusal = readFileSync(refusal.sentinel);
  await press(refusalDriver, "cover-ebook-preview");
  await refusalDriver.wait(until.elementLocated(By.css(byTestId("cover-ebook-preview-image"))), 30000,
    "the ebook front must still render when print safety is impossible");
  assert.deepEqual(readFileSync(refusal.cover), legacyRefusal);
  await selectOutput(refusalDriver, "draft_2_digital");
  await setInput(refusalDriver, "cover-page-count", "320");
  await press(refusalDriver, "cover-wrap-export");
  const error = await refusalDriver.wait(until.elementLocated(By.css(byTestId("cover-error"))), 60000,
    "the spine-safety refusal must surface");
  const code = await error.getAttribute("data-error-code");
  const message = await error.getText();
  assert.equal(code, "spine_safety", `expected spine_safety, saw ${code}: ${message}`);
  assert.deepEqual(readFileSync(refusal.cover), legacyRefusal,
    "a refused print export must not adopt or change the cover");
  assert.deepEqual(readFileSync(refusal.sentinel), sentinelRefusal,
    "a refused print export must not touch printcover.jpg");
  console.log("REFUSAL ok: spine_safety surfaced, ebook front stayed valid");

  console.log(`PASS: native cover panel acceptance; fixtures at ${scratch}`);
} finally {
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
