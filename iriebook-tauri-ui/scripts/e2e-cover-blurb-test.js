#!/usr/bin/env node
// Native acceptance for merged cover blurb line breaking (production 491219e).
//
// Seeds one book with the bundled starter design and the Romanian blurb whose
// "să-l" reaches a line end at the pre-fix behaviour. The bind is bold-marked,
// so the run also pins bold+No Break overlap. Drives a normal Generate wrap and
// Export wrap, extracts the blurb block with pdftotext, and checks:
//
//   BLURB_EXPECT=broken  the pre-fix split is reproduced ("să-" / "l ...")
//   BLURB_EXPECT=fixed   no blurb line ends in a hyphen, "să-l" stays whole,
//                        a bold "să-i" stays whole, the text layer is unchanged
//                        (no U+2011/U+2060/U+FEFF/U+200B), and Generate wrap does
//                        not touch the export.
//
// The same script at the parent proves the fixture reproduces the bug; at the
// fix it proves the contract. No production edit.
import assert from "node:assert/strict";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, symlinkSync, writeFileSync } from "node:fs";
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { homedir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";

const expectation = process.env.BLURB_EXPECT ?? "fixed";
assert.ok(["broken", "fixed"].includes(expectation), `BLURB_EXPECT must be broken or fixed: ${expectation}`);

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const workspaceRoot = path.resolve(ui, "..");
const starter = path.join(workspaceRoot, "iriebook/resources/cover-starter.designcraft");
const coverFixture = path.join(ui, "scripts/fixtures/cover-preview.jpg");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
const port = Number(process.env.BLURB_DRIVER_PORT || 9691);
const vitePort = 1420;

assert(existsSync(nativeDriver), `Native acceptance requires WebKitWebDriver; missing ${nativeDriver}`);
assert(existsSync(starter), `Bundled starter is missing: ${starter}`);
assert(existsSync(coverFixture), `Cover fixture is missing: ${coverFixture}`);
for (const tool of ["pdftotext", "pdftohtml", "pdffonts", "designcraft-cli"]) {
  const probe = spawnSync(tool, ["--version"], { encoding: "utf8" });
  assert(probe.error === undefined, `Native acceptance requires ${tool}`);
}

const temp = mkdtempSync("/tmp/opencode/cover-blurb-");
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

// The markup the book provides. The adapter strips the bold markers, applies
// bold to the marked words, and then applies No Break to the bind. The merged
// plain text below is what the PDF text layer must preserve after whitespace
// collapse.
const BLURB_SOURCE = [
  "**Ea** nu își mai dorește propriul nume.",
  "Vine dintr-o lume fără lumină, fără atingeri, fără cuvinte. A fost fragmentată până nu a mai rămas nimic din puterea ce ar fi trebuit să-i aparțină.",
  "Încă mai speră într-o lume mai bună. Și este hotărâtă să pornească pe un drum pe care nimeni nu a îndrăznit să-l străbată vreodată.",
  "**El** este cel care nu mai are dreptul la identitate și cuvinte. Nici la alegeri.",
  "Sub ghețurile Nordului, ea vine **să-i** aducă povești despre o lume pe care el nu a învățat niciodată să o vadă.",
  "",
  "Își pot câștiga ei numele?",
  "",
  "Al patrulea volum al seriei este o poveste despre identitate, libertate și redescoperirea sinelui.",
].join("\n");
const BLURB = BLURB_SOURCE.replaceAll("**", "");

const DESIGN_NAME = "IrieBook Starter";
const DESIGN_SHA = createHash("sha256").update(readFileSync(starter)).digest("hex");

function setup() {
  return {
    binding: "perfect_bound",
    printer: "",
    interior_paper: "",
    cover_stock: "",
    cover_finish: "",
    trim_mm: { width: 148.0, height: 210.0 },
    bleed_mm: { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 },
    fold_safety_mm: 0.0,
    minimum_spine_lettering_mm: 0.0,
    spine: { kind: "given", width_mm: 19.05 },
    use_front_artwork_on_wrap: false,
  };
}

function seedBook() {
  const book = path.join(library, "blurb");
  mkdirSync(book, { recursive: true });
  writeFileSync(path.join(book, "novel.md"), "# One\n\nFirst synthetic chapter.\n\n# Two\n\nSecond synthetic chapter.\n");
  writeFileSync(path.join(book, "metadata.yaml"),
    "title: Cronicile Tăcerii\nauthor: Iulia Balint\nseries: Cronicile\nvolume: 4\nlanguage: ro\n");
  writeFileSync(path.join(book, "blurb.md"), `${BLURB_SOURCE}\n`);
  copyFileSync(coverFixture, path.join(book, "cover.jpg"));
  copyFileSync(coverFixture, path.join(book, "cover-wrap.jpg"));

  const designs = path.join(library, "designs");
  mkdirSync(designs, { recursive: true });
  copyFileSync(starter, path.join(designs, `${DESIGN_NAME}.designcraft`));

  const coverDir = path.join(book, ".iriebook", "covers");
  mkdirSync(coverDir, { recursive: true });
  const printSetup = setup();
  const config = {
    format: "iriebook-designcraft-cover",
    version: 2,
    design: { name: DESIGN_NAME, sha256: DESIGN_SHA },
    print_setup: printSetup,
    interior_page_count: 397,
    last_export: null,
    pdf_profiles: {
      bookbite: {
        print_setup: printSetup,
        interior_page_count: 397,
        last_export: null,
      },
    },
  };
  writeFileSync(path.join(coverDir, "config.json"), JSON.stringify(config, null, 2));
  return {
    key: "blurb",
    manuscript: path.join(book, "novel.md"),
    configPath: path.join(coverDir, "config.json"),
    receiptsPath: path.join(coverDir, "exports", "receipts.json"),
    previewPdf: path.join(coverDir, "previews", "bookbite", "wrap-preview.pdf"),
    exportPdf: path.join(coverDir, "exports", "bookbite", "wrap.pdf"),
  };
}

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "inherit", env, ...options });
  child.on("error", error => console.error(`[cover-blurb] ${binary}: ${error.message}`));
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

async function openCoverPanel(driver, book) {
  await driver.wait(until.elementLocated(
    By.css(`li[data-book-path='${book.manuscript}']`)), 20000, `${book.key}: book row missing`);
  await clickControl(driver, By.xpath(
    `//li[@data-book-path='${book.manuscript}']//div[contains(@class,'font-medium')]`),
    `${book.key} title`);
  await driver.wait(async () => {
    const rows = await driver.findElements(By.css(`li[data-book-path='${book.manuscript}']`));
    if (rows.length === 0) return false;
    const classes = (await rows[0].getAttribute("class")) ?? "";
    return classes.split(/\s+/).includes("bg-accent");
  }, 20000, `${book.key}: book row did not become the viewed row`);
  await press(driver, "cover-panel-open");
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
  const dump = await driver.executeScript(`
    return {
      selects: [...document.querySelectorAll("[data-testid='cover-panel'] select")].map(select => ({
        disabled: select.disabled,
        options: [...select.options].map(option => ({ value: option.value, text: option.textContent })),
      })),
      panel: document.querySelector("[data-testid='cover-panel']")?.innerText.slice(0, 1200) ?? null,
      error: document.querySelector("[data-testid='cover-error']")?.innerText ?? null,
    };
  `);
  console.error(`[DEBUG] output selector dump: ${JSON.stringify(dump)}`);
  throw new Error(`cover output selector missing for ${profile}`);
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

function readReceipts(book) {
  if (!existsSync(book.receiptsPath)) return null;
  return JSON.parse(readFileSync(book.receiptsPath, "utf8"));
}

function exportStamp(book) {
  try {
    const receipts = readReceipts(book);
    return receipts?.pdf_profiles?.bookbite?.last_export?.exported_at ?? null;
  } catch {
    return null;
  }
}

async function generatePreview(driver, book) {
  await driver.wait(async () => {
    const buttons = await driver.findElements(By.css(byTestId("cover-wrap-preview")));
    return buttons.length > 0 && await buttons[0].isEnabled();
  }, 20000, "generate wrap did not become enabled");
  await press(driver, "cover-wrap-preview");
  await driver.wait(until.elementLocated(By.css(byTestId("cover-wrap-preview-result"))), 120000,
    "wrap preview result missing");
  await driver.wait(async () => {
    const buttons = await driver.findElements(By.css(byTestId("cover-wrap-preview")));
    return buttons.length > 0 && await buttons[0].isEnabled();
  }, 120000, "generate wrap did not finish");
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
    if (exportStamp(book) !== before && exportStamp(book) !== null) {
      committed = true;
      break;
    }
    await sleep(200);
  }
  if (!committed) throw new Error(`${book.key}: the wrap export never committed`);
  await driver.wait(async () => {
    const buttons = await driver.findElements(By.css(byTestId("cover-wrap-export")));
    return buttons.length > 0 && await buttons[0].isEnabled();
  }, 120000, `${book.key}: the export command did not finish`);
  assert.equal(await readAttribute(driver, "cover-export-state", "data-state"), "current",
    "the wrap export must finish current");
}

const normalized = value => value.replace(/\s+/g, " ").trim();

function blurbBlock(pdf) {
  assert(existsSync(pdf), `wrap PDF is missing: ${pdf}`);
  const result = spawnSync("pdftotext", ["-enc", "UTF-8", "-layout", pdf, "-"], {
    encoding: "utf8", maxBuffer: 20 * 1024 * 1024,
  });
  assert.equal(result.status, 0, `pdftotext failed: ${result.stderr}`);
  const lines = result.stdout.split("\n");
  const start = lines.findIndex(line => line.includes("Ea nu își mai dorește propriul nume."));
  assert(start >= 0, `the blurb start is missing from ${pdf}:\n${result.stdout}`);
  const end = lines.findIndex((line, index) =>
    index >= start && line.includes("redescoperirea sinelui."));
  assert(end > start, `the blurb end is missing from ${pdf}:\n${result.stdout}`);
  return lines.slice(start, end + 1);
}

function assertTextLayer(lines) {
  const text = lines.join("\n");
  for (const [label, code] of [
    ["U+2011 non-breaking hyphen", "\u2011"],
    ["U+2060 word joiner", "\u2060"],
    ["U+FEFF zero-width no-break space", "\ufeff"],
    ["U+200B zero-width space", "\u200b"],
  ]) {
    assert.equal(text.includes(code), false, `the blurb text layer must not contain ${label}`);
  }
  assert.equal(text.includes("\u002d"), true, "the blurb must keep the ASCII hyphen");
  return text;
}

function assertBold(pdf) {
  const fonts = spawnSync("pdffonts", [pdf], { encoding: "utf8", maxBuffer: 20 * 1024 * 1024 });
  assert.equal(fonts.status, 0, `pdffonts failed: ${fonts.stderr}`);
  assert.match(fonts.stdout, /NotoSerif-Bold/,
    "the bold-marked blurb must use the bold Noto Serif face");
  const xml = spawnSync("pdftohtml", ["-xml", "-hidden", "-stdout", pdf], {
    encoding: "utf8", maxBuffer: 20 * 1024 * 1024,
  });
  assert.equal(xml.status, 0, `pdftohtml failed: ${xml.stderr}`);
  return xml.stdout;
}

function assertBlurb(lines, pdf) {
  const text = assertTextLayer(lines);
  const xml = assertBold(pdf);
  const block = normalized(text);
  if (expectation === "broken") {
    const split = lines.findIndex(line => /să-\s*$/.test(line));
    assert(split >= 0, `the fixture must reproduce the split in ${pdf}:\n${lines.join("\n")}`);
    assert(/^\s*l\b/.test(lines[split + 1]),
      `the split must resume with "l ...":\n${lines.slice(split, split + 2).join("\n")}`);
    assert(block.includes("să- l"), `the broken text layer must read "să- l": ${block}`);
    console.log(`[EVIDENCE] ${path.basename(pdf)}: pre-fix split reproduced at "să-" / "l ..."`);
    return;
  }
  const hyphenEnd = lines.findIndex(line => /[-\u2010]\s*$/.test(line));
  assert(hyphenEnd < 0,
    `no blurb line may end in a hyphen:\n${lines.join("\n")}`);
  assert(block.includes("să-l străbată"),
    `"să-l străbată" must stay whole in the text layer: ${block}`);
  assert.equal(block, normalized(BLURB), "the blurb text layer must be unchanged");
  assert.match(xml, /<b>să-i<\/b>/,
    "the bold bind must stay whole inside one bold span");
  console.log(`[EVIDENCE] ${path.basename(pdf)}: no hyphen line endings, bold "să-i" whole, text layer unchanged`);
}

let driver;
try {
  const book = seedBook();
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
    By.css("li[data-testid='book-item']"))).length === 1, 30_000,
  "the seeded book did not load");

  await openCoverPanel(driver, book);
  await selectOutput(driver, "bookbite");
  await waitPageCount(driver, 397, "blurb bookbite");

  // Generate wrap writes the preview only; the exported artifact stays absent.
  await generatePreview(driver, book);
  assert(existsSync(book.previewPdf), "Generate wrap must write the wrap preview");
  assert.equal(existsSync(book.exportPdf), false,
    "Generate wrap must not write the exported wrap");
  assertBlurb(blurbBlock(book.previewPdf), book.previewPdf);

  await exportWrap(driver, book);
  assert(existsSync(book.exportPdf), "Export wrap must write wrap.pdf");
  assertBlurb(blurbBlock(book.exportPdf), book.exportPdf);
  const config = JSON.parse(readFileSync(book.configPath, "utf8"));
  assert.equal("last_export" in config, false, "config.json must not store last_export");
  assert.equal("last_printed_edges" in config, false, "config.json must not store last_printed_edges");
  assert.equal("last_export" in (config.pdf_profiles?.bookbite ?? {}), false,
    "profile config must not store last_export");
  assert.equal("last_printed_edges" in (config.pdf_profiles?.bookbite ?? {}), false,
    "profile config must not store last_printed_edges");
  const receipts = readReceipts(book);
  assert(receipts, "Export wrap must write the ignored exports/receipts.json sidecar");
  assert.match(receipts.pdf_profiles?.bookbite?.last_export?.exported_at ?? "", /\d{4}-\d{2}-\d{2}T/,
    "the sidecar must record the bookbite wrap export");
  console.log("[EVIDENCE] export wrote the ignored receipts sidecar and left versioned config free of receipts");

  // Generate again after the export: the exported artifact must stay untouched.
  const exportedBytes = readFileSync(book.exportPdf);
  await generatePreview(driver, book);
  assert.deepEqual(readFileSync(book.exportPdf), exportedBytes,
    "Generate wrap must not change the exported wrap");
  console.log("[EVIDENCE] generate after export left wrap.pdf byte-identical");

  console.log(`[SUCCESS] cover blurb acceptance passed (${expectation}, workspace ${library})`);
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
