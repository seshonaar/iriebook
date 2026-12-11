#!/usr/bin/env node
// Native acceptance for the ISBN barcode on the paperback wrap (bdbe4ad).
//
// The feature turns a valid metadata ISBN into an EAN-13 Bookland barcode in
// the starter's back bottom-left corner. This journey renders real wraps
// through the app and reads the exported PDFs, so it measures the printed
// result rather than the merge payload:
//
//   isbn13   978-0-306-40615-7 -> EAN-13 9780306406157, approved geometry,
//                                  top-most over blurb text
//   isbn10x  0-8044-2957-X     -> EAN-13 9780804429573
//   none     no identifier     -> no barcode, no white box, unchanged blurb
//   invalid  978-0-306-40615-8 -> no barcode, no white box, no error
//
// Plus: the same ISBN book on both saved profiles (Draft2Digital and
// Bookbite), the ebook front preview staying barcode-free, an ISBN edit
// marking the export out of date, and a forced export refusal keeping the
// previous good wrap byte-identical.
//
// Profile ISBN source (c8868dc): a printed wrap prefers the rendered
// profile's copyright.isbn and falls back to edition metadata.
//
//   profile_only        no metadata ISBN, Bookbite profile ISBN
//                       978-0-00-000000-2 -> Bookbite decodes 9780000000002;
//                       Draft2Digital stays barcode-free
//   both_isbn           metadata 978-0-306-40615-7 + Bookbite profile
//                       978-0-00-000000-2 -> Bookbite prints the profile ISBN,
//                       Draft2Digital prints the metadata fallback
//   invalid_profile     an invalid profile ISBN falls back silently to
//                       metadata, or to no barcode when metadata has none
//
// Editing a profile ISBN marks only that profile's wrap out_of_date; removing
// it falls back to metadata (or no barcode).
//
// Evidence:
//   pdftoppm + zbarimg for the payload;
//   a 144 dpi raster for the white tile's printed geometry and z-order;
//   pdftotext -bbox for the blurb text comparison.
//
// No production code is modified. The only environment substitutions are the
// isolated workspace/XDG dirs, the deterministic cover fixture, and the real
// designcraft-cli/poppler/zbar binaries.

import assert from "node:assert/strict";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, statSync, symlinkSync, unlinkSync, writeFileSync } from "node:fs";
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
const port = Number(process.env.COVER_ISBN_DRIVER_PORT || 9689);
const vitePort = 1420;

for (const [label, file] of [
  ["WebKitWebDriver", nativeDriver],
  ["bundled starter", starter],
  ["cover fixture", coverFixture],
]) {
  assert(existsSync(file), `${label} is missing: ${file}`);
}
for (const [tool, args] of [
  ["pdftotext", ["-v"]],
  ["pdftoppm", ["-v"]],
  ["zbarimg", ["--version"]],
  ["python3", ["-c", "import PIL, numpy"]],
]) {
  const probe = spawnSync(tool, args, { encoding: "utf8" });
  assert(probe.error === undefined, `Native acceptance requires ${tool}`);
}

const temp = mkdtempSync("/tmp/opencode/cover-isbn-barcode-");
const library = path.join(temp, "library");
const isolatedData = path.join(temp, "data");
mkdirSync(isolatedData, { recursive: true });
// designcraft-cli resolves the starter fonts under $XDG_DATA_HOME/fonts. Keep
// app data isolated but expose the installed font tree; the starter needs
// Cinzel and Playfair Display SC.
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
const PAGE_COUNT = 320;
const SPINE_MM = 19.05;

const BLURB = [
  "The caravan left the salt road before dawn, and the lanterns of the last outpost were still burning when the first ridge opened its long blue shadow across the valley. Nobody spoke of the letter folded inside the pilot's coat, though every hand in the column had felt its weight at one time or another. The road ahead was a rumour of water, a thin line of green stitched into a country of stone.",
  "By the third night the wind had learned their names. It called them back through the passes, over the broken bridge, past the shrine where the old keeper had left a bowl of milk and a knife with no handle. The youngest of them, who had never seen the sea, began to draw maps in the dust and then to erase them before anyone could read the destinations. That was the first honest sign that the journey had become something else.",
  "They made camp beneath a shelf of black rock and told stories that were not quite true. The pilot spoke of a city built on cisterns, where every courtyard sang after rain and the market sold paper by the sheet and ink by the thimble. The cartographer spoke of a library that had been moved stone by stone across a desert, its shelves carried on the backs of patient mules. The keeper of the lanterns said nothing, and that silence became the centre of the night.",
  "When the morning came it came sideways, low and copper-coloured, and the road divided into three. One branch went down toward the river and the smell of wet earth. One climbed into a country of white grass and small, hard flowers. The third simply stopped at a wall of fallen stones and waited, as if it had forgotten what it was for. They stood there a long while, and then they chose the road that had no name.",
  "This is the story of what they carried and what they left behind: a rope, a compass with a cracked face, a book with no title page, and a promise made in a language none of them spoke well. It is also the story of the people who stayed, who kept the lamps trimmed and the doors unlatched, and who learned to read the weather in the behaviour of birds. In the end the two stories are the same story, told from opposite ends of a long road.",
].join("\n\n");

function sha256(file) {
  return createHash("sha256").update(readFileSync(file)).digest("hex");
}

function setup(trim, bleed) {
  return {
    binding: "perfect_bound",
    printer: "Synthetic printer",
    interior_paper: "Cream 80",
    cover_stock: "Matte 300",
    cover_finish: "Matte",
    trim_mm: { width: trim[0], height: trim[1] },
    bleed_mm: { top: bleed, right: bleed, bottom: bleed, left: bleed },
    fold_safety_mm: 2.5,
    minimum_spine_lettering_mm: 6.35,
    spine: { kind: "given", width_mm: SPINE_MM },
  };
}
const PROFILES = {
  default: { trim: [152.4, 228.6], bleed: 3.175 },
  draft_2_digital: { trim: [139.7, 215.9], bleed: 3.175 },
  bookbite: { trim: [148.0, 210.0], bleed: 3.0 },
};

const METADATA_ISBN = "978-0-306-40615-7";
const PROFILE_ISBN = "978-0-00-000000-2";
const PROFILE_ISBN_CHANGED = "978-0-00-000000-9";
const PROFILE_ISBN_INVALID = "978-0-00-000000-0";

const BOOKS = [
  {
    key: "isbn13",
    identifier: "  - scheme: ISBN-13\n    text: 978-0-306-40615-7\n",
    expected: "9780306406157",
  },
  {
    key: "isbn10x",
    identifier: "  - scheme: ISBN-10\n    text: 0-8044-2957-X\n",
    expected: "9780804429573",
  },
  { key: "none", identifier: "", expected: null },
  {
    key: "invalid",
    identifier: "  - scheme: ISBN-13\n    text: 978-0-306-40615-8\n",
    expected: null,
  },
  {
    key: "profile_only",
    identifier: "",
    profileIsbn: PROFILE_ISBN,
    expected: "9780000000002",
  },
  {
    key: "both_isbn",
    identifier: `  - scheme: ISBN-13\n    text: ${METADATA_ISBN}\n`,
    profileIsbn: PROFILE_ISBN,
    expected: "9780000000002",
  },
  {
    key: "invalid_profile",
    identifier: `  - scheme: ISBN-13\n    text: ${METADATA_ISBN}\n`,
    profileIsbn: PROFILE_ISBN_INVALID,
    expected: "9780306406157",
  },
  {
    key: "invalid_profile_only",
    identifier: "",
    profileIsbn: PROFILE_ISBN_INVALID,
    expected: null,
  },
];

function profileDocument(isbn) {
  return {
    id: "bookbite",
    label: "Bookbite",
    page: { width: "148mm", height: "210mm" },
    copyright: {
      type: "biblioteca_nationala_romaniei",
      author_heading: "Doe, Jane",
      title: "Barcode Acceptance",
      title_suffix: " / Cover Acceptance",
      isbn,
      catalog_number: "821.0",
    },
    identifier_display: "biblioteca_nationala_romaniei",
    readonly: true,
  };
}

function profileFile(book) {
  return path.join(book.book, "profiles", "pdf", "bookbite", "profile.json");
}

function writeProfileIsbn(book, isbn) {
  const file = profileFile(book);
  mkdirSync(path.dirname(file), { recursive: true });
  writeFileSync(file, JSON.stringify(profileDocument(isbn), null, 2));
}

function removeProfileIsbn(book) {
  const file = profileFile(book);
  if (existsSync(file)) unlinkSync(file);
}

function seedBook(book) {
  const dir = path.join(library, book.key);
  mkdirSync(dir, { recursive: true });
  writeFileSync(path.join(dir, "novel.md"), "# One\n\nFirst synthetic chapter.\n");
  writeFileSync(path.join(dir, "blurb.md"), `${BLURB}\n`);
  const identifierBlock = book.identifier ? `identifier:\n${book.identifier}` : "";
  writeFileSync(path.join(dir, "metadata.yaml"),
    `title: Barcode Acceptance\nauthor: Cover Acceptance\nlanguage: en\n${identifierBlock}`);
  copyFileSync(coverFixture, path.join(dir, "cover.jpg"));

  const coverDir = path.join(dir, ".iriebook", "covers");
  mkdirSync(coverDir, { recursive: true });
  const config = {
    format: "iriebook-designcraft-cover",
    version: 2,
    design: { name: DESIGN_NAME, sha256: sha256(starter) },
    print_setup: setup(PROFILES.default.trim, PROFILES.default.bleed),
    interior_page_count: null,
    last_export: null,
    pdf_profiles: {
      draft_2_digital: {
        print_setup: setup(PROFILES.draft_2_digital.trim, PROFILES.draft_2_digital.bleed),
        interior_page_count: null,
        last_export: null,
      },
      bookbite: {
        print_setup: setup(PROFILES.bookbite.trim, PROFILES.bookbite.bleed),
        interior_page_count: null,
        last_export: null,
      },
    },
  };
  writeFileSync(path.join(coverDir, "config.json"), JSON.stringify(config, null, 2));

  const seeded = {
    ...book,
    book: dir,
    manuscript: path.join(dir, "novel.md"),
    coverDir,
    exportPdf: profile => path.join(coverDir, "exports", profile, "wrap.pdf"),
    previewPng: path.join(coverDir, "previews", "front.png"),
  };
  if (book.profileIsbn) writeProfileIsbn(seeded, book.profileIsbn);
  return seeded;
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
  child.on("error", error => console.error(`[cover-isbn] ${binary}: ${error.message}`));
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

const byTestId = id => `[data-testid='${id}']`;
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

async function clickControl(driver, locator, label, timeout = 20000) {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      const element = await driver.findElement(locator);
      await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
      if (!(await element.isDisplayed())) {
        throw Object.assign(new Error("not visible"), { name: "ElementNotInteractableError" });
      }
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
}
const press = (driver, id, timeout = 20000) =>
  clickControl(driver, By.css(byTestId(id)), id, timeout);

async function readAttribute(driver, id, attribute, timeout = 15000) {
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
}

async function waitFor(driver, predicate, timeout, message) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    if (await predicate()) return;
    await sleep(250);
  }
  throw new Error(message);
}

async function openCoverPanel(driver, book) {
  await driver.wait(until.elementLocated(
    By.css(`li[data-book-path='${book.manuscript}']`)), 20000, `${book.key}: book row missing`);
  await clickControl(driver, By.xpath(
    `//li[@data-book-path='${book.manuscript}']//div[contains(@class,'cursor-pointer')]`),
    `${book.key} title`);
  try {
    await press(driver, "cover-panel-open");
  } catch (error) {
    const dump = await driver.executeScript(`
      return {
        testids: [...document.querySelectorAll("[data-testid]")].map(el => el.getAttribute("data-testid")),
        tabs: [...document.querySelectorAll("[role='tab']")].map(el => el.textContent.trim()),
        body: document.body.innerText.slice(0, 1200),
      };
    `);
    console.error(`[DEBUG] ${book.key} cover tab missing: ${JSON.stringify(dump)}`);
    throw error;
  }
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
    // The design selector also has an empty option. Identify the output
    // selector by the saved profile ids, then set the requested value.
    const select = await driver.executeScript(`
      return [...document.querySelectorAll("[data-testid='cover-panel'] select")]
        .find(element => [...element.options].some(option => option.value === "draft_2_digital")) ?? null;
    `);
    if (select) {
      await driver.executeScript(
        "arguments[0].value = arguments[1]; arguments[0].dispatchEvent(new Event('change', { bubbles: true }));",
        select, profile);
      await sleep(300);
      return;
    }
    await sleep(150);
  }
  throw new Error(`cover output selector missing for ${profile || "ebook"}`);
}

async function reloadPanel(driver, profile = "draft_2_digital") {
  // Force CoverPanel's load() to re-read metadata and the profile from disk.
  await selectOutput(driver, "");
  await selectOutput(driver, profile);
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

async function exportWrap(driver, book, profile) {
  await openCoverPanel(driver, book);
  await selectOutput(driver, profile);
  await setInput(driver, "cover-page-count", String(PAGE_COUNT));
  await press(driver, "cover-save-setup");
  await waitFor(driver, async () =>
    (await driver.findElements(By.css(byTestId("cover-error")))).length === 0,
  15000, `${book.key}/${profile}: save surfaced an error`);
  await press(driver, "cover-wrap-export");
  await waitFor(driver, async () => {
    if ((await readAttribute(driver, "cover-export-state", "data-state")) === "current") return true;
    const errors = await driver.findElements(By.css(byTestId("cover-error")));
    if (errors.length > 0) {
      throw new Error(`${book.key}/${profile}: export failed with `
        + `${await errors[0].getAttribute("data-error-code")}: ${await errors[0].getText()}`);
    }
    return false;
  }, 60000, `${book.key}/${profile}: export never reached current`);
}

function readPdfWords(file) {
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

function rasterize(pdf, dpi, out) {
  const result = spawnSync("pdftoppm", ["-r", String(dpi), "-png", "-singlefile", pdf, out], {
    encoding: "utf8",
  });
  assert(result.status === 0, `pdftoppm failed: ${result.stderr}`);
  return `${out}.png`;
}

function decodeBarcodes(png) {
  const result = spawnSync("zbarimg", ["--quiet", "--raw", png], { encoding: "utf8" });
  const lines = result.stdout.split(/\r?\n/).map(line => line.trim()).filter(Boolean);
  return lines;
}

const MEASURE = `
import sys, json
from PIL import Image
import numpy as np
png, x0f, x1f, y0f, y1f = sys.argv[1], float(sys.argv[2]), float(sys.argv[3]), float(sys.argv[4]), float(sys.argv[5])
image = Image.open(png).convert("RGB")
a = np.asarray(image)
h, w, _ = a.shape
x0, x1 = int(w * x0f), int(w * x1f)
y0, y1 = int(h * y0f), int(h * y1f)
crop = a[y0:y1, x0:x1]
white = (crop[:, :, 0] >= 245) & (crop[:, :, 1] >= 245) & (crop[:, :, 2] >= 245)
ys, xs = np.where(white)
result = {"page": [w, h], "white_count": int(white.sum()), "bbox": None, "gold_inside": 0}
if len(xs):
    bx0, bx1 = int(xs.min()) + x0, int(xs.max()) + x0
    by0, by1 = int(ys.min()) + y0, int(ys.max()) + y0
    result["bbox"] = [bx0, by0, bx1, by1]
    tile = a[by0:by1 + 1, bx0:bx1 + 1]
    gold = (tile[:, :, 0] > 180) & (tile[:, :, 1] > 120) & (tile[:, :, 2] < 120)
    result["gold_inside"] = int(gold.sum())
print(json.dumps(result))
`;

function measureTile(png) {
  const result = spawnSync("python3", ["-c", MEASURE, png, "0.0", "0.45", "0.55", "1.0"], {
    encoding: "utf8",
  });
  assert(result.status === 0, `tile measurement failed: ${result.stderr}`);
  return JSON.parse(result.stdout.trim());
}

function trimBox(profile, pageWidthPt, pageHeightPt) {
  const facts = PROFILES[profile];
  const mm = value => value * 72 / 25.4;
  const trimW = mm(facts.trim[0]);
  const trimH = mm(facts.trim[1]);
  const bleed = mm(facts.bleed);
  const spine = mm(SPINE_MM);
  const expectedWithBleed = [2 * trimW + spine + 2 * bleed, trimH + 2 * bleed];
  const expectedTrimOnly = [2 * trimW + spine, trimH];
  const near = (a, b) => Math.abs(a - b) < 1.0;
  if (near(pageWidthPt, expectedWithBleed[0]) && near(pageHeightPt, expectedWithBleed[1])) {
    return { left: bleed, bottom: bleed, withBleed: true };
  }
  if (near(pageWidthPt, expectedTrimOnly[0]) && near(pageHeightPt, expectedTrimOnly[1])) {
    return { left: 0, bottom: 0, withBleed: false };
  }
  throw new Error(`${profile}: page ${pageWidthPt.toFixed(2)}x${pageHeightPt.toFixed(2)} pt `
    + `does not match ${expectedWithBleed.map(v => v.toFixed(2)).join("x")} (with bleed) or `
    + `${expectedTrimOnly.map(v => v.toFixed(2)).join("x")} (trim only)`);
}

function tileGeometry(png, profile) {
  const measured = measureTile(png);
  const pageWidthPt = measured.page[0] / 2;
  const pageHeightPt = measured.page[1] / 2;
  const trim = trimBox(profile, pageWidthPt, pageHeightPt);
  if (!measured.bbox) return { ...measured, tile: null, trim };
  const [x0, y0, x1, y1] = measured.bbox.map(value => value / 2);
  const tile = {
    leftMm: (x0 - trim.left) * 25.4 / 72,
    bottomMm: (pageHeightPt - y1 - trim.bottom) * 25.4 / 72,
    widthMm: (x1 - x0) * 25.4 / 72,
    heightMm: (y1 - y0) * 25.4 / 72,
    x0, y0, x1, y1,
  };
  return { ...measured, tile, trim };
}

function assertApprovedGeometry(label, measured) {
  assert(measured.bbox, `${label}: no white barcode tile found`);
  const tile = measured.tile;
  const close = (actual, expected, tolerance, name) => {
    if (Math.abs(actual - expected) > tolerance) {
      assert.fail(`${label}: ${name} ${actual.toFixed(2)} mm, expected `
        + `${expected.toFixed(2)} +/- ${tolerance.toFixed(2)} mm`);
    }
  };
  close(tile.leftMm, 15.0, 0.75, "left margin");
  close(tile.bottomMm, 5.0, 0.75, "bottom margin");
  close(tile.widthMm, 40.57, 0.5, "tile width");
  close(tile.heightMm, 21.17, 0.5, "tile height");
  console.log(`[EVIDENCE] ${label}: tile ${tile.widthMm.toFixed(2)} x ${tile.heightMm.toFixed(2)} mm, `
    + `left ${tile.leftMm.toFixed(2)} mm, bottom ${tile.bottomMm.toFixed(2)} mm `
    + `(${measured.trim.withBleed ? "bleed page" : "trim page"})`);
}

function assertDecodes(label, png, expected) {
  const decoded = decodeBarcodes(png);
  assert.equal(decoded.length, 1,
    `${label}: expected exactly one barcode, zbarimg saw ${JSON.stringify(decoded)}`);
  assert.equal(decoded[0], expected,
    `${label}: barcode decoded ${decoded[0]}, expected ${expected}`);
  console.log(`[EVIDENCE] ${label}: zbarimg decoded ${decoded[0]}`);
}

function backPanelWords(words, pageWidthPt) {
  // The back panel is the leftmost third of the wrap. The spine starts at the
  // first fold, so a word ending left of the page centre cannot be spine text.
  return words
    .filter(word => word.xMin >= 0 && word.xMax <= pageWidthPt / 2 - 10)
    .map(word => `${word.text}@${word.xMin.toFixed(2)},${word.yMin.toFixed(2)}`)
    .sort();
}

function imageDiff(a, b) {
  const result = spawnSync("python3", ["-c", `
import sys
from PIL import Image, ImageChops
a = Image.open(sys.argv[1]).convert("RGB")
b = Image.open(sys.argv[2]).convert("RGB")
if a.size != b.size:
    print("size", a.size, b.size)
    sys.exit(2)
diff = ImageChops.difference(a, b)
print(diff.getbbox() is not None)
sys.exit(0)
`, a, b], { encoding: "utf8" });
  assert(result.status === 0, `image comparison failed: ${result.stderr}`);
  return result.stdout.trim() === "true";
}

let driver;
try {
  const books = Object.fromEntries(seedLibrary().map(book => [book.key, book]));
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

  // ---- isbn13 on Draft2Digital: payload, geometry, z-order, blurb ---------
  console.log("[EVIDENCE] exporting isbn13 on draft_2_digital...");
  await exportWrap(driver, books.isbn13, "draft_2_digital");
  const isbn13Pdf = books.isbn13.exportPdf("draft_2_digital");
  const isbn13Png300 = rasterize(isbn13Pdf, 300, path.join(temp, "isbn13-d2d-300"));
  assertDecodes("isbn13/draft_2_digital", isbn13Png300, "9780306406157");

  const isbn13Png144 = rasterize(isbn13Pdf, 144, path.join(temp, "isbn13-d2d-144"));
  const isbn13Geometry = tileGeometry(isbn13Png144, "draft_2_digital");
  assertApprovedGeometry("isbn13/draft_2_digital", isbn13Geometry);
  assert.equal(isbn13Geometry.gold_inside, 0,
    "isbn13/draft_2_digital: the white barcode tile must cover the blurb, "
    + `but ${isbn13Geometry.gold_inside} gold pixels show through`);

  const isbn13Words = readPdfWords(isbn13Pdf);
  const underTile = isbn13Words.words.filter(word => {
    const cx = (word.xMin + word.xMax) / 2;
    const cy = (word.yMin + word.yMax) / 2;
    return isbn13Geometry.bbox
      && cx >= isbn13Geometry.tile.x0 && cx <= isbn13Geometry.tile.x1
      && cy >= isbn13Geometry.tile.y0 && cy <= isbn13Geometry.tile.y1;
  });
  assert(underTile.length > 0,
    "isbn13/draft_2_digital: the blurb must reach under the barcode tile "
    + "so the top-most claim is exercised");
  console.log(`[EVIDENCE] isbn13/draft_2_digital: ${underTile.length} blurb word(s) under the tile, `
    + `gold pixels inside ${isbn13Geometry.gold_inside}`);

  // ---- ISBN-10 conversion ------------------------------------------------
  console.log("[EVIDENCE] exporting isbn10x on draft_2_digital...");
  await exportWrap(driver, books.isbn10x, "draft_2_digital");
  const isbn10Pdf = books.isbn10x.exportPdf("draft_2_digital");
  const isbn10Png = rasterize(isbn10Pdf, 300, path.join(temp, "isbn10x-d2d-300"));
  assertDecodes("isbn10x/draft_2_digital", isbn10Png, "9780804429573");

  // ---- no ISBN and invalid ISBN -----------------------------------------
  console.log("[EVIDENCE] exporting none on draft_2_digital...");
  await exportWrap(driver, books.none, "draft_2_digital");
  const nonePdf = books.none.exportPdf("draft_2_digital");
  const nonePng300 = rasterize(nonePdf, 300, path.join(temp, "none-d2d-300"));
  assert.deepEqual(decodeBarcodes(nonePng300), [],
    "none/draft_2_digital: an exported wrap without an ISBN must not contain a barcode");
  const nonePng144 = rasterize(nonePdf, 144, path.join(temp, "none-d2d-144"));
  const noneGeometry = measureTile(nonePng144);
  assert(noneGeometry.white_count < 50,
    `none/draft_2_digital: expected no white barcode box, saw ${noneGeometry.white_count} white pixels`);
  console.log(`[EVIDENCE] none/draft_2_digital: no barcode, ${noneGeometry.white_count} white pixels in the corner`);

  const noneWords = readPdfWords(nonePdf);
  assert.deepEqual(
    backPanelWords(noneWords.words, noneWords.width),
    backPanelWords(isbn13Words.words, isbn13Words.width),
    "the barcode must not change the blurb text or its layout",
  );
  console.log("[EVIDENCE] none/draft_2_digital: back-panel text matches isbn13");

  console.log("[EVIDENCE] exporting invalid on draft_2_digital...");
  await exportWrap(driver, books.invalid, "draft_2_digital");
  const invalidPdf = books.invalid.exportPdf("draft_2_digital");
  const invalidPng300 = rasterize(invalidPdf, 300, path.join(temp, "invalid-d2d-300"));
  assert.deepEqual(decodeBarcodes(invalidPng300), [],
    "invalid/draft_2_digital: an invalid ISBN must not produce a barcode");
  const invalidPng144 = rasterize(invalidPdf, 144, path.join(temp, "invalid-d2d-144"));
  const invalidGeometry = measureTile(invalidPng144);
  assert(invalidGeometry.white_count < 50,
    `invalid/draft_2_digital: expected no white barcode box, saw ${invalidGeometry.white_count} white pixels`);
  assert.equal((await driver.findElements(By.css(byTestId("cover-error")))).length, 0,
    "invalid/draft_2_digital: an invalid ISBN must stay silent");
  console.log(`[EVIDENCE] invalid/draft_2_digital: no barcode, ${invalidGeometry.white_count} white pixels, no error`);

  // ---- second saved profile ---------------------------------------------
  console.log("[EVIDENCE] exporting isbn13 on bookbite...");
  await exportWrap(driver, books.isbn13, "bookbite");
  const bookbitePdf = books.isbn13.exportPdf("bookbite");
  const bookbitePng300 = rasterize(bookbitePdf, 300, path.join(temp, "isbn13-bookbite-300"));
  assertDecodes("isbn13/bookbite", bookbitePng300, "9780306406157");
  const bookbitePng144 = rasterize(bookbitePdf, 144, path.join(temp, "isbn13-bookbite-144"));
  const bookbiteGeometry = tileGeometry(bookbitePng144, "bookbite");
  assertApprovedGeometry("isbn13/bookbite", bookbiteGeometry);
  assert.equal(bookbiteGeometry.gold_inside, 0,
    "isbn13/bookbite: the white barcode tile must cover the blurb");

  // ---- profile ISBN source ------------------------------------------------
  // c8868dc: a printed wrap prefers the rendered profile's copyright.isbn.
  // These books carry the ISBN only in profiles/pdf/bookbite/profile.json, or
  // in both the profile and edition metadata, so the printed source is
  // unambiguous.
  console.log("[EVIDENCE] exporting profile_only on bookbite (profile ISBN source)...");
  await exportWrap(driver, books.profile_only, "bookbite");
  const profileOnlyPdf = books.profile_only.exportPdf("bookbite");
  const profileOnlyPng300 = rasterize(profileOnlyPdf, 300, path.join(temp, "profile-only-bookbite-300"));
  assertDecodes("profile_only/bookbite", profileOnlyPng300, "9780000000002");
  const profileOnlyPng144 = rasterize(profileOnlyPdf, 144, path.join(temp, "profile-only-bookbite-144"));
  const profileOnlyGeometry = tileGeometry(profileOnlyPng144, "bookbite");
  assertApprovedGeometry("profile_only/bookbite", profileOnlyGeometry);
  assert.equal(profileOnlyGeometry.gold_inside, 0,
    "profile_only/bookbite: the white barcode tile must cover the blurb");
  const profileOnlyWords = readPdfWords(profileOnlyPdf);
  const profileOnlyUnderTile = profileOnlyWords.words.filter(word => {
    const cx = (word.xMin + word.xMax) / 2;
    const cy = (word.yMin + word.yMax) / 2;
    return profileOnlyGeometry.bbox
      && cx >= profileOnlyGeometry.tile.x0 && cx <= profileOnlyGeometry.tile.x1
      && cy >= profileOnlyGeometry.tile.y0 && cy <= profileOnlyGeometry.tile.y1;
  });
  assert(profileOnlyUnderTile.length > 0,
    "profile_only/bookbite: the blurb must reach under the barcode tile "
    + "so the top-most claim is exercised");
  console.log(`[EVIDENCE] profile_only/bookbite: ${profileOnlyUnderTile.length} blurb word(s) under `
    + `the tile, gold pixels inside ${profileOnlyGeometry.gold_inside}`);

  console.log("[EVIDENCE] exporting profile_only on draft_2_digital (no profile or metadata ISBN)...");
  await exportWrap(driver, books.profile_only, "draft_2_digital");
  const profileOnlyD2dPdf = books.profile_only.exportPdf("draft_2_digital");
  const profileOnlyD2dPng = rasterize(profileOnlyD2dPdf, 300, path.join(temp, "profile-only-d2d-300"));
  assert.deepEqual(decodeBarcodes(profileOnlyD2dPng), [],
    "profile_only/draft_2_digital: an unselected profile's ISBN must not leak into another wrap");
  const profileOnlyD2d144 = rasterize(profileOnlyD2dPdf, 144, path.join(temp, "profile-only-d2d-144"));
  const profileOnlyD2dGeometry = measureTile(profileOnlyD2d144);
  assert(profileOnlyD2dGeometry.white_count < 50,
    `profile_only/draft_2_digital: expected no white barcode box, saw ${profileOnlyD2dGeometry.white_count} white pixels`);
  assert.equal((await driver.findElements(By.css(byTestId("cover-error")))).length, 0,
    "profile_only/draft_2_digital: the wrap must render without an error");
  console.log(`[EVIDENCE] profile_only/draft_2_digital: no barcode, `
    + `${profileOnlyD2dGeometry.white_count} white pixels, wrap rendered`);

  console.log("[EVIDENCE] exporting both_isbn on bookbite and draft_2_digital...");
  await exportWrap(driver, books.both_isbn, "bookbite");
  assertDecodes("both_isbn/bookbite",
    rasterize(books.both_isbn.exportPdf("bookbite"), 300, path.join(temp, "both-isbn-bookbite-300")),
    "9780000000002");
  await exportWrap(driver, books.both_isbn, "draft_2_digital");
  assertDecodes("both_isbn/draft_2_digital",
    rasterize(books.both_isbn.exportPdf("draft_2_digital"), 300, path.join(temp, "both-isbn-d2d-300")),
    "9780306406157");
  console.log("[EVIDENCE] both_isbn: Bookbite prints the profile ISBN, "
    + "Draft2Digital falls back to metadata");

  console.log("[EVIDENCE] exporting invalid_profile on bookbite (silent metadata fallback)...");
  await exportWrap(driver, books.invalid_profile, "bookbite");
  assertDecodes("invalid_profile/bookbite",
    rasterize(books.invalid_profile.exportPdf("bookbite"), 300,
      path.join(temp, "invalid-profile-bookbite-300")),
    "9780306406157");
  assert.equal((await driver.findElements(By.css(byTestId("cover-error")))).length, 0,
    "invalid_profile/bookbite: an invalid profile ISBN must stay silent");
  console.log("[EVIDENCE] invalid_profile/bookbite: profile ISBN ignored, "
    + "metadata ISBN printed, no error");

  console.log("[EVIDENCE] exporting invalid_profile_only on bookbite (no barcode)...");
  await exportWrap(driver, books.invalid_profile_only, "bookbite");
  const invalidProfileOnlyPdf = books.invalid_profile_only.exportPdf("bookbite");
  const invalidProfileOnlyPng = rasterize(invalidProfileOnlyPdf, 300,
    path.join(temp, "invalid-profile-only-bookbite-300"));
  assert.deepEqual(decodeBarcodes(invalidProfileOnlyPng), [],
    "invalid_profile_only/bookbite: an invalid profile ISBN with no metadata ISBN "
    + "must not print a barcode");
  const invalidProfileOnly144 = rasterize(invalidProfileOnlyPdf, 144,
    path.join(temp, "invalid-profile-only-bookbite-144"));
  const invalidProfileOnlyGeometry = measureTile(invalidProfileOnly144);
  assert(invalidProfileOnlyGeometry.white_count < 50,
    `invalid_profile_only/bookbite: expected no white barcode box, saw ${invalidProfileOnlyGeometry.white_count} white pixels`);
  assert.equal((await driver.findElements(By.css(byTestId("cover-error")))).length, 0,
    "invalid_profile_only/bookbite: an invalid profile ISBN must stay silent");
  console.log(`[EVIDENCE] invalid_profile_only/bookbite: no barcode, `
    + `${invalidProfileOnlyGeometry.white_count} white pixels, no error, wrap rendered`);

  // ---- ebook front preview ----------------------------------------------
  console.log("[EVIDENCE] previewing the ebook front for isbn13 and none...");
  await openCoverPanel(driver, books.isbn13);
  await selectOutput(driver, "");
  await press(driver, "cover-ebook-preview");
  await waitFor(driver, async () =>
    existsSync(books.isbn13.previewPng) && statSync(books.isbn13.previewPng).size > 1000,
  30000, "isbn13: front preview did not appear");
  const isbn13Front = path.join(temp, "isbn13-front.png");
  copyFileSync(books.isbn13.previewPng, isbn13Front);
  assert.deepEqual(decodeBarcodes(isbn13Front), [],
    "the ebook front preview must not contain a barcode");

  await openCoverPanel(driver, books.none);
  await selectOutput(driver, "");
  await press(driver, "cover-ebook-preview");
  await waitFor(driver, async () =>
    existsSync(books.none.previewPng) && statSync(books.none.previewPng).size > 1000,
  30000, "none: front preview did not appear");
  assert.equal(imageDiff(isbn13Front, books.none.previewPng), false,
    "the ebook front preview must be pixel-identical with and without an ISBN");

  await openCoverPanel(driver, books.profile_only);
  await selectOutput(driver, "");
  await press(driver, "cover-ebook-preview");
  await waitFor(driver, async () =>
    existsSync(books.profile_only.previewPng) && statSync(books.profile_only.previewPng).size > 1000,
  30000, "profile_only: front preview did not appear");
  assert.deepEqual(decodeBarcodes(books.profile_only.previewPng), [],
    "a profile-ISBN book's ebook front preview must not contain a barcode");
  assert.equal(imageDiff(books.none.previewPng, books.profile_only.previewPng), false,
    "a profile-ISBN book's ebook front preview must be pixel-identical to the no-ISBN front");
  console.log("[EVIDENCE] ebook front: profile-ISBN book has no barcode and identical pixels");

  // ---- freshness: change the ISBN after a good export -------------------
  console.log("[EVIDENCE] changing the ISBN after the good export...");
  writeFileSync(path.join(books.isbn13.book, "metadata.yaml"),
    "title: Barcode Acceptance\nauthor: Cover Acceptance\nlanguage: en\n"
    + "identifier:\n  - scheme: ISBN-13\n    text: 978-0-8044-2957-3\n");
  await openCoverPanel(driver, books.isbn13);
  await reloadPanel(driver);
  await waitFor(driver, async () =>
    (await readAttribute(driver, "cover-export-state", "data-state")) === "out_of_date",
  15000, "a changed ISBN must mark the existing export out of date");
  await setInput(driver, "cover-page-count", String(PAGE_COUNT));
  await press(driver, "cover-save-setup");
  await press(driver, "cover-wrap-export");
  await waitFor(driver, async () =>
    (await readAttribute(driver, "cover-export-state", "data-state")) === "current",
  60000, "the re-export with the changed ISBN never reached current");
  const changedPng = rasterize(books.isbn13.exportPdf("draft_2_digital"), 300,
    path.join(temp, "isbn13-changed-300"));
  assertDecodes("isbn13 changed", changedPng, "9780804429573");
  console.log("[EVIDENCE] freshness: ISBN change -> out_of_date -> new decode 9780804429573");

  // Removing the ISBN also marks the export stale and removes the barcode.
  writeFileSync(path.join(books.isbn13.book, "metadata.yaml"),
    "title: Barcode Acceptance\nauthor: Cover Acceptance\nlanguage: en\n");
  await openCoverPanel(driver, books.isbn13);
  await reloadPanel(driver);
  await waitFor(driver, async () =>
    (await readAttribute(driver, "cover-export-state", "data-state")) === "out_of_date",
  15000, "removing the ISBN must mark the existing export out of date");
  await setInput(driver, "cover-page-count", String(PAGE_COUNT));
  await press(driver, "cover-save-setup");
  await press(driver, "cover-wrap-export");
  await waitFor(driver, async () =>
    (await readAttribute(driver, "cover-export-state", "data-state")) === "current",
  60000, "the re-export without an ISBN never reached current");
  const removedPng = rasterize(books.isbn13.exportPdf("draft_2_digital"), 300,
    path.join(temp, "isbn13-removed-300"));
  assert.deepEqual(decodeBarcodes(removedPng), [],
    "removing the ISBN must remove the barcode on the next export");
  console.log("[EVIDENCE] freshness: ISBN removed -> out_of_date -> no barcode");

  // ---- profile ISBN freshness --------------------------------------------
  // both_isbn exported Bookbite with the profile ISBN and Draft2Digital with
  // the metadata fallback. Editing the profile ISBN must stale only Bookbite.
  console.log("[EVIDENCE] editing the Bookbite profile ISBN after a good export...");
  writeProfileIsbn(books.both_isbn, PROFILE_ISBN_CHANGED);
  await openCoverPanel(driver, books.both_isbn);
  await reloadPanel(driver, "bookbite");
  await waitFor(driver, async () =>
    (await readAttribute(driver, "cover-export-state", "data-state")) === "out_of_date",
  15000, "a changed profile ISBN must mark that profile's wrap out of date");
  await setInput(driver, "cover-page-count", String(PAGE_COUNT));
  await press(driver, "cover-save-setup");
  await press(driver, "cover-wrap-export");
  await waitFor(driver, async () =>
    (await readAttribute(driver, "cover-export-state", "data-state")) === "current",
  60000, "the re-export with the changed profile ISBN never reached current");
  assertDecodes("both_isbn/bookbite changed",
    rasterize(books.both_isbn.exportPdf("bookbite"), 300,
      path.join(temp, "both-isbn-bookbite-changed-300")),
    "9780000000009");
  console.log("[EVIDENCE] profile freshness: edit -> out_of_date -> new decode 9780000000009");

  await reloadPanel(driver, "draft_2_digital");
  await waitFor(driver, async () =>
    (await readAttribute(driver, "cover-export-state", "data-state")) === "current",
  15000, "editing the Bookbite profile ISBN must not stale the Draft2Digital wrap");
  console.log("[EVIDENCE] profile freshness: only the edited profile went out_of_date");

  // Removing the profile ISBN falls back to the metadata ISBN.
  removeProfileIsbn(books.both_isbn);
  await reloadPanel(driver, "bookbite");
  await waitFor(driver, async () =>
    (await readAttribute(driver, "cover-export-state", "data-state")) === "out_of_date",
  15000, "removing the profile ISBN must mark that profile's wrap out of date");
  await setInput(driver, "cover-page-count", String(PAGE_COUNT));
  await press(driver, "cover-save-setup");
  await press(driver, "cover-wrap-export");
  await waitFor(driver, async () =>
    (await readAttribute(driver, "cover-export-state", "data-state")) === "current",
  60000, "the re-export without the profile ISBN never reached current");
  assertDecodes("both_isbn/bookbite removed",
    rasterize(books.both_isbn.exportPdf("bookbite"), 300,
      path.join(temp, "both-isbn-bookbite-removed-300")),
    "9780306406157");
  console.log("[EVIDENCE] profile freshness: remove -> out_of_date -> "
    + "metadata fallback 9780306406157");

  // ---- forced refusal keeps the previous good wrap ----------------------
  console.log("[EVIDENCE] forcing a print refusal after a good export...");
  await openCoverPanel(driver, books.none);
  await selectOutput(driver, "draft_2_digital");
  const goodWrap = books.none.exportPdf("draft_2_digital");
  const goodHash = sha256(goodWrap);
  await setInput(driver, "cover-spine-width", "5");
  await press(driver, "cover-save-setup");
  await press(driver, "cover-wrap-export");
  const error = await driver.wait(until.elementLocated(By.css(byTestId("cover-error"))), 60000,
    "the narrow-spine refusal must surface");
  const code = await error.getAttribute("data-error-code");
  assert.equal(code, "spine_safety", `expected spine_safety, saw ${code}: ${await error.getText()}`);
  assert.equal(sha256(goodWrap), goodHash,
    "a refused export must leave the previous good wrap byte-identical");
  console.log("[EVIDENCE] forced refusal: spine_safety surfaced, previous wrap hash unchanged");

  console.log(`[SUCCESS] ISBN barcode acceptance passed (workspace ${library})`);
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
