#!/usr/bin/env node
// Native acceptance for off-main-thread direct wrap generation progress
// (off-main-thread export production 096fd30; single Generate wrap action
// production b75a440 / docs f1d0900).
// Seeds a synthetic book, delays the first designcraft-cli invocation during generation,
// and verifies the webview paints the busy spinner/status and stays responsive before
// the worker finishes, then clears progress and writes wrap.pdf + measurements sidecar.
// Fixtures come from scripts/designcraft-cover-fixture.py (COVER_FIXTURE_DIR). No production edit.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import {
  chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync,
  writeFileSync, writeSync,
} from "node:fs";
import { spawn, spawnSync } from "node:child_process";
import path from "node:path";
import { Builder, By, Key, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";

const ui = path.resolve(import.meta.dirname, "..");
const fixtureDir = process.env.COVER_FIXTURE_DIR || "/tmp/opencode/dc-native";
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
const port = Number(process.env.COVER_EXPORT_PROGRESS_PORT || 9695);
const scratch = mkdtempSync("/tmp/opencode/cover-export-progress-e2e-");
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
  const profileDir = path.join(book, "profiles", "pdf", "draft_2_digital");
  mkdirSync(profileDir, { recursive: true });
  writeFileSync(path.join(profileDir, "printcover.jpg"), legacyJpeg);
  const coverDir = path.join(book, ".iriebook", "covers");
  mkdirSync(coverDir, { recursive: true });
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
    interior_page_count: pageCount,
    last_export: null,
    pdf_profiles: {
      draft_2_digital: {
        print_setup: { ...printSetup, trim_mm: { width: 139.7, height: 215.9 } },
        interior_page_count: null,
        last_export: null,
      },
    },
  };
  writeFileSync(path.join(coverDir, "config.json"), JSON.stringify(config, null, 2));
  return {
    book, manuscript: path.join(book, "novel.md"), cover: path.join(book, "cover.jpg"),
    coverDir, exportPdf: path.join(coverDir, "exports", "draft_2_digital", "wrap.pdf"),
    measurements: path.join(coverDir, "exports", "draft_2_digital", "wrap-measurements.txt"),
  };
}

const byTestId = id => `[data-testid='${id}']`;
const debug = message => writeSync(2, `[debug] ${message}\n`);
process.on("unhandledRejection", reason => {
  debug(`ignored late driver rejection: ${reason?.name ?? "Error"}: ${reason?.message ?? reason}`);
});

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
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw lastError ?? new Error(`${id} did not expose ${attribute}`);
};
const setInput = async (driver, id, value) => {
  const deadline = Date.now() + 20000;
  let lastError;
  while (Date.now() < deadline) {
    try {
      const element = await driver.findElement(By.css(byTestId(id)));
      await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
      await element.click();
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
const selectOutput = async (driver, profile) => {
  const deadline = Date.now() + 20000;
  let lastError;
  while (Date.now() < deadline) {
    try {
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

async function bootAndOpenCover(library) {
  const env = {
    ...process.env,
    IRIEBOOK_WORKSPACE: library,
    XDG_CONFIG_HOME: path.join(scratch, "config"),
    XDG_DATA_HOME: path.join(scratch, "data"),
  };
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(port), "--native-port", String(port + 1)],
    { env });
  await ready(`http://127.0.0.1:${port}/status`, server);
  const session = await new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({ browserName: "wry",
      "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
  await session.manage().setTimeouts({ implicit: 0 });
  await session.wait(async () => (await session.findElements(By.css("[data-testid='book-item']"))).length >= 1,
    30000, "book list did not load");
  await session.wait(until.elementLocated(By.css("[data-testid='cover-panel-open']")), 20000,
    "cover tab control missing");
  await press(session, "cover-panel-open");
  await session.wait(until.elementLocated(By.css(byTestId("cover-panel"))), 20000,
    "cover panel missing");
  return session;
}

let stage = "init";
try {
  stage = "build";
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  const vite = start(process.execPath,
    [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"],
    { cwd: ui });
  await ready("http://127.0.0.1:1420", vite);

  stage = "seed";
  const library = path.join(scratch, "library");
  const fixture = seedBook(library, "original", "E2E", { spineWidthMm: 19.05, foldSafety: 5.0 });

  const realCli = spawnSync("which", ["designcraft-cli"], { encoding: "utf8" }).stdout.trim();
  assert.ok(realCli, "designcraft-cli must be installed");
  const shimDir = path.join(scratch, "bin");
  const flag = path.join(scratch, "slow-export.flag");
  const trace = path.join(scratch, "slow-export.trace");
  mkdirSync(shimDir, { recursive: true });
  const shim = path.join(shimDir, "designcraft-cli");
  writeFileSync(shim, `#!/bin/sh
printf 'call %s\\n' "$*" >> '${trace}'
if [ -f '${flag}' ]; then
  rm -f '${flag}'
  printf 'slow\\n' >> '${trace}'
  sleep 4
fi
exec '${realCli}' "$@"
`);
  chmodSync(shim, 0o755);

  stage = "driver";
  process.env.PATH = `${shimDir}:${process.env.PATH ?? ""}`;
  driver = await bootAndOpenCover(library);
  await selectOutput(driver, "draft_2_digital");
  await setInput(driver, "cover-page-count", "320");
  await press(driver, "cover-save-setup");
  await driver.wait(async () => (await driver.findElements(By.css(byTestId("cover-error")))).length === 0,
    15000, "save setup must not error");
  const coverBytes = readFileSync(fixture.cover);

  stage = "export-pending";
  writeFileSync(flag, "1");
  const clickedAt = Date.now();
  await press(driver, "cover-wrap-export");
  let busy;
  const busyDeadline = Date.now() + 2500;
  while (Date.now() < busyDeadline) {
    const snapshot = await driver.executeScript(`
      const button = document.querySelector("[data-testid='cover-wrap-export']");
      const status = document.querySelector("[data-testid='cover-wrap-export-loading']");
      const spinner = document.querySelector("[data-testid='cover-wrap-export-spinner']");
      const preview = document.querySelector("[data-testid='cover-wrap-preview']");
      const previewLink = document.querySelector("[data-testid='cover-open-wrap-preview']");
      const proofLink = document.querySelector("[data-testid='cover-open-printed-edges-preview']");
      const save = document.querySelector("[data-testid='cover-save-setup']");
      return {
        hasStatus: Boolean(status),
        statusRole: status?.getAttribute("role") ?? null,
        statusLive: status?.getAttribute("aria-live") ?? null,
        statusText: status?.textContent?.trim() ?? null,
        busy: button?.getAttribute("aria-busy") ?? null,
        label: button?.textContent?.trim() ?? null,
        disabled: button ? button.disabled : null,
        spinnerClass: spinner?.getAttribute("class") ?? null,
        hasPreview: Boolean(preview),
        hasPreviewLink: Boolean(previewLink),
        hasProofLink: Boolean(proofLink),
        saveDisabled: save ? save.disabled : null,
      };
    `);
    if (snapshot.hasStatus) {
      busy = { ...snapshot, elapsed: Date.now() - clickedAt, exportExists: existsSync(fixture.exportPdf) };
      break;
    }
    await new Promise(resolve => setTimeout(resolve, 40));
  }
  assert.ok(busy, "generation busy status did not paint before the delayed worker finished");
  assert.equal(busy.exportExists, false,
    "busy state must be observable while wrap.pdf has not been written yet");
  assert.equal(busy.busy, "true");
  assert.equal(busy.label, "Generating wrap…");
  assert.equal(busy.disabled, true);
  assert.equal(busy.statusRole, "status");
  assert.equal(busy.statusLive, "polite");
  assert.equal(busy.statusText, "The renderer is working — this can take a moment.");
  assert.match(busy.spinnerClass ?? "", /motion-safe:animate-spin/);
  assert.equal(busy.hasPreview, false, "the removed wrap preview button must stay absent");
  assert.equal(busy.hasPreviewLink, false, "no stored wrap preview link may appear");
  assert.equal(busy.hasProofLink, false, "no edge proof link may appear");
  assert.equal(busy.saveDisabled, true, "save setup must be disabled during generation");
  console.log(`BUSY ok: painted in ${busy.elapsed}ms before delayed generate completed`);

  stage = "export-complete";
  try {
    await driver.wait(async () => (await readAttribute(driver, "cover-export-state", "data-state")) === "current",
      20000, "cover export never became current");
  } catch (error) {
    const dump = await driver.executeScript(`
      const error = document.querySelector("[data-testid='cover-error']");
      const button = document.querySelector("[data-testid='cover-wrap-export']");
      const state = document.querySelector("[data-testid='cover-export-state']");
      return { errorCode: error?.getAttribute("data-error-code") ?? null,
        errorText: error?.textContent?.trim() ?? null,
        button: button?.textContent?.trim() ?? null, busy: button?.getAttribute("aria-busy") ?? null,
        state: state?.getAttribute("data-state") ?? null };
    `);
    debug(`export diagnostics ${JSON.stringify(dump)} trace=${existsSync(trace) ? readFileSync(trace, "utf8") : "missing"}`);
    throw error;
  }
  const completedElapsed = Date.now() - clickedAt;
  assert.ok(completedElapsed >= 3500, `export completed too early to prove delayed worker: ${completedElapsed}ms`);
  assert.ok(existsSync(trace), "designcraft-cli was not invoked by the export");
  assert.ok(readFileSync(trace, "utf8").includes("slow"), "slow export shim was not consumed");
  assert.ok(existsSync(fixture.exportPdf), "wrap.pdf missing after export");
  assert.ok(existsSync(fixture.measurements), "wrap-measurements.txt missing after export");
  assert.deepEqual(readFileSync(fixture.cover), coverBytes, "export must not change cover.jpg");
  assert.equal(await readAttribute(driver, "cover-wrap-export", "aria-busy"), "false");
  assert.equal((await driver.findElements(By.css(byTestId("cover-wrap-export-loading")))).length, 0,
    "export busy status must clear after completion");
  const final = await driver.executeScript(`
    const button = document.querySelector("[data-testid='cover-wrap-export']");
    const preview = document.querySelector("[data-testid='cover-wrap-preview']");
    return { label: button?.textContent?.trim() ?? null, disabled: button ? button.disabled : null,
      hasPreview: Boolean(preview) };
  `);
  assert.equal(final.label, "Generate wrap");
  assert.equal(final.disabled, false);
  assert.equal(final.hasPreview, false, "the removed wrap preview button must stay absent");
  console.log(`PASS: native direct wrap generation progress in ${completedElapsed}ms; exports at ${fixture.coverDir}/exports/draft_2_digital`);
  stage = "done";
} finally {
  if (stage !== "done") console.error(`[STAGE] cover export progress failed during: ${stage}`);
  if (driver) { try { await driver.quit(); } catch { /* gone */ } }
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
