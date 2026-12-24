#!/usr/bin/env node
// Native acceptance for printed edge artwork (production 97213be).
//
// Seeds a workspace with books that own a full wrap picture and three
// solid-colour edge pictures, exports through the Cover tab, and reads the real
// printed_edges.pdf: three PDF/X-1a pages, landscape top/bottom and portrait
// fore-edge geometry from the resolved block thickness, the picture covering the
// bleed, independent profile files, a best-effort failure that keeps the wrap
// and the previous edges, and the no-wrap / partial-set gates. It also pins the
// disposable edge proof "Generate wrap" writes beside the wrap without
// recording or publishing anything, and that a failed proof keeps the wrap and
// the last good proof. No production edit.
import assert from "node:assert/strict";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, symlinkSync, writeFileSync } from "node:fs";
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { homedir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const workspaceRoot = path.resolve(ui, "..");
const starter = path.join(workspaceRoot, "iriebook/resources/cover-starter.designcraft");
const coverFixture = path.join(ui, "scripts/fixtures/cover-preview.jpg");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
const port = Number(process.env.PRINTED_EDGES_DRIVER_PORT || 9689);
const vitePort = 1420;

assert(existsSync(nativeDriver), `Native acceptance requires WebKitWebDriver; missing ${nativeDriver}`);
assert(existsSync(starter), `Bundled starter is missing: ${starter}`);
assert(existsSync(coverFixture), `Cover fixture is missing: ${coverFixture}`);
for (const tool of ["pdfinfo", "pdftoppm", "designcraft-cli"]) {
  const probe = spawnSync(tool, ["--version"], { encoding: "utf8" });
  assert(probe.error === undefined, `Native acceptance requires ${tool}`);
}
const magickBin = spawnSync("magick", ["-version"], { encoding: "utf8" }).status === 0 ? "magick" : "convert";
assert(spawnSync(magickBin, ["-version"], { encoding: "utf8" }).status === 0,
  `Native acceptance requires ImageMagick (${magickBin})`);

const temp = mkdtempSync("/tmp/opencode/printed-edges-");
const library = path.join(temp, "library");
const isolatedData = path.join(temp, "data");
mkdirSync(isolatedData, { recursive: true });
const fontDir = path.join(homedir(), ".local/share/fonts");
assert(existsSync(fontDir), `Starter fonts are required at ${fontDir}`);
symlinkSync(fontDir, path.join(isolatedData, "fonts"), "dir");
const env = {
  ...process.env,
  IRIEBOOK_WORKSPACE: library,
  XDG_CONFIG_HOME: path.join(temp, "config"),
  XDG_DATA_HOME: isolatedData,
};
const DESIGN_NAME = "IrieBook Starter";
const DESIGN_SHA = createHash("sha256").update(readFileSync(starter)).digest("hex");

const MM_PER_INCH = 25.4;
const mmToPt = mm => (mm / MM_PER_INCH) * 72;
const sha256 = file => createHash("sha256").update(readFileSync(file)).digest("hex");

// Distinct solid pictures so page order and bleed coverage are visible in the
// rendered pixels, not only in the boxes.
const EDGE_COLOURS = {
  top: { hex: "#c22018", rgb: [194, 32, 24] },
  side: { hex: "#1e9c40", rgb: [30, 156, 64] },
  bottom: { hex: "#2038b8", rgb: [32, 56, 184] },
};
const EDGE_FILE = { top: "cover-edge-top.jpg", side: "cover-edge-side.jpg", bottom: "cover-edge-bottom.jpg" };

function solidJpeg(file, colour) {
  const result = spawnSync(magickBin, ["-size", "900x600", `xc:${colour}`, file], { encoding: "utf8" });
  assert.equal(result.status, 0, `${magickBin} failed to write ${file}: ${result.stderr}`);
}

function setup({ trim, bleed, spine }) {
  return {
    binding: "perfect_bound",
    printer: "Synthetic printer",
    interior_paper: "Cream 80",
    cover_stock: "Matte 300",
    cover_finish: "Matte",
    trim_mm: { width: trim.width, height: trim.height },
    bleed_mm: { top: bleed, right: bleed, bottom: bleed, left: bleed },
    fold_safety_mm: 0.0,
    minimum_spine_lettering_mm: 0.0,
    spine,
    use_front_artwork_on_wrap: false,
  };
}

const perPage = (pageCount, thickness = 0.1) => ({ kind: "per_page", page_count: pageCount, thickness_per_page_mm: thickness, allowance_mm: 0.0 });

function seedBook({ key, profiles, withWrap = true, edges = ["top", "side", "bottom"] }) {
  const book = path.join(library, key);
  mkdirSync(book, { recursive: true });
  writeFileSync(path.join(book, "novel.md"), "# One\n\nFirst synthetic chapter.\n\n# Two\n\nSecond synthetic chapter.\n");
  writeFileSync(path.join(book, "metadata.yaml"),
    `title: ${key}\nauthor: Coverage Acceptance\nlanguage: en\n`);
  copyFileSync(coverFixture, path.join(book, "cover.jpg"));
  if (withWrap) copyFileSync(coverFixture, path.join(book, "cover-wrap.jpg"));
  for (const edge of edges) solidJpeg(path.join(book, EDGE_FILE[edge]), EDGE_COLOURS[edge].hex);

  const coverDir = path.join(book, ".iriebook", "covers");
  mkdirSync(coverDir, { recursive: true });
  const firstProfile = profiles[0];
  const config = {
    format: "iriebook-designcraft-cover",
    version: 2,
    design: { name: DESIGN_NAME, sha256: DESIGN_SHA },
    print_setup: setup({ trim: firstProfile.trim, bleed: firstProfile.bleed, spine: perPage(firstProfile.pageCount, firstProfile.thickness) }),
    interior_page_count: firstProfile.pageCount,
    last_export: null,
    pdf_profiles: {},
  };
  for (const profile of profiles) {
    config.pdf_profiles[profile.key] = {
      print_setup: setup({ trim: profile.trim, bleed: profile.bleed, spine: perPage(profile.pageCount, profile.thickness) }),
      interior_page_count: profile.pageCount,
      last_export: null,
    };
  }
  writeFileSync(path.join(coverDir, "config.json"), JSON.stringify(config, null, 2));
  return {
    key,
    pageCount: firstProfile.pageCount,
    book,
    manuscript: path.join(book, "novel.md"),
    edgeFile: Object.fromEntries(Object.entries(EDGE_FILE).map(([edge, name]) => [edge, path.join(book, name)])),
    edgePdf: profile => path.join(coverDir, "exports", profile, "printed_edges.pdf"),
    edgeProofPdf: profile => path.join(coverDir, "previews", profile, "printed-edges-preview.pdf"),
    wrapPreviewPdf: profile => path.join(coverDir, "previews", profile, "wrap-preview.pdf"),
    wrapPdf: profile => path.join(coverDir, "exports", profile, "wrap.pdf"),
    configPath: path.join(coverDir, "config.json"),
    receiptsPath: path.join(coverDir, "exports", "receipts.json"),
  };
}

function seedLibrary() {
  mkdirSync(library, { recursive: true });
  const designs = path.join(library, "designs");
  mkdirSync(designs, { recursive: true });
  copyFileSync(starter, path.join(designs, `${DESIGN_NAME}.designcraft`));
  const draft = (pageCount) => ({ key: "draft_2_digital", trim: { width: 139.7, height: 215.9 }, bleed: 3.175, pageCount });
  const bookbite = (pageCount) => ({ key: "bookbite", trim: { width: 148.0, height: 210.0 }, bleed: 3.0, pageCount, thickness: 0.12 });
  // Distinct page counts let the journey prove it is reading the newly opened
  // book, not a stale panel from the previous one.
  return [
    seedBook({ key: "edges", profiles: [draft(320), bookbite(320)] }),
    seedBook({ key: "failure", profiles: [draft(321)] }),
    seedBook({ key: "partial", profiles: [draft(322)], edges: ["top", "side"] }),
    seedBook({ key: "frontonly", profiles: [draft(323)], withWrap: false }),
    seedBook({ key: "prooffail", profiles: [draft(324)] }),
  ];
}

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "inherit", env, ...options });
  child.on("error", error => console.error(`[printed-edges] ${binary}: ${error.message}`));
  owned.push(child);
  return child;
}

async function ready(url, child) {
  for (let attempt = 0; attempt < 200; attempt++) {
    if (child.exitCode !== null) throw new Error(`Test process exited: ${child.exitCode}`);
    try {
      if ((await fetch(url)).ok) return;
    } catch {
      // Still starting.
    }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw new Error(`Test service did not start: ${url}`);
}

async function assertPortFree(url, label) {
  let busy = false;
  try {
    await fetch(url);
    busy = true;
  } catch {
    // Free.
  }
  assert(!busy, `${label} already in use, refusing to disturb it: ${url}`);
}

const byTestId = id => `[data-testid='${id}']`;
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

const clickControl = async (driver, locator, label, timeout = 20000) => {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      const element = await driver.findElement(locator);
      await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
      if (!(await element.isDisplayed())) throw Object.assign(new Error("not visible"), { name: "ElementNotInteractableError" });
      await element.click();
      return element;
    } catch (error) {
      lastError = error;
      if (!["StaleElementReferenceError", "NoSuchElementError", "ElementNotInteractableError",
        "ElementClickInterceptedError"].includes(error.name)) throw error;
      await sleep(150);
    }
  }
  throw lastError ?? new Error(`control missing: ${label}`);
};
const press = (driver, id, timeout = 20000) =>
  clickControl(driver, By.css(byTestId(id)), id, timeout);

const readAttribute = async (driver, id, attribute, timeout = 20000) => {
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
    await sleep(150);
  }
  throw lastError ?? new Error(`${id} did not appear`);
};

const text = async (driver, id) => ((await driver.findElement(By.css(byTestId(id)))).getAttribute("textContent") ?? "");


async function setInput(driver, id, value) {
  const deadline = Date.now() + 20000;
  while (Date.now() < deadline) {
    try {
      const element = await driver.findElement(By.css(byTestId(id)));
      await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
      await element.click();
      for (let i = 0; i < 8; i++) await element.sendKeys("\uE003");
      await element.sendKeys(value);
      if ((await element.getAttribute("value")) === value) return;
    } catch (error) {
      if (!["StaleElementReferenceError", "NoSuchElementError", "ElementNotInteractableError"].includes(error.name)) throw error;
    }
    await sleep(150);
  }
  throw new Error(`input ${id} did not take ${value}`);
}

async function panelState(driver, bookPath, profile) {
  return driver.executeAsyncScript(`
    const done = arguments[arguments.length - 1];
    window.__TAURI_INTERNALS__.invoke("cover_panel_state", { bookPath: arguments[0], profile: arguments[1] })
      .then(value => done(value))
      .catch(error => done({ error: String(error) }));
  `, bookPath, profile);
}

async function openCoverPanel(driver, book) {
  await driver.wait(until.elementLocated(
    By.css(`li[data-book-path='${book.manuscript}']`)), 20000, `${book.key}: book row missing`);
  await clickControl(driver, By.xpath(
    `//li[@data-book-path='${book.manuscript}']//div[contains(@class,'font-medium')]`),
    `${book.key} title`);
  // Wait until this book is the viewed row, so the keyed CoverPanel is the new one.
  await driver.wait(async () => {
    const rows = await driver.findElements(By.css(`li[data-book-path='${book.manuscript}']`));
    if (rows.length === 0) return false;
    const classes = (await rows[0].getAttribute("class")) ?? "";
    return classes.split(/\s+/).includes("bg-accent");
  }, 20000, `${book.key}: book row did not become the viewed row`);
  await press(driver, "cover-panel-open");
  // A fresh book mounts the panel with no print output selected; the previous
  // book's profile panel must be gone before we choose one.
  const deadline = Date.now() + 20000;
  while (Date.now() < deadline) {
    const panels = await driver.findElements(By.css(byTestId("cover-panel")));
    const setups = await driver.findElements(By.css(byTestId("cover-print-setup")));
    if (panels.length > 0 && setups.length === 0) return panels[0];
    await sleep(150);
  }
  throw new Error(`${book.key}: a fresh cover panel did not mount`);
}

async function selectOutput(driver, profile) {
  const deadline = Date.now() + 20000;
  while (Date.now() < deadline) {
    const select = await driver.executeScript(`
      return [...document.querySelectorAll("[data-testid='cover-panel'] select")]
        .find(element => [...element.options].some(option => option.value === arguments[0])) ?? null;
    `, profile);
    if (select) {
      await driver.executeScript(
        "arguments[0].value = arguments[1]; arguments[0].dispatchEvent(new Event('change', { bubbles: true }));",
        select, profile);
      await driver.wait(until.elementLocated(By.css(byTestId("cover-print-setup"))), 20000,
        `print setup missing for ${profile}`);
      await driver.wait(until.elementLocated(By.css(byTestId("cover-export-state"))), 20000,
        `panel state missing for ${profile}`);
      return;
    }
    await sleep(150);
  }
  throw new Error(`cover output selector missing for ${profile}`);
}

async function selectEbookOutput(driver) {
  const select = await driver.executeScript(`
    return [...document.querySelectorAll("[data-testid='cover-panel'] select")]
      .find(element => [...element.options].some(option => option.value === "draft_2_digital")) ?? null;
  `);
  assert(select, "the cover output selector must exist");
  await driver.executeScript(
    "arguments[0].value = ''; arguments[0].dispatchEvent(new Event('change', { bubbles: true }));",
    select);
  await driver.wait(async () => (await driver.findElements(By.css(byTestId("cover-print-setup")))).length === 0,
    20000, "the print setup section must close for the ebook output");
}

async function waitPageCount(driver, expected, label) {
  const deadline = Date.now() + 20000;
  while (Date.now() < deadline) {
    try {
      const value = await readAttribute(driver, "cover-page-count", "value");
      if (value === String(expected)) return;
    } catch {
      // Still loading.
    }
    await sleep(150);
  }
  throw new Error(`${label}: page count did not show ${expected}`);
}

async function saveSetup(driver) {
  await press(driver, "cover-save-setup");
  await driver.wait(async () => (await driver.findElements(By.css(byTestId("cover-error")))).length === 0,
    20000, "save surfaced an error");
  // Saving re-renders the form and clears the dirty flag, which re-enables export.
  await driver.wait(async () => {
    const buttons = await driver.findElements(By.css(byTestId("cover-wrap-export")));
    return buttons.length > 0 && await buttons[0].isEnabled();
  }, 20000, "export did not become enabled after save");
}

function exportStamp(book) {
  try {
    const receipts = readReceipts(book);
    const profiles = Object.fromEntries(
      Object.entries(receipts?.pdf_profiles ?? {}).map(([key, value]) => [key, value.last_export?.exported_at ?? ""])
    );
    return JSON.stringify({ top: receipts?.last_export?.exported_at ?? "", profiles });
  } catch {
    return null;
  }
}

async function exportWrap(driver, book) {
  const before = exportStamp(book);
  await press(driver, "cover-wrap-export");
  const deadline = Date.now() + 180000;
  let committed = false;
  while (Date.now() < deadline) {
    const errors = await driver.findElements(By.css(byTestId("cover-error")));
    if (errors.length > 0) {
      throw new Error(`${book.key}: export failed with `
        + `${await errors[0].getAttribute("data-error-code")}: ${await errors[0].getText()}`);
    }
    const stamp = exportStamp(book);
    if (stamp !== null && stamp !== before) {
      committed = true;
      break;
    }
    await sleep(200);
  }
  if (!committed) {
    const dump = await driver.executeScript(`
      return {
        exportState: document.querySelector("[data-testid='cover-export-state']")?.getAttribute("data-state") ?? null,
        error: document.querySelector("[data-testid='cover-error']")?.innerText ?? null,
        body: document.body.innerText.slice(0, 700),
      };
    `);
    throw new Error(`${book.key}: the wrap export never committed: ${JSON.stringify(dump)}`);
  }
  // The wrap record lands before the best-effort edge work; wait for the
  // command to return and the panel to apply before reading anything else.
  await driver.wait(async () => {
    const buttons = await driver.findElements(By.css(byTestId("cover-wrap-export")));
    return buttons.length > 0 && await buttons[0].isEnabled();
  }, 120000, `${book.key}: the export command did not finish`);
  const state = await readAttribute(driver, "cover-export-state", "data-state");
  if (state !== "current") {
    throw new Error(`${book.key}: export finished in state ${state}`);
  }
}
async function toastTexts(driver) {
  return driver.executeScript(`
    return [...document.querySelectorAll("[data-sonner-toast]")].map(element => element.innerText);
  `);
}

async function waitForNoEdgeWarning(driver, timeout = 15000) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    const texts = (await toastTexts(driver)).join("\n");
    if (!/printed edges failed/i.test(texts)) return;
    await sleep(200);
  }
  throw new Error("the previous printed edges warning did not expire");
}

async function waitForWarning(driver, book, timeout = 120000) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    const texts = (await toastTexts(driver)).join("\n");
    if (/printed edges failed/i.test(texts)) return texts;
    const errors = await driver.findElements(By.css(byTestId("cover-error")));
    if (errors.length > 0) {
      throw new Error(`${book.key}: export failed with `
        + `${await errors[0].getAttribute("data-error-code")}: ${await errors[0].getText()}`);
    }
    await sleep(150);
  }
  throw new Error(`${book.key}: the printed edges warning never appeared`);
}

function readConfig(book) {
  return JSON.parse(readFileSync(book.configPath, "utf8"));
}

function readReceipts(book) {
  if (!existsSync(book.receiptsPath)) return null;
  return JSON.parse(readFileSync(book.receiptsPath, "utf8"));
}

function readProfileReceipt(book, profile) {
  return readReceipts(book)?.pdf_profiles?.[profile] ?? null;
}

function assertConfigHasNoLocalReceipts(book, label) {
  const config = readConfig(book);
  const assertClean = (value, where) => {
    assert.equal(value.last_export, undefined, `${label}: ${where} must not store last_export`);
    assert.equal(value.last_printed_edges, undefined, `${label}: ${where} must not store last_printed_edges`);
  };
  assertClean(config, "config");
  for (const [profile, entry] of Object.entries(config.pdf_profiles ?? {})) {
    assertClean(entry, `config profile ${profile}`);
  }
}

function pdfFacts(file) {
  assert(existsSync(file), `printed edges PDF is missing: ${file}`);
  const result = spawnSync("pdfinfo", ["-box", "-f", "1", "-l", "3", file], {
    encoding: "utf8", maxBuffer: 20 * 1024 * 1024,
  });
  assert.equal(result.status, 0, `pdfinfo failed: ${result.stderr}`);
  const output = result.stdout;
  const pagesMatch = output.match(/^Pages:\s+(\d+)/m);
  assert(pagesMatch, `no page count in ${file}`);
  const pageCount = Number(pagesMatch[1]);
  const box = (name, page) => {
    const match = output.match(new RegExp(`^Page\\s+${page}\\s+${name}:\\s+(\\S+)\\s+(\\S+)\\s+(\\S+)\\s+(\\S+)`, "m"));
    assert(match, `page ${page} ${name} missing in ${file}`);
    return match.slice(1, 5).map(Number);
  };
  const pages = [];
  for (let page = 1; page <= Math.min(pageCount, 3); page++) {
    pages.push({
      media: box("MediaBox", page),
      bleed: box("BleedBox", page),
      trim: box("TrimBox", page),
    });
  }
  return {
    pageCount,
    pages,
    x1a: /PDF subtype:\s+PDF\/X-1:2003/.test(output),
  };
}

function validateX1a(file) {
  const result = spawnSync("designcraft-cli", ["validate-pdf", file, "--standard", "x1a"], {
    encoding: "utf8", maxBuffer: 20 * 1024 * 1024,
  });
  assert.equal(result.status, 0, `validate-pdf failed: ${result.stderr}`);
  const parsed = JSON.parse(result.stdout);
  assert.equal(parsed.valid, true, `PDF/X-1a validation issues: ${JSON.stringify(parsed.issues)}`);
  return parsed;
}

function approx(actual, expected, tolerance, label) {
  assert(Math.abs(actual - expected) <= tolerance,
    `${label}: expected ${expected.toFixed(2)} pt, saw ${actual.toFixed(2)} pt`);
}

function assertPageBox(box, expected, label) {
  approx(box.media[2], mmToPt(expected.mediaWidth), 0.6, `${label} MediaBox width`);
  approx(box.media[3], mmToPt(expected.mediaHeight), 0.6, `${label} MediaBox height`);
  approx(box.bleed[2], mmToPt(expected.mediaWidth), 0.6, `${label} BleedBox width`);
  approx(box.bleed[3], mmToPt(expected.mediaHeight), 0.6, `${label} BleedBox height`);
  approx(box.trim[0], mmToPt(expected.bleed), 0.6, `${label} TrimBox left`);
  approx(box.trim[1], mmToPt(expected.bleed), 0.6, `${label} TrimBox top`);
  approx(box.trim[2], mmToPt(expected.bleed + expected.trimWidth), 0.6, `${label} TrimBox right`);
  approx(box.trim[3], mmToPt(expected.bleed + expected.trimHeight), 0.6, `${label} TrimBox bottom`);
}

function assertPageColours(file, directory, label) {
  const prefix = path.join(directory, `${label}-page`);
  const render = spawnSync("pdftoppm", ["-png", "-r", "30", file, prefix], { encoding: "utf8" });
  assert.equal(render.status, 0, `pdftoppm failed: ${render.stderr}`);
  const expected = [EDGE_COLOURS.top.rgb, EDGE_COLOURS.side.rgb, EDGE_COLOURS.bottom.rgb];
  const order = ["top", "side", "bottom"];
  for (let index = 0; index < 3; index++) {
    const png = `${prefix}-${index + 1}.png`;
    assert(existsSync(png), `page ${index + 1} PNG missing: ${png}`);
    const dim = spawnSync(magickBin, [png, "-format", "%w %h", "info:"], { encoding: "utf8" });
    assert.equal(dim.status, 0, `${magickBin} could not read ${png}`);
    const [width, height] = dim.stdout.trim().split(/\s+/).map(Number);
    assert(width > 10 && height > 10, `page ${index + 1} rendered too small: ${width}x${height}`);
    const sample = spawnSync(magickBin, [
      png, "-format",
      `%[pixel:p{2,2}] %[pixel:p{${width - 3},${height - 3}}] %[pixel:p{${Math.floor(width / 2)},${Math.floor(height / 2)}}]`,
      "info:",
    ], { encoding: "utf8" });
    assert.equal(sample.status, 0, `${magickBin} could not sample ${png}: ${sample.stderr}`);
    const colours = [...sample.stdout.matchAll(/srgb\((\d+),(\d+),(\d+)\)/g)]
      .map(match => [Number(match[1]), Number(match[2]), Number(match[3])]);
    assert.equal(colours.length, 3, `page ${index + 1} samples: ${sample.stdout}`);
    const distance = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    for (const colour of colours) {
      const distances = expected.map(want => distance(colour, want));
      const nearest = distances.indexOf(Math.min(...distances));
      assert.equal(nearest, index,
        `${label} page ${index + 1} must show the ${order[index]} picture; `
        + `saw ${colour} (samples ${sample.stdout}, distances ${distances.map(value => value.toFixed(1))})`);
      assert(Math.min(...distances) <= 80,
        `${label} page ${index + 1} (${order[index]}) is too far from the supplied picture: `
        + `saw ${colour} (samples ${sample.stdout})`);
    }
  }
  return order;
}

let driver;
try {
  const books = seedLibrary();
  const [edgesBook, failureBook, partialBook, frontOnlyBook, proofFailBook] = books;
  await assertPortFree(`http://127.0.0.1:${vitePort}`, "Vite");
  await assertPortFree(`http://127.0.0.1:${port}/status`, "tauri-driver");

  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  const targetDir = process.env.CARGO_TARGET_DIR
    ? path.resolve(process.env.CARGO_TARGET_DIR)
    : path.join(workspaceRoot, "target");
  const binaryPath = path.join(targetDir, "debug", "iriebook-tauri-ui");

  const vite = start(process.execPath, [
    path.join(ui, "node_modules/vite/bin/vite.js"),
    "--host", "127.0.0.1", "--port", String(vitePort), "--strictPort",
  ], { cwd: ui });
  await ready(`http://127.0.0.1:${vitePort}`, vite);

  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver", [
    "--native-driver", nativeDriver,
    "--port", String(port),
    "--native-port", String(port + 1),
  ]);
  await ready(`http://127.0.0.1:${port}/status`, server);

  driver = await new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({
      browserName: "wry",
      "tauri:options": { application: binaryPath },
    })
    .build();
  await driver.manage().window().maximize();
  await driver.wait(async () => (await driver.findElements(
    By.css("li[data-testid='book-item']"))).length === books.length, 30_000,
  "the seeded books did not load");

  // ---- 6. UI rows, never-exported state ------------------------------------
  await openCoverPanel(driver, edgesBook);
  assert.equal((await driver.findElements(By.css(byTestId("cover-edge-artwork")))).length, 1,
    "the edge artwork section must exist");
  for (const edge of ["edge_top", "edge_side", "edge_bottom"]) {
    assert.equal(await readAttribute(driver, `cover-artwork-${edge}`, "data-state"), "present",
      `${edge} row must show the seeded picture`);
    const facts = await text(driver, `cover-artwork-facts-${edge}`);
    assert(facts.includes(EDGE_FILE[edge.split("_")[1]]), `${edge} facts must name the file: ${facts}`);
    const source = (await driver.findElement(By.css(byTestId(`cover-artwork-image-${edge}`)))
      .getAttribute("src")) ?? "";
    assert.match(source, /\?v=\d+/, `${edge} tile must carry the picture revision: ${source}`);
    assert.equal((await driver.findElements(By.css(byTestId(`cover-artwork-choose-${edge}`)))).length, 1,
      `${edge} choose control must exist`);
    assert.equal((await driver.findElements(By.css(byTestId(`cover-artwork-remove-${edge}`)))).length, 1,
      `${edge} remove control must exist`);
  }
  console.log("[EVIDENCE] UI: three edge rows with choose/remove controls, present pictures and revisioned tiles");

  await selectOutput(driver, "draft_2_digital");
  await waitPageCount(driver, 320, "edges draft initial");
  assert.equal(await readAttribute(driver, "cover-printed-edges-state", "data-state"), "never_exported",
    "a profile view starts with printed edges never exported");
  assert.doesNotMatch(await text(driver, "cover-printed-edges-state"), /Open printed edges/i,
    "no printed edges path before an export");
  console.log("[EVIDENCE] UI: printed edges never exported before the first wrap export");

  // ---- Generate wrap writes a disposable edge proof, never the export ------
  const draftTrim = { width: 139.7, height: 215.9 };
  const draftBleed = 3.175;
  const draftSpine20 = 32.0; // 320 pages x 0.1 mm
  await press(driver, "cover-wrap-preview");
  await driver.wait(until.elementLocated(By.css(byTestId("cover-wrap-preview-result"))), 120000,
    "wrap preview result missing");
  assert.equal((await driver.findElements(By.css(byTestId("cover-open-wrap-preview")))).length, 1,
    "the wrap link must be offered beside the edge proof");
  assert.equal((await driver.findElements(By.css(byTestId("cover-open-printed-edges-preview")))).length, 1,
    "a full wrap with all three edge pictures must offer the edge proof");
  const draftProof = edgesBook.edgeProofPdf("draft_2_digital");
  assert(existsSync(draftProof), "Generate wrap must write the disposable edge proof");
  assert.equal(existsSync(edgesBook.edgePdf("draft_2_digital")), false,
    "a wrap preview must not generate printed_edges.pdf");
  assert.equal(readProfileReceipt(edgesBook, "draft_2_digital")?.last_printed_edges ?? null, null,
    "a wrap preview must not record an edge export");
  const draftProofFacts = pdfFacts(draftProof);
  assert.equal(draftProofFacts.pageCount, 3, `the edge proof must have 3 pages: ${draftProofFacts.pageCount}`);
  assert.equal(draftProofFacts.x1a, true, "the edge proof must report PDF/X-1:2003");
  validateX1a(draftProof);
  assertPageBox(draftProofFacts.pages[1], { trimWidth: draftSpine20, trimHeight: draftTrim.height, mediaWidth: draftSpine20 + 2 * draftBleed, mediaHeight: draftTrim.height + 2 * draftBleed, bleed: draftBleed }, "proof page 2 side");
  const previewView = await panelState(driver, edgesBook.manuscript, "draft_2_digital");
  assert.match(previewView.wrap_preview_path ?? "", /draft_2_digital\/wrap-preview\.pdf$/,
    `the panel must expose the wrap preview: ${previewView.wrap_preview_path}`);
  assert.match(previewView.wrap_edges_preview_path ?? "", /draft_2_digital\/printed-edges-preview\.pdf$/,
    `the panel must expose the edge proof: ${previewView.wrap_edges_preview_path}`);
  assert.equal(previewView.printed_edges_state, "never_exported",
    `generating a proof must not touch the edge state: ${JSON.stringify(previewView)}`);
  assert.equal(previewView.printed_edges_path, null, "a proof is not an exported edge artifact");
  assert.equal(await readAttribute(driver, "cover-printed-edges-state", "data-state"), "never_exported",
    "the panel must still read the edges as never exported after generate");
  console.log("[EVIDENCE] preview: Generate wrap wrote a 3-page PDF/X-1a edge proof, no printed_edges.pdf, edge state still never_exported");

  // ---- 1. Profile success: geometry, order, bleed, PDF/X-1a ---------------
  await exportWrap(driver, edgesBook);
  const draftPdf = edgesBook.edgePdf("draft_2_digital");
  const draftFacts = pdfFacts(draftPdf);
  assert.equal(draftFacts.pageCount, 3, `printed_edges.pdf must have exactly 3 pages: ${draftFacts.pageCount}`);
  assert.equal(draftFacts.x1a, true, "printed_edges.pdf must report PDF/X-1:2003");
  validateX1a(draftPdf);
  assertPageBox(draftFacts.pages[0], { trimWidth: draftTrim.width, trimHeight: draftSpine20, mediaWidth: draftTrim.width + 2 * draftBleed, mediaHeight: draftSpine20 + 2 * draftBleed, bleed: draftBleed }, "page 1 top");
  assertPageBox(draftFacts.pages[1], { trimWidth: draftSpine20, trimHeight: draftTrim.height, mediaWidth: draftSpine20 + 2 * draftBleed, mediaHeight: draftTrim.height + 2 * draftBleed, bleed: draftBleed }, "page 2 side");
  assertPageBox(draftFacts.pages[2], { trimWidth: draftTrim.width, trimHeight: draftSpine20, mediaWidth: draftTrim.width + 2 * draftBleed, mediaHeight: draftSpine20 + 2 * draftBleed, bleed: draftBleed }, "page 3 bottom");
  const order = assertPageColours(draftPdf, temp, "draft");
  assert.deepEqual(order, ["top", "side", "bottom"], "page order must be top, side, bottom");
  console.log(`[EVIDENCE] draft 320: 3 pages PDF/X-1a, top ${draftTrim.width}x${draftSpine20} mm, `
    + `side ${draftSpine20}x${draftTrim.height} mm portrait, block 32.00 mm, colours top/side/bottom cover the bleed`);

  assertConfigHasNoLocalReceipts(edgesBook, "after draft export");
  assert(existsSync(edgesBook.receiptsPath), "the export must write the ignored receipts sidecar");
  const draftRecord = readProfileReceipt(edgesBook, "draft_2_digital")?.last_printed_edges;
  assert(draftRecord, "the profile must record last_printed_edges in the ignored receipts sidecar");
  assert.equal(draftRecord.path, ".iriebook/covers/exports/draft_2_digital/printed_edges.pdf",
    `unexpected edges path ${draftRecord.path}`);
  assert.equal(draftRecord.snapshot.page_count, 320, "the edge snapshot must record the page count");
  assert.equal(draftRecord.snapshot.spine.kind, "per_page", "the edge snapshot must record the resolved spine source");
  assert.equal(draftRecord.snapshot.spine.page_count, 320, "the edge snapshot spine must use the page count");
  assert.equal(draftRecord.snapshot.spine.thickness_per_page_mm, 0.1,
    "the edge snapshot spine must use the thickness per page");
  for (const edge of ["top", "side", "bottom"]) {
    assert.equal(draftRecord.snapshot[`${edge}_artwork_sha256`], sha256(edgesBook.edgeFile[edge]),
      `${edge} picture digest must be recorded`);
  }
  assert.equal(await readAttribute(driver, "cover-printed-edges-state", "data-state"), "current",
    "a successful profile edge export must read as current");
  const printedEdgesText = await text(driver, "cover-printed-edges-state");
  assert.match(printedEdgesText, /Open printed edges/i,
    `the printed edges path must be offered: ${printedEdgesText}`);
  const draftView = await panelState(driver, edgesBook.manuscript, "draft_2_digital");
  assert.equal(draftView.printed_edges_state, "current",
    `the draft profile view must read its own record: ${JSON.stringify(draftView)}`);
  assert.match(draftView.printed_edges_path ?? "", /draft_2_digital\/printed_edges\.pdf$/,
    `the draft profile view must expose the draft path: ${draftView.printed_edges_path}`);
  const globalView = await panelState(driver, edgesBook.manuscript, null);
  assert.equal(globalView.printed_edges_state, "never_exported",
    `the global view must not borrow a profile record: ${JSON.stringify(globalView)}`);
  assert.equal(globalView.printed_edges_path, null, "the global view must not expose a profile path");
  console.log("[EVIDENCE] UI: printed edges state current with the open path; ignored receipts sidecar records the profile snapshot while versioned config stays clean");
  console.log("[EVIDENCE] views: draft current with its path, global never_exported with no path");

  // ---- 5. Second profile and a page-count change --------------------------
  const draftBytes320 = readFileSync(draftPdf);
  await selectOutput(driver, "bookbite");
  await waitPageCount(driver, 320, "edges bookbite");
  await exportWrap(driver, edgesBook);
  const bookbitePdf = edgesBook.edgePdf("bookbite");
  const bookbiteBytes320 = readFileSync(bookbitePdf);
  const bookbiteFacts = pdfFacts(bookbitePdf);
  assert.equal(bookbiteFacts.pageCount, 3, "the bookbite edge file must have 3 pages");
  validateX1a(bookbitePdf);
  const bookbiteSpine = 38.4; // 320 pages x 0.12 mm
  const bookbiteTrim = { width: 148.0, height: 210.0 };
  const bookbiteBleed = 3.0;
  assertPageBox(bookbiteFacts.pages[0], { trimWidth: bookbiteTrim.width, trimHeight: bookbiteSpine, mediaWidth: bookbiteTrim.width + 2 * bookbiteBleed, mediaHeight: bookbiteSpine + 2 * bookbiteBleed, bleed: bookbiteBleed }, "bookbite page 1");
  assertPageBox(bookbiteFacts.pages[1], { trimWidth: bookbiteSpine, trimHeight: bookbiteTrim.height, mediaWidth: bookbiteSpine + 2 * bookbiteBleed, mediaHeight: bookbiteTrim.height + 2 * bookbiteBleed, bleed: bookbiteBleed }, "bookbite page 2");
  assert.deepEqual(readFileSync(draftPdf), draftBytes320,
    "exporting the bookbite profile must not replace the draft edge file");
  assert.equal(await readAttribute(driver, "cover-printed-edges-state", "data-state"), "current",
    "the bookbite profile must read its own edges as current");
  const bookbiteRecord = readProfileReceipt(edgesBook, "bookbite")?.last_printed_edges;
  assert(bookbiteRecord, "the bookbite profile must record last_printed_edges in the ignored receipts sidecar");
  assert.equal(bookbiteRecord.snapshot.spine.thickness_per_page_mm, 0.12,
    "the bookbite profile must keep its own thickness per page");
  const bookbiteView = await panelState(driver, edgesBook.manuscript, "bookbite");
  assert.equal(bookbiteView.printed_edges_state, "current",
    `the bookbite profile view must read its own record: ${JSON.stringify(bookbiteView)}`);
  assert.match(bookbiteView.printed_edges_path ?? "", /bookbite\/printed_edges\.pdf$/,
    `the bookbite profile view must expose the bookbite path: ${bookbiteView.printed_edges_path}`);
  const draftAfterBookbite = await panelState(driver, edgesBook.manuscript, "draft_2_digital");
  assert.equal(draftAfterBookbite.printed_edges_state, "current",
    `the draft view must not borrow bookbite's record: ${JSON.stringify(draftAfterBookbite)}`);
  assert.match(draftAfterBookbite.printed_edges_path ?? "", /draft_2_digital\/printed_edges\.pdf$/,
    `the draft view must keep the draft path: ${draftAfterBookbite.printed_edges_path}`);
  const globalAfterBookbite = await panelState(driver, edgesBook.manuscript, null);
  assert.equal(globalAfterBookbite.printed_edges_state, "never_exported",
    `the global view must stay independent of profiles: ${JSON.stringify(globalAfterBookbite)}`);
  assert.equal(globalAfterBookbite.printed_edges_path, null,
    "the global view must not borrow a profile path");
  console.log("[EVIDENCE] bookbite 320: independent 148x210 mm edge file, side 38.4x210 mm portrait, block 38.40 mm, own path; draft untouched");
  console.log("[EVIDENCE] views: bookbite and draft each current with their own path; global still never_exported");

  await selectOutput(driver, "draft_2_digital");
  await waitPageCount(driver, 320, "edges draft before 480");
  assert.equal(await readAttribute(driver, "cover-printed-edges-state", "data-state"), "current",
    "switching back to draft must show the draft record, not the bookbite one");
  await setInput(driver, "cover-page-count", "480");
  await saveSetup(driver);
  await exportWrap(driver, edgesBook);
  const draftFacts480 = pdfFacts(draftPdf);
  const draftSpine48 = 48.0;
  assertPageBox(draftFacts480.pages[0], { trimWidth: draftTrim.width, trimHeight: draftSpine48, mediaWidth: draftTrim.width + 2 * draftBleed, mediaHeight: draftSpine48 + 2 * draftBleed, bleed: draftBleed }, "480 page 1");
  assertPageBox(draftFacts480.pages[1], { trimWidth: draftSpine48, trimHeight: draftTrim.height, mediaWidth: draftSpine48 + 2 * draftBleed, mediaHeight: draftTrim.height + 2 * draftBleed, bleed: draftBleed }, "480 page 2");
  assert.notEqual(draftFacts480.pages[0].media[3], draftFacts.pages[0].media[3],
    "changing the page count must change the block thickness on the next export");
  assert.deepEqual(readFileSync(bookbitePdf), bookbiteBytes320,
    "the bookbite file stays independent");
  assertConfigHasNoLocalReceipts(edgesBook, "after bookbite export");
  const draftRecord480 = readProfileReceipt(edgesBook, "draft_2_digital")?.last_printed_edges;
  assert(draftRecord480, "the draft profile must keep its printed edges receipt after the page-count export");
  assert.equal(draftRecord480.snapshot.page_count, 480,
    "the draft edge snapshot must record the new page count");
  assert.equal(draftRecord480.snapshot.spine.page_count, 480,
    "the resolved spine must move with the page count");
  console.log("[EVIDENCE] draft 480: block thickness grew to 48.00 mm; bookbite stayed at 320 pages");

  // ---- 2. Best-effort failure keeps the wrap and the previous edges -------
  await openCoverPanel(driver, failureBook);
  await selectOutput(driver, "draft_2_digital");
  await waitPageCount(driver, failureBook.pageCount, failureBook.key);
  await exportWrap(driver, failureBook);
  const failurePdf = failureBook.edgePdf("draft_2_digital");
  assert(existsSync(failurePdf), "the failure book must first export edges");
  const goodEdgeBytes = readFileSync(failurePdf);
  const beforeFailure = readProfileReceipt(failureBook, "draft_2_digital")?.last_printed_edges;
  assert(beforeFailure, "the first failure-book export must record edges");
  writeFileSync(failureBook.edgeFile.side, "this is not a JPEG\n");
  console.log("[EVIDENCE] failure: corrupted cover-edge-side.jpg, exporting again...");
  await press(driver, "cover-wrap-export");
  const warning = await waitForWarning(driver, failureBook);
  assert.match(warning, /printed edges failed/i, `expected the edge warning: ${warning}`);
  const deadline = Date.now() + 120000;
  while (Date.now() < deadline) {
    if ((await readAttribute(driver, "cover-export-state", "data-state")) === "current") break;
    await sleep(200);
  }
  assert.equal(await readAttribute(driver, "cover-export-state", "data-state"), "current",
    "the wrap must still export when the edges fail");
  assert(existsSync(failureBook.wrapPdf("draft_2_digital")),
    "the wrap artifact must still exist after the edge failure");
  assert.deepEqual(readFileSync(failurePdf), goodEdgeBytes,
    "a failed edge export must not replace the previous printed_edges.pdf");
  assert.deepEqual(readProfileReceipt(failureBook, "draft_2_digital")?.last_printed_edges, beforeFailure,
    "a failed edge export must not replace the previous edge snapshot");
  assert.equal(await readAttribute(driver, "cover-printed-edges-state", "data-state"), "out_of_date",
    "after a failed edge export the panel must read the edges as out of date");
  assert.match(await text(driver, "cover-printed-edges-state"), /Open printed edges/i,
    "the stale edge file must still be offered");
  console.log("[EVIDENCE] failure: wrap current, warning shown, previous edges file and snapshot untouched, state out_of_date");

  // ---- 3. Partial set ------------------------------------------------------
  await openCoverPanel(driver, partialBook);
  await driver.wait(async () => (await readAttribute(driver, "cover-artwork-edge_bottom", "data-state")) === "absent",
    20000, "the partial book must show an absent bottom edge row");
  await selectOutput(driver, "draft_2_digital");
  await waitPageCount(driver, partialBook.pageCount, partialBook.key);
  await waitForNoEdgeWarning(driver);
  await exportWrap(driver, partialBook);
  assert.equal(existsSync(partialBook.edgePdf("draft_2_digital")), false,
    "two edge pictures must not generate a partial printed_edges.pdf");
  assert.equal(readProfileReceipt(partialBook, "draft_2_digital")?.last_printed_edges ?? null, null,
    "a partial set must not record an edge export");
  assert.equal(await readAttribute(driver, "cover-printed-edges-state", "data-state"), "never_exported",
    "a partial set must read as never exported");
  assert.equal((await toastTexts(driver)).some(line => /printed edges failed/i.test(line)), false,
    "a partial set must not warn");
  console.log("[EVIDENCE] partial: two edge pictures -> no edge PDF, no edge record, no warning");

  // ---- 4. No full wrap -----------------------------------------------------
  await openCoverPanel(driver, frontOnlyBook);
  await driver.wait(async () => (await readAttribute(driver, "cover-artwork-wrap", "data-state")) === "absent",
    20000, "the front-only book must show an absent wrap row");
  await selectOutput(driver, "draft_2_digital");
  await waitPageCount(driver, frontOnlyBook.pageCount, frontOnlyBook.key);
  await waitForNoEdgeWarning(driver);
  await exportWrap(driver, frontOnlyBook);
  assert.equal(existsSync(frontOnlyBook.edgePdf("draft_2_digital")), false,
    "a front-only wrap must not generate printed_edges.pdf");
  assert.equal(readProfileReceipt(frontOnlyBook, "draft_2_digital")?.last_printed_edges ?? null, null,
    "a front-only wrap must not record an edge export");
  assert.equal(await readAttribute(driver, "cover-printed-edges-state", "data-state"), "never_exported",
    "a front-only wrap must read as never exported");
  console.log("[EVIDENCE] no wrap: all three edge pictures but no full wrap -> no edge PDF, no warning");

  // ---- A failed edge proof keeps the wrap and the last good proof ---------
  await openCoverPanel(driver, proofFailBook);
  await selectOutput(driver, "draft_2_digital");
  await waitPageCount(driver, proofFailBook.pageCount, proofFailBook.key);
  await press(driver, "cover-wrap-preview");
  await driver.wait(until.elementLocated(By.css(byTestId("cover-open-printed-edges-preview"))), 120000,
    "the proof-failure book must first generate an edge proof");
  const proofFailPdf = proofFailBook.edgeProofPdf("draft_2_digital");
  assert(existsSync(proofFailPdf), "the first generate must write an edge proof");
  const goodProofBytes = readFileSync(proofFailPdf);
  await waitForNoEdgeWarning(driver);
  writeFileSync(proofFailBook.edgeFile.side, "this is not a JPEG\n");
  await press(driver, "cover-wrap-preview");
  const proofWarning = await waitForWarning(driver, proofFailBook);
  assert.match(proofWarning, /printed edges failed/i, `expected the proof warning: ${proofWarning}`);
  await driver.wait(until.elementLocated(By.css(byTestId("cover-wrap-preview-result"))), 120000,
    "the wrap preview must survive a failed edge proof");
  assert.equal((await driver.findElements(By.css(byTestId("cover-open-wrap-preview")))).length, 1,
    "the wrap link must survive a failed edge proof");
  assert(existsSync(proofFailBook.wrapPreviewPdf("draft_2_digital")),
    "a failed edge proof must keep the wrap preview file");
  assert.deepEqual(readFileSync(proofFailPdf), goodProofBytes,
    "a failed edge proof must keep the previous proof file");
  const proofFailView = await panelState(driver, proofFailBook.manuscript, "draft_2_digital");
  assert.match(proofFailView.wrap_edges_preview_path ?? "", /printed-edges-preview\.pdf$/,
    `the last good proof must still be on disk: ${proofFailView.wrap_edges_preview_path}`);
  assert.equal(proofFailView.printed_edges_state, "never_exported",
    `a failed proof must not touch the edge state: ${JSON.stringify(proofFailView)}`);
  assert.equal(proofFailView.printed_edges_path, null, "a failed proof must not expose an exported artifact");
  assert.equal(existsSync(proofFailBook.edgePdf("draft_2_digital")), false,
    "a failed proof must not publish printed_edges.pdf");
  assert.equal(readProfileReceipt(proofFailBook, "draft_2_digital")?.last_printed_edges ?? null, null,
    "a failed proof must not record an edge export");
  // Re-open the profile: the retained proof is offered again from disk.
  await selectEbookOutput(driver);
  await selectOutput(driver, "draft_2_digital");
  await driver.wait(until.elementLocated(By.css(byTestId("cover-open-printed-edges-preview"))), 20000,
    "re-opening the panel must offer the retained proof again");
  console.log("[EVIDENCE] proof failure: wrap preview survives, warning shown, previous proof kept and offered after reload, no edge PDF or record");

  // ---- Removing an edge picture stops the next export, keeps the file -----
  await openCoverPanel(driver, edgesBook);
  await selectOutput(driver, "draft_2_digital");
  const draftBytes480 = readFileSync(draftPdf);
  // A proof from the complete set first, so the next generate has one to drop.
  await press(driver, "cover-wrap-preview");
  await driver.wait(until.elementLocated(By.css(byTestId("cover-open-printed-edges-preview"))), 120000,
    "the complete set must offer an edge proof before removal");
  const removalProof = edgesBook.edgeProofPdf("draft_2_digital");
  assert(existsSync(removalProof), "the complete set must write an edge proof before removal");
  await driver.executeScript("window.confirm = () => true;");
  await press(driver, "cover-artwork-remove-edge_top");
  await driver.wait(async () => (await readAttribute(driver, "cover-artwork-edge_top", "data-state")) === "absent",
    20000, "the top edge row must clear");
  assert.equal(existsSync(edgesBook.edgeFile.top), false, "removing the top edge must delete the book picture");
  // The artwork command returns the default panel; re-open the profile to read
  // the profile's own edge record again.
  await selectEbookOutput(driver);
  await selectOutput(driver, "draft_2_digital");
  await waitPageCount(driver, 480, "edges after removal");
  await press(driver, "cover-wrap-preview");
  await driver.wait(until.elementLocated(By.css(byTestId("cover-wrap-preview-result"))), 120000,
    "the wrap preview after removal is missing");
  await driver.wait(async () => (await driver.findElements(
    By.css(byTestId("cover-open-printed-edges-preview")))).length === 0,
  20000, "the edge proof link must disappear once the set is partial");
  assert.equal(existsSync(removalProof), false,
    "a partial set must discard the proof left from the complete set");
  await exportWrap(driver, edgesBook);
  assert.deepEqual(readFileSync(draftPdf), draftBytes480,
    "removing an edge picture must not delete or replace the existing edge PDF");
  assert.equal(await readAttribute(driver, "cover-printed-edges-state", "data-state"), "out_of_date",
    "removing an edge picture must mark the edges out of date");
  console.log("[EVIDENCE] remove: top picture cleared, proof discarded on generate, existing edge PDF kept, state out_of_date, next export skipped edges");

  console.log(`[SUCCESS] printed edges acceptance passed (workspace ${library})`);
} finally {
  try {
    await driver?.quit();
  } catch {
    // Session already closed.
  }
  for (const child of owned) {
    try {
      child.kill("SIGTERM");
    } catch {
      // Already gone.
    }
  }
}
