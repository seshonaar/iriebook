#!/usr/bin/env node
// Narrow native row: adopt the approved preview through the Cover panel and confirm
// (a) the revision-based UI binding adopts exactly the previewed PNG and
// (b) the legacy profile artwork sentinel stays byte-identical.
//
// Deliberately smaller than e2e-cover-adoption-freshness.js: no page-count/freshness, no reopen.
// Run only when the maintainer confirms the settled revision and locator stability.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";

const ui = path.resolve(import.meta.dirname, "..");
const fixtureDir = process.env.COVER_FIXTURE_DIR || "/tmp/opencode/dc-native";
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
const port = Number(process.env.COVER_ADOPTION_PORT || 9686);
const scratch = mkdtempSync("/tmp/opencode/cover-adoption-");
const legacyJpeg = readFileSync(path.resolve(ui, "../iriebook-ui-common/tests/fixtures/legacy-cover.jpg"));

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

function seed(library) {
  const book = path.join(library, "original");
  mkdirSync(book, { recursive: true });
  writeFileSync(path.join(book, "novel.md"), "## One\n\nFirst.\n\n## Two\n\nSecond.\n");
  writeFileSync(path.join(book, "metadata.yaml"),
    "title: Synthetic cover title\nauthor: Cover Acceptance\nlanguage: ro\n");
  writeFileSync(path.join(book, "cover.jpg"), legacyJpeg);
  const profileDir = path.join(book, "profiles", "pdf", "draft_2_digital");
  mkdirSync(profileDir, { recursive: true });
  writeFileSync(path.join(profileDir, "printcover.jpg"), legacyJpeg);

  const coverDir = path.join(book, ".iriebook", "covers");
  mkdirSync(coverDir, { recursive: true });
  const designsDir = path.join(library, "designs");
  mkdirSync(designsDir, { recursive: true });
  const template = path.join(fixtureDir, "E2E.designcraft");
  assert.ok(existsSync(template), `fixture template missing: ${template}`);
  const designPath = path.join(designsDir, "E2E.designcraft");
  copyFileSync(template, designPath);
  const sha = createHash("sha256").update(readFileSync(designPath)).digest("hex");
  const printSetup = { binding: "perfect_bound", printer: "Synthetic printer", interior_paper: "Cream 80",
    cover_stock: "Matte 300", cover_finish: "Matte", trim_mm: { width: 152.4, height: 228.6 },
    bleed_mm: { top: 3.175, right: 3.175, bottom: 3.175, left: 3.175 }, fold_safety_mm: 5.0,
    minimum_spine_lettering_mm: 6.35, spine: { kind: "given", width_mm: 19.05 } };
  writeFileSync(path.join(coverDir, "config.json"), JSON.stringify({
    format: "iriebook-designcraft-cover", version: 2,
    design: { name: "E2E", sha256: sha },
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
  }, null, 2));
  return { book, manuscript: path.join(book, "novel.md"), cover: path.join(book, "cover.jpg"),
    sentinel: path.join(profileDir, "printcover.jpg"), coverDir };
}

const byTestId = id => `[data-testid='${id}']`;
const state = (d, id, attr = "data-state") => d.findElement(By.css(byTestId(id))).getAttribute(attr);
const press = async (d, id, timeout = 20000) => {
  const element = await d.wait(until.elementLocated(By.css(byTestId(id))), timeout, `missing: ${id}`);
  await d.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
  await d.wait(until.elementIsVisible(element), 5000);
  await element.click();
};
const waitState = (d, id, expected, timeout = 30000) =>
  d.wait(async () => (await state(d, id)) === expected, timeout, `${id} never became ${expected}`);

async function startDriver(library) {
  const env = { ...process.env, IRIEBOOK_WORKSPACE: library,
    XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_DATA_HOME: path.join(scratch, "data") };
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(port), "--native-port", String(port + 1)], { env });
  await ready(`http://127.0.0.1:${port}/status`, server);
  return server;
}

async function boot() {
  return new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({ browserName: "wry",
      "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
}

async function openPanel(d, fixture) {
  const row = await d.wait(until.elementLocated(
    By.css(`li[data-book-path='${fixture.manuscript}']`)), 20000, "book row missing");
  await (await row.findElement(By.xpath(".//div[contains(@class,'font-medium')]"))).click();
  await (await d.wait(until.elementLocated(By.css(byTestId("cover-panel-open"))), 20000, "Cover tab missing")).click();
  return d.wait(until.elementLocated(By.css(byTestId("cover-panel"))), 20000, "Cover panel missing");
}

function decodedDifference(left, right) {
  const result = spawnSync("magick", ["compare", "-metric", "AE", left, right, "null:"],
    { encoding: "utf8" });
  const metric = (result.stderr || "").trim();
  assert.ok(metric, `magick compare produced no metric (status ${result.status})`);
  return Number.parseFloat(metric.split(/\s+/)[0]);
}

try {
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  const vite = start(process.execPath,
    [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"],
    { cwd: ui });
  await ready("http://127.0.0.1:1420", vite);

  const library = path.join(scratch, "library");
  const fixture = seed(library);
  await startDriver(library);
  driver = await boot();
  await openPanel(driver, fixture);
  const legacy = readFileSync(fixture.cover);
  const sentinel = readFileSync(fixture.sentinel);
  assert.equal((await driver.findElements(By.css(byTestId("cover-legacy-profile-artwork")))).length, 0,
    "the removed legacy profile artwork label must stay absent");

  await press(driver, "cover-ebook-preview");
  await driver.wait(until.elementLocated(By.css(byTestId("cover-ebook-preview-image"))), 30000,
    "preview image missing");
  const previewFile = path.join(fixture.coverDir, "previews", "front.png");
  assert.ok(existsSync(previewFile), "preview PNG missing");
  assert.deepEqual(readFileSync(fixture.cover), legacy, "preview must not adopt");

  // The button supplies the approved preview revision to coverAdoptFront(bookPath, revision).
  await press(driver, "cover-use-as-ebook");
  await waitState(driver, "cover-adoption-state", "adopted");
  assert.equal((await driver.findElements(By.css(byTestId("cover-effective-cover")))).length, 0,
    "the removed effective-cover label must stay absent");
  const adopted = readFileSync(fixture.cover);
  assert.notDeepEqual(adopted, legacy, "adoption must change cover.jpg");
  const differing = decodedDifference(previewFile, fixture.cover);
  const total = 864 * 1296;
  assert.ok(differing / total < 0.05,
    `the adopted image must be the approved preview (${differing} pixels differ)`);
  assert.deepEqual(readFileSync(fixture.sentinel), sentinel, "adoption must not touch printcover.jpg");
  console.log("ADOPTION ok: revision-bound adoption matches the approved preview, sentinel untouched");

  console.log(`PASS: narrow adoption-only rerun; fixtures at ${scratch}`);
} finally {
  try { if (driver) await driver.quit(); } catch { /* gone */ }
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
}
