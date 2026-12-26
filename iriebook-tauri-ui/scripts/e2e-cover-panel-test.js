#!/usr/bin/env node
// Native acceptance for the DesignCraft Cover panel.
//
// Seeds a synthetic book with a contract-compliant template and a deterministic legacy JPEG, then
// verifies the disk facts the contract makes: preview never adopts, explicit adoption changes the
// book-root cover, setup survives a restart, direct wrap generation writes the export and
// measurements without a preview stage (leaving old preview files untouched), the wrap is
// independent of the ebook cover, freshness flips, and a print-only spine-safety refusal does not
// block the ebook front.
//
// Fixtures come from scripts/designcraft-cover-fixture.py (COVER_FIXTURE_DIR). No production edit.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync, writeSync } from "node:fs";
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
  // Cover designs live in the workspace library now (designs/<name>.designcraft)
  // and the book config references them by name + SHA-256 (config version 2).
  const designsDir = path.join(library, "designs");
  mkdirSync(designsDir, { recursive: true });
  const template = path.join(fixtureDir, `${templateName}.designcraft`);
  assert.ok(existsSync(template), `fixture template missing: ${template}`);
  const designPath = path.join(designsDir, `${templateName}.designcraft`);
  copyFileSync(template, designPath);
  const sha = createHash("sha256").update(readFileSync(designPath)).digest("hex");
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
    version: 2,
    design: { name: templateName, sha256: sha },
    print_setup: printSetup,
    interior_page_count: null,
    last_export: null,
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
  // Old preview-stage files from before direct generation stay on disk untouched.
  const previewDir = path.join(coverDir, "previews", "draft_2_digital");
  mkdirSync(previewDir, { recursive: true });
  const oldWrapPreview = path.join(previewDir, "wrap-preview.pdf");
  const oldEdgeProof = path.join(previewDir, "printed-edges-preview.pdf");
  writeFileSync(oldWrapPreview, "stale wrap preview sentinel\n");
  writeFileSync(oldEdgeProof, "stale edge proof sentinel\n");
  return { book, manuscript: path.join(book, "novel.md"), cover: path.join(book, "cover.jpg"),
    coverDir, exportPdf: path.join(coverDir, "exports", "draft_2_digital", "wrap.pdf"),
    measurements: path.join(coverDir, "exports", "draft_2_digital", "wrap-measurements.txt"),
    oldWrapPreview, oldEdgeProof,
    sentinel: path.join(profileDir, "printcover.jpg") };
}

const byTestId = id => `[data-testid='${id}']`;
const debug = message => writeSync(2, `[debug] ${message}\n`);
// WebKitWebDriver can leave a findElement/isDisplayed promise pending when a
// session is quit; its later rejection is a driver artifact, not a test result.
// Contain it so it cannot abort the next session, while real assertions still
// throw normally.
process.on("unhandledRejection", reason => {
  debug(`ignored late driver rejection: ${reason?.name ?? "Error"}: ${reason?.message ?? reason}`);
});
const state = (driver, id, attribute = "data-state") =>
  driver.findElement(By.css(byTestId(id))).getAttribute(attribute);
// React re-renders replace nodes between findElement and use. Re-locate the
// control on every attempt instead of holding a handle across the click.
const clickControl = async (driver, locator, label, timeout = 20000) => {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      const element = await driver.findElement(locator);
      await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
      await driver.wait(until.elementIsVisible(element), 2000, `${label} never became visible`);
      await element.click();
      return element;
    } catch (error) {
      lastError = error;
      debug(`click ${label} attempt failed: ${error.name}: ${error.message}`);
      if (!["StaleElementReferenceError", "NoSuchElementError", "ElementNotInteractableError",
        "ElementClickInterceptedError"].includes(error.name)) throw error;
      await new Promise(resolve => setTimeout(resolve, 150));
    }
  }
  throw lastError ?? new Error(`control missing: ${label}`);
};
const press = (driver, id, timeout = 20000) =>
  clickControl(driver, By.css(byTestId(id)), id, timeout);
const readAttribute = async (driver, id, attribute, timeout = 15000) => {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      const elements = await driver.findElements(By.css(byTestId(id)));
      if (elements.length > 0) return await elements[0].getAttribute(attribute);
    } catch (error) {
      lastError = error;
      if (!["StaleElementReferenceError", "NoSuchElementError"].includes(error.name)) throw error;
    }
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw lastError ?? new Error(`${id} did not appear`);
};
const setInput = async (driver, id, value) => {
  const deadline = Date.now() + 20000;
  let lastError;
  while (Date.now() < deadline) {
    try {
      const element = await driver.findElement(By.css(byTestId(id)));
      await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
      await element.click();
      // A controlled number input ignores programmatic assignment in WebKit; type like a user.
      for (let i = 0; i < 6; i++) await element.sendKeys(Key.BACK_SPACE);
      await element.sendKeys(value);
      await driver.wait(async () => (await element.getAttribute("value")) === value, 5000,
        `${id} did not take ${value}`);
      return;
    } catch (error) {
      lastError = error;
      if (!["StaleElementReferenceError", "NoSuchElementError", "ElementNotInteractableError",
        "ElementClickInterceptedError"].includes(error.name)) throw error;
      await new Promise(resolve => setTimeout(resolve, 150));
    }
  }
  throw lastError ?? new Error(`input missing: ${id}`);
};

const waitState = (driver, id, expected, timeout = 30000) =>
  driver.wait(async () => (await state(driver, id)) === expected, timeout,
    `${id} never became ${expected}`);
const text = async (driver, id) => (await driver.findElement(By.css(byTestId(id)))).getText();
// Print controls only exist under a selected cover output; EPUB is the default view.
const selectOutput = async (driver, profile) => {
  const deadline = Date.now() + 20000;
  let lastError;
  while (Date.now() < deadline) {
    try {
      // The panel now has several selects (design, output, binding). Pick the
      // one whose options include the requested profile instead of position.
      const select = await driver.executeScript(`
        return [...document.querySelectorAll("[data-testid='cover-panel'] select")]
          .find(element => [...element.options].some(option => option.value === arguments[0])) ?? null;
      `, profile);
      if (!select) {
        await new Promise(resolve => setTimeout(resolve, 150));
        continue;
      }
      await driver.executeScript(
        "arguments[0].value = arguments[1]; arguments[0].dispatchEvent(new Event('change', { bubbles: true }));",
        select, profile);
      await driver.wait(until.elementLocated(By.css(byTestId("cover-print-setup"))), 20000,
        `print setup missing for ${profile}`);
      return;
    } catch (error) {
      lastError = error;
      if (!["StaleElementReferenceError", "NoSuchElementError"].includes(error.name)) throw error;
      await new Promise(resolve => setTimeout(resolve, 150));
    }
  }
  throw lastError ?? new Error(`cover output selector missing for ${profile}`);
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
  stage = "cover:row-wait";
  const row = await driver.wait(until.elementLocated(
    By.css(`li[data-book-path='${fixture.manuscript}']`)), 20000, "seeded book row missing");
  try {
    stage = "cover:title-click";
    await clickControl(driver, By.xpath(
      `//li[@data-book-path='${fixture.manuscript}']//div[contains(@class,'font-medium')]`),
      "book title", 8000);
  } catch (error) {
    debug(`book row dump ${JSON.stringify(await driver.executeScript(`
      const row = document.querySelector("li[data-book-path]");
      return {
        rowHtml: row?.outerHTML.slice(0, 900) ?? null,
        titles: row ? [...row.querySelectorAll("div")].map(d => ({ cls: d.className, text: d.textContent?.trim().slice(0, 30), displayed: !!d.offsetParent })).slice(0, 12) : [],
        body: document.body.innerText.slice(0, 400),
      };
    `))}`);
    throw error;
  }
  try {
    stage = "cover:tab-press";
    await press(driver, "cover-panel-open");
  } catch (error) {
    debug(`cover tab press failed: ${error.name}: ${error.message}`);
    try {
      const dump = await driver.executeScript(`
        return {
          rows: document.querySelectorAll("li[data-testid='book-item']").length,
          metadata: Boolean(document.querySelector("[data-testid='metadata-view']")),
          tabs: [...document.querySelectorAll("[role='tab'], button")].slice(0, 20)
            .map(element => ({ text: element.textContent?.trim().slice(0, 30), testid: element.getAttribute("data-testid"), displayed: !!element.offsetParent })),
          body: document.body.innerText.slice(0, 400),
        };
      `);
      debug(`cover tab dump ${JSON.stringify(dump)}`);
    } catch (dumpError) {
      debug(`cover tab dump failed: ${dumpError.name}: ${dumpError.message}`);
    }
    throw error;
  }
  const deadline = Date.now() + 20000;
  while (Date.now() < deadline) {
    try {
      const panels = await driver.findElements(By.css(byTestId("cover-panel")));
      if (panels.length > 0) return panels[0];
    } catch (error) {
      debug(`cover panel poll failed: ${error.name}: ${error.message}`);
    }
    await new Promise(resolve => setTimeout(resolve, 200));
  }
  try {
    const dump = await driver.executeScript(`
      return {
        metadata: Boolean(document.querySelector("[data-testid='metadata-view']")),
        coverTab: [...document.querySelectorAll("[data-testid='cover-panel-open']")]
          .map(element => ({ selected: element.getAttribute("aria-selected"), displayed: !!element.offsetParent })),
        tabs: [...document.querySelectorAll("[role='tab']")]
          .map(element => ({ text: element.textContent?.trim().slice(0, 30), testid: element.getAttribute("data-testid"), selected: element.getAttribute("aria-selected") })),
        body: document.body.innerText.slice(0, 400),
      };
    `);
    debug(`cover panel dump ${JSON.stringify(dump)}`);
  } catch (dumpError) {
    debug(`cover panel dump failed: ${dumpError.name}: ${dumpError.message}`);
  }
  throw new Error("Cover panel missing");
}

let stage = "init";
try {
  stage = "build";
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  const vite = start(process.execPath,
    [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"],
    { cwd: ui });
  await ready("http://127.0.0.1:1420", vite);
  // ---- Pass case -------------------------------------------------------------
  stage = "seed-pass";
  const library = path.join(scratch, "library");
  const fixture = seedBook(library, "original", "E2E", { spineWidthMm: 19.05, foldSafety: 5.0 });
  // The refusal book lives in the same workspace so the refusal journey needs no
  // second driver/session; its SAFE design is print-only unsafe, the front is fine.
  const refusal = seedBook(library, "refusal-original", "SAFE", { spineWidthMm: 6.35, foldSafety: 5.0 });
  stage = "boot-first";
  await startDriver(library);
  driver = await boot(library, "first");
  stage = "open-cover-panel-first";
  await openCoverPanel(driver, fixture);
  stage = "cover-panel-loaded";
  await driver.wait(async () => {
    const adoption = await driver.findElements(By.css(byTestId("cover-adoption-state")));
    const error = await driver.findElements(By.css(byTestId("cover-error")));
    return adoption.length > 0 || error.length > 0;
  }, 15000, "the cover panel neither loaded nor reported an error");
  const panelErrors = await driver.findElements(By.css(byTestId("cover-error")));
  if (panelErrors.length > 0) {
    debug(`panel error ${await panelErrors[0].getAttribute("data-error-code")}: ${await panelErrors[0].getText()}`);
  }

  assert.equal((await driver.findElements(By.css(byTestId("cover-effective-cover")))).length, 0,
    "the removed effective-cover label must stay absent");
  assert.equal(await state(driver, "cover-adoption-state"), "preview");
  // The wrap section is scoped to a selected PDF profile; before one is chosen
  // there is no export state to read (production ce36596).
  assert.equal((await driver.findElements(By.css(byTestId("cover-export-state")))).length, 0,
    "the wrap section must stay hidden until a print output is selected");
  assert.equal((await driver.findElements(By.css(byTestId("cover-legacy-profile-artwork")))).length, 0,
    "the removed legacy profile artwork label must stay absent");
  console.log("PANEL ok: legacy cover effective, preview state, wrap hidden until output selected");

  const legacy = readFileSync(fixture.cover);
  const sentinel = readFileSync(fixture.sentinel);
  stage = "front-preview";
  await press(driver, "cover-ebook-preview");
  let previewImage;
  try {
    previewImage = await driver.wait(until.elementLocated(By.css(byTestId("cover-ebook-preview-image"))),
      30000, "front preview image missing");
  } catch (error) {
    const dump = await driver.executeScript(`
      const error = document.querySelector("[data-testid='cover-error']");
      const button = document.querySelector("[data-testid='cover-ebook-preview']");
      return {
        errorCode: error?.getAttribute("data-error-code") ?? null,
        errorText: error?.textContent?.trim() ?? null,
        buttonDisabled: button ? button.disabled : null,
        busy: button?.getAttribute("aria-busy") ?? null,
        body: document.body.innerText.slice(0, 500),
      };
    `);
    debug(`front preview failure ${JSON.stringify(dump)}`);
    throw error;
  }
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
  assert.equal(await state(driver, "cover-export-state"), "never_exported",
    "a selected print output starts out never exported");
  await setInput(driver, "cover-page-count", "320");
  await press(driver, "cover-save-setup");
  await driver.wait(async () => (await driver.findElements(By.css(byTestId("cover-error")))).length === 0,
    15000, "save must not surface an error");

  await driver.wait(async () => {
    const buttons = await driver.findElements(By.css(byTestId("cover-wrap-export")));
    return buttons.length > 0 && await buttons[0].isEnabled();
  }, 20000, "direct generate wrap did not become enabled");
  assert.equal((await driver.findElements(By.css(byTestId("cover-wrap-preview")))).length, 0,
    "the removed wrap preview button must stay absent");
  assert.equal(await (await driver.findElement(By.css(byTestId("cover-wrap-export")))).getText(),
    "Generate wrap", "the single wrap action must be labeled Generate wrap");
  const oldWrapPreview = readFileSync(fixture.oldWrapPreview);
  const oldEdgeProof = readFileSync(fixture.oldEdgeProof);
  await press(driver, "cover-wrap-export");
  await waitState(driver, "cover-export-state", "current", 60000);
  assert.ok(existsSync(fixture.exportPdf), "Generate wrap must write wrap.pdf directly");
  assert.ok(existsSync(fixture.measurements), "Generate wrap must write the measurements sidecar");
  assert.deepEqual(readFileSync(fixture.cover), adopted, "wrap generation must not touch the ebook cover");
  assert.deepEqual(readFileSync(fixture.sentinel), sentinel, "wrap generation must not touch printcover.jpg");
  assert.deepEqual(readFileSync(fixture.oldWrapPreview), oldWrapPreview,
    "old wrap preview files on disk must be left untouched");
  assert.deepEqual(readFileSync(fixture.oldEdgeProof), oldEdgeProof,
    "old edge proof files on disk must be left untouched");
  for (const removed of ["cover-wrap-preview", "cover-open-wrap-preview", "cover-open-printed-edges-preview"]) {
    assert.equal((await driver.findElements(By.css(byTestId(removed)))).length, 0,
      `${removed} must stay absent after direct generation`);
  }
  const facts = await text(driver, "cover-export-facts");
  assert.match(facts, /320/, "export facts must show the page count used");
  console.log("GENERATE ok: direct wrap.pdf + measurements written, facts show 320 pages, ebook cover and old preview files untouched");

  // Freshness: a persisted geometry input change marks the export out of date. (For a
  // printer-given spine the page count is only carried by the export snapshot, so it is not the
  // right input to vary here.)
  await setInput(driver, "cover-spine-width", "19.5");
  await press(driver, "cover-save-setup");
  await waitState(driver, "cover-export-state", "out_of_date");
  console.log("FRESHNESS ok: changed spine width marks the export out of date");

  try { await driver.quit(); } catch { /* gone */ }
  driver = null;
  stage = "reopen-boot";
  const reopened = await boot(library, "second");
  stage = "reopen-open";
  await openCoverPanel(reopened, fixture);
  stage = "reopen-select";
  await selectOutput(reopened, "draft_2_digital");
  stage = "reopen-inputs";
  // The profile panel re-renders after selection; read each field with
  // re-location instead of holding an input handle across that render.
  const printerValue = await readAttribute(reopened, "cover-printer", "value");
  const pageValue = await readAttribute(reopened, "cover-page-count", "value");
  const spineValue = await readAttribute(reopened, "cover-spine-width", "value");
  assert.equal(printerValue, "Synthetic printer",
    "setup labels must survive a restart");
  assert.equal(pageValue, "320",
    "the page count shown must be the exported snapshot value");
  assert.equal(spineValue, "19.5",
    "the changed spine width must survive the restart");
  assert.equal(await readAttribute(reopened, "cover-export-state", "data-state"), "out_of_date");
  // Adoption is a per-session fact: the panel starts from "preview" again while
  // the adopted file stays the effective book-root cover. The ebook section (and
  // its adoption label) is hidden while a print output is selected, so switch
  // the output back to the ebook first.
  const outputSelect = await reopened.executeScript(`
    return [...document.querySelectorAll("[data-testid='cover-panel'] select")]
      .find(element => [...element.options].some(option => option.value === "draft_2_digital")) ?? null;
  `);
  assert(outputSelect, "the cover output selector must still exist after reopen");
  await reopened.executeScript(
    "arguments[0].value = ''; arguments[0].dispatchEvent(new Event('change', { bubbles: true }));",
    outputSelect);
  assert.equal(await readAttribute(reopened, "cover-adoption-state", "data-state"), "preview");
  assert.deepEqual(readFileSync(fixture.cover), adopted, "the adopted cover must survive the restart");
  console.log("REOPEN ok: labels, page count, export freshness and adopted file survived");

  // ---- Refusal case: print-only spine safety must not block the front --------
  stage = "refusal";
  await openCoverPanel(reopened, refusal);
  const legacyRefusal = readFileSync(refusal.cover);
  const sentinelRefusal = readFileSync(refusal.sentinel);
  await press(reopened, "cover-ebook-preview");
  await reopened.wait(until.elementLocated(By.css(byTestId("cover-ebook-preview-image"))), 30000,
    "the ebook front must still render when print safety is impossible");
  assert.deepEqual(readFileSync(refusal.cover), legacyRefusal);
  await selectOutput(reopened, "draft_2_digital");
  await setInput(reopened, "cover-page-count", "320");
  await press(reopened, "cover-save-setup");
  await press(reopened, "cover-wrap-export");
  const error = await reopened.wait(until.elementLocated(By.css(byTestId("cover-error"))), 60000,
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
  stage = "done";
} finally {
  if (stage !== "done") console.error(`[STAGE] cover panel failed during: ${stage}`);
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
