#!/usr/bin/env node
// Native acceptance for the bundled starter's spine volume line (production
// 19d590f / cfc5f50 / dbd5eae).
//
// The archive and merge-payload tests pin the story set and the SideVolumeDisplay
// derivation, but nothing renders a real wrap and reads the spine from the PDF.
// This journey exports three real wraps through the app and reads the text layer:
//
//   derived  VolumeDisplay: CARTEA XVII             -> spine shows XVII (not CARTEA)
//   explicit VolumeDisplay: CARTEA XVII             -> spine shows Cartea IV
//            SideVolumeDisplay: Cartea IV
//   narrow   15.5 mm spine, 2.5 mm fold safety      -> still exports and keeps XVII
//
// It also proves the spine wording stays inside the spine band, the long front
// label stays on the front, and the text is extractable (vector, not raster).
//
// All state is a temp workspace with isolated XDG dirs; no AI or remote calls.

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
const port = Number(process.env.COVER_SPINE_DRIVER_PORT || 9688);
const vitePort = 1420;

assert(existsSync(nativeDriver), `Native acceptance requires WebKitWebDriver; missing ${nativeDriver}`);
assert(existsSync(starter), `Bundled starter is missing: ${starter}`);
assert(existsSync(coverFixture), `Cover fixture is missing: ${coverFixture}`);
assert(spawnSync("pdftotext", ["-v"], { encoding: "utf8" }).error === undefined,
  "Native acceptance requires pdftotext (poppler)");

const temp = mkdtempSync("/tmp/opencode/cover-spine-volume-");
const library = path.join(temp, "library");
const isolatedData = path.join(temp, "data");
mkdirSync(isolatedData, { recursive: true });
// designcraft-cli resolves the starter fonts under $XDG_DATA_HOME/fonts. Keep
// the rest of the app data isolated, but let the real installed font tree
// resolve; the bundled starter needs Cinzel and Playfair Display SC.
const fontDir = path.join(homedir(), ".local/share/fonts");
assert(existsSync(fontDir),
  `Starter fonts are required at ${fontDir} (see scripts/install-arch-deps.sh)`);
symlinkSync(fontDir, path.join(isolatedData, "fonts"), "dir");
const env = {
  ...process.env,
  IRIEBOOK_WORKSPACE: library,
  XDG_CONFIG_HOME: path.join(temp, "config"),
  XDG_DATA_HOME: isolatedData,
};
const DESIGN_NAME = "IrieBook Starter";

const BOOKS = [
  { key: "derived", spineMm: 19.05, side: null },
  { key: "explicit", spineMm: 19.05, side: "IV" },
  { key: "narrow", spineMm: 15.5, side: null },
];

function sha256(file) {
  return createHash("sha256").update(readFileSync(file)).digest("hex");
}

function seedBook({ key, spineMm, side }) {
  const book = path.join(library, key);
  mkdirSync(book, { recursive: true });
  writeFileSync(path.join(book, "novel.md"), "# One\n\nFirst synthetic chapter.\n");
  writeFileSync(path.join(book, "metadata.yaml"),
    `title: Spine ${key}\nauthor: Cover Acceptance\nlanguage: en\n`);
  copyFileSync(coverFixture, path.join(book, "cover.jpg"));
  writeFileSync(path.join(book, "cover.yaml"),
    `VolumeDisplay: CARTEA XVII\n${side ? `SideVolumeDisplay: ${side}\n` : ""}`);

  const coverDir = path.join(book, ".iriebook", "covers");
  mkdirSync(coverDir, { recursive: true });
  const printSetup = {
    binding: "perfect_bound",
    printer: "Synthetic printer",
    interior_paper: "Cream 80",
    cover_stock: "Matte 300",
    cover_finish: "Matte",
    trim_mm: { width: 152.4, height: 228.6 },
    bleed_mm: { top: 3.175, right: 3.175, bottom: 3.175, left: 3.175 },
    fold_safety_mm: 2.5,
    minimum_spine_lettering_mm: 6.35,
    spine: { kind: "given", width_mm: spineMm },
  };
  const config = {
    format: "iriebook-designcraft-cover",
    version: 2,
    design: { name: DESIGN_NAME, sha256: sha256(starter) },
    print_setup: printSetup,
    interior_page_count: null,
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
    book,
    key,
    spineMm,
    side,
    manuscript: path.join(book, "novel.md"),
    exportPdf: path.join(coverDir, "exports", "draft_2_digital", "wrap.pdf"),
  };
}

function seedLibrary() {
  mkdirSync(library, { recursive: true });
  const designs = path.join(library, "designs");
  mkdirSync(designs, { recursive: true });
  copyFileSync(starter, path.join(designs, `${DESIGN_NAME}.designcraft`));
  return BOOKS.map(seedBook);
}

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "inherit", env, ...options });
  child.on("error", error => console.error(`[cover-spine] ${binary}: ${error.message}`));
  owned.push(child);
  return child;
}

async function ready(url, child) {
  for (let attempt = 0; attempt < 150; attempt++) {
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
    await sleep(150);
  }
  throw lastError ?? new Error(`${id} did not appear`);
};

async function openCoverPanel(driver, book) {
  await driver.wait(until.elementLocated(
    By.css(`li[data-book-path='${book.manuscript}']`)), 20000, `${book.key}: book row missing`);
  await clickControl(driver, By.xpath(
    `//li[@data-book-path='${book.manuscript}']//div[contains(@class,'font-medium')]`),
    `${book.key} title`);
  await press(driver, "cover-panel-open");
  const deadline = Date.now() + 20000;
  while (Date.now() < deadline) {
    const panels = await driver.findElements(By.css(byTestId("cover-panel")));
    if (panels.length > 0) return panels[0];
    await sleep(150);
  }
  throw new Error(`${book.key}: cover panel missing`);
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
      return;
    }
    await sleep(150);
  }
  throw new Error(`cover output selector missing for ${profile}`);
}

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

async function exportWrap(driver, book) {
  await openCoverPanel(driver, book);
  await selectOutput(driver, "draft_2_digital");
  await setInput(driver, "cover-page-count", "320");
  await press(driver, "cover-save-setup");
  await driver.wait(async () => (await driver.findElements(By.css(byTestId("cover-error")))).length === 0,
    15000, `${book.key}: save surfaced an error`);
  await press(driver, "cover-wrap-export");
  const deadline = Date.now() + 60000;
  while (Date.now() < deadline) {
    if ((await readAttribute(driver, "cover-export-state", "data-state")) === "current") return;
    const errors = await driver.findElements(By.css(byTestId("cover-error")));
    if (errors.length > 0) {
      throw new Error(`${book.key}: export failed with `
        + `${await errors[0].getAttribute("data-error-code")}: ${await errors[0].getText()}`);
    }
    await sleep(250);
  }
  throw new Error(`${book.key}: export never reached current`);
}

function readPdf(file) {
  assert(existsSync(file), `exported wrap is missing: ${file}`);
  const result = spawnSync("pdftotext", ["-bbox", file, "-"], {
    encoding: "utf8",
    maxBuffer: 20 * 1024 * 1024,
  });
  assert(result.status === 0, `pdftotext failed: ${result.stderr}`);
  const html = result.stdout;
  const page = html.match(/<page width="([\d.]+)" height="([\d.]+)"/);
  assert(page, `no page box in ${file}`);
  const words = [...html.matchAll(
    /<word xMin="([\d.]+)" yMin="([\d.]+)" xMax="([\d.]+)" yMax="([\d.]+)">([^<]*)<\/word>/g,
  )].map(match => ({
    xMin: Number(match[1]),
    yMin: Number(match[2]),
    xMax: Number(match[3]),
    yMax: Number(match[4]),
    text: match[5],
  }));
  return { width: Number(page[1]), height: Number(page[2]), words };
}

function spineFacts(pdf, spineMm) {
  const spinePt = (spineMm / 25.4) * 72;
  const centre = pdf.width / 2;
  const band = { min: centre - spinePt / 2, max: centre + spinePt / 2 };
  const centreOf = word => (word.xMin + word.xMax) / 2;
  const spineWords = pdf.words.filter(word => centreOf(word) >= band.min && centreOf(word) <= band.max);
  const frontWords = pdf.words.filter(word => centreOf(word) > band.max + 1);
  return {
    spinePt,
    band,
    spineWords,
    frontWords,
    spineJoined: spineWords.map(word => word.text).join(""),
    spineSpaced: spineWords.map(word => word.text).join(" "),
    frontJoined: frontWords.map(word => word.text).join(" "),
  };
}

function assertSpineVolume(book, facts, expected = "XVII") {
  const label = `${book.key} (${book.spineMm} mm)`;
  assert(facts.spineJoined.includes(expected),
    `${label}: spine text must contain ${expected}; spine run was ${JSON.stringify(facts.spineSpaced)}`);
  assert(!facts.spineJoined.toUpperCase().includes("CARTEA"),
    `${label}: the long front label must not sit on the spine; spine run was ${JSON.stringify(facts.spineSpaced)}`);
  assert(facts.frontJoined.includes("CARTEA"),
    `${label}: the front volume label must stay on the front; front run was ${JSON.stringify(facts.frontJoined)}`);
  for (const word of facts.spineWords) {
    assert(word.xMin >= facts.band.min - 8 && word.xMax <= facts.band.max + 8,
      `${label}: spine word ${JSON.stringify(word.text)} must stay in the spine band `
        + `[${facts.band.min.toFixed(1)}, ${facts.band.max.toFixed(1)}], saw `
        + `[${word.xMin.toFixed(1)}, ${word.xMax.toFixed(1)}]`);
  }
  console.log(`[EVIDENCE] ${label}: spine band [${facts.band.min.toFixed(1)}, `
    + `${facts.band.max.toFixed(1)}] pt, spine text ${JSON.stringify(facts.spineSpaced)}, `
    + `front has CARTEA`);
}

let driver;
try {
  const books = seedLibrary();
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
    By.css("li[data-testid='book-item']"))).length === BOOKS.length, 30_000,
  "the seeded books did not load");

  for (const book of books) {
    console.log(`[EVIDENCE] exporting ${book.key} wrap (spine ${book.spineMm} mm)...`);
    await exportWrap(driver, book);
    const pdf = readPdf(book.exportPdf);
    const facts = spineFacts(pdf, book.spineMm);
    if (book.side) {
      // Explicit SideVolumeDisplay wins; the front label is unchanged.
      assert(facts.spineJoined.includes("IV"),
        `explicit: spine must show the explicit value; spine run was ${JSON.stringify(facts.spineSpaced)}`);
      assert(!facts.spineJoined.includes("XVII"),
        `explicit: the derived XVII must not override the explicit value; spine run ${JSON.stringify(facts.spineSpaced)}`);
      assertSpineVolume(book, facts, "IV");
      console.log(`[EVIDENCE] explicit: spine text ${JSON.stringify(facts.spineSpaced)} wins over VolumeDisplay`);
    } else {
      assertSpineVolume(book, facts, "XVII");
    }
  }

  console.log(`[SUCCESS] spine volume acceptance passed (workspace ${library})`);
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
