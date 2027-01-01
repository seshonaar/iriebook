#!/usr/bin/env node
// Native acceptance for the cover preview dialog (production 25f0fd4,
// "fix(ui): fit the cover preview inside its dialog").
//
// The bug was only visible in a real WebKit engine: the dialog cleared the
// measured image size from a mount effect that could run after the image load
// event, so the cover stayed at its natural resolution and only a corner was
// visible. jsdom cannot reproduce that timing, and React's passive wheel
// listener rejected preventDefault, so a plain wheel zoomed and scrolled at the
// same time. This journey drives the real app and a real large cover:
//
//   1. opening the cover preview fits the whole image inside the viewport
//      (natural size > viewport, rendered size <= viewport, aspect preserved);
//   2. a plain wheel scrolls the image and does not zoom it;
//   3. Ctrl+wheel zooms the image without scrolling the app shell;
//   4. the zoom controls stay on a visible surface, reset restores the fit,
//      and Close dismisses the dialog.
//
// All state lives in a temp workspace with isolated XDG dirs. Ports are
// overridable so another session's server is never disturbed.

import assert from "node:assert/strict";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Builder, By, Key, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const workspaceRoot = path.resolve(ui, "..");
const fixture = path.join(ui, "scripts/fixtures/cover-preview.jpg");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
const port = Number(process.env.COVER_PREVIEW_DRIVER_PORT || 9687);
const vitePort = 1420;
assert(existsSync(nativeDriver), `Native acceptance requires WebKitWebDriver; missing ${nativeDriver}`);
assert(existsSync(fixture), `Cover preview fixture is missing: ${fixture}`);

const temp = mkdtempSync("/tmp/opencode/cover-preview-dialog-");
const library = path.join(temp, "library");
const env = {
  ...process.env,
  IRIEBOOK_WORKSPACE: library,
  XDG_CONFIG_HOME: path.join(temp, "config"),
  XDG_DATA_HOME: path.join(temp, "data"),
};

function seedLibrary() {
  const book = path.join(library, "preview-book");
  mkdirSync(book, { recursive: true });
  writeFileSync(path.join(book, "novel.md"), "# Preview\n\n## One\n\nFirst chapter.\n");
  writeFileSync(
    path.join(book, "metadata.yaml"),
    "title: Preview Book\nauthor: Cover Acceptance\nlanguage: en\n",
  );
  // A real, colour-rich 600x900 JPEG: larger than the dialog viewport, so a
  // failure to fit shows as a cropped corner rather than a harmless match.
  copyFileSync(fixture, path.join(book, "cover.jpg"));
}

const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "inherit", env, ...options });
  child.on("error", error => console.error(`[cover-preview] ${binary}: ${error.message}`));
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

async function measure(driver) {
  return driver.executeScript(`
    const viewport = document.querySelector("[data-testid='image-preview-viewport']");
    if (!viewport) return null;
    const image = viewport.querySelector("img");
    const controls = document.querySelector("[data-testid='image-preview-controls']");
    const rect = element => {
      if (!element) return null;
      const box = element.getBoundingClientRect();
      return { x: box.x, y: box.y, width: box.width, height: box.height,
               top: box.top, right: box.right, bottom: box.bottom, left: box.left };
    };
    return {
      viewport: {
        rect: rect(viewport),
        clientWidth: viewport.clientWidth,
        clientHeight: viewport.clientHeight,
        scrollTop: viewport.scrollTop,
        scrollLeft: viewport.scrollLeft,
        scrollWidth: viewport.scrollWidth,
        scrollHeight: viewport.scrollHeight,
      },
      image: {
        rect: rect(image),
        naturalWidth: image?.naturalWidth ?? 0,
        naturalHeight: image?.naturalHeight ?? 0,
        complete: Boolean(image?.complete),
        styleWidth: image?.style.width ?? "",
        styleHeight: image?.style.height ?? "",
      },
      controls: rect(controls),
      innerWidth,
      innerHeight,
      scrollY: window.scrollY,
    };
  `);
}

async function waitForPreview(driver) {
  const deadline = Date.now() + 20_000;
  while (Date.now() < deadline) {
    const state = await measure(driver);
    // The dialog renders the image hidden until it has both loaded and measured.
    if (state?.image.complete && state.image.naturalWidth > 0 && state.image.rect.width > 0) {
      return state;
    }
    await driver.sleep(100);
  }
  throw new Error("cover preview did not load and measure within 20s");
}

async function wheel(driver, x, y, deltaY, { control = false } = {}) {
  const actions = driver.actions({ async: true });
  if (control) await actions.keyDown(Key.CONTROL);
  await actions.scroll(Math.round(x), Math.round(y), 0, deltaY);
  if (control) await actions.keyUp(Key.CONTROL);
  await actions.perform();
  await driver.sleep(400);
}

function assertInside(label, inner, outer, tolerance = 1) {
  assert(
    inner.left >= outer.left - tolerance
      && inner.top >= outer.top - tolerance
      && inner.right <= outer.right + tolerance
      && inner.bottom <= outer.bottom + tolerance,
    `${label} must stay inside its frame: ${JSON.stringify({ inner, outer })}`,
  );
}

let driver;
try {
  seedLibrary();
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

  await driver.wait(until.elementLocated(By.css("li[data-testid='book-item']")), 30_000,
    "the seeded book did not load");
  await (await driver.findElement(By.css("li[data-testid='book-item']"))).click();

  // The metadata surface loads the cover thumbnail as a data URL; clicking it
  // opens the full-resolution preview.
  const thumbnail = await driver.wait(
    until.elementLocated(By.css("[data-testid='metadata-view'] img[alt='Book cover']")),
    20_000,
    "the cover thumbnail did not render",
  );
  await driver.wait(async () => thumbnail.isDisplayed().catch(() => false), 10_000,
    "the cover thumbnail stayed hidden");
  await thumbnail.click();

  const fitted = await waitForPreview(driver);
  console.log(`[EVIDENCE] viewport ${fitted.viewport.clientWidth}x${fitted.viewport.clientHeight}`
    + ` natural ${fitted.image.naturalWidth}x${fitted.image.naturalHeight}`
    + ` rendered ${Math.round(fitted.image.rect.width)}x${Math.round(fitted.image.rect.height)}`
    + ` window ${fitted.innerWidth}x${fitted.innerHeight}`);

  assert(fitted.viewport.clientWidth > 0 && fitted.viewport.clientHeight > 0,
    "the preview viewport must have a measurable size");
  assert(
    fitted.image.naturalWidth > fitted.viewport.clientWidth
      || fitted.image.naturalHeight > fitted.viewport.clientHeight,
    `the fixture must exceed the viewport to exercise fitting: ${JSON.stringify(fitted.image)}`,
  );
  assert(
    fitted.image.rect.width <= fitted.viewport.clientWidth + 2
      && fitted.image.rect.height <= fitted.viewport.clientHeight + 2,
    `the whole cover must fit inside the viewport: rendered `
      + `${fitted.image.rect.width}x${fitted.image.rect.height} vs `
      + `${fitted.viewport.clientWidth}x${fitted.viewport.clientHeight}`,
  );
  assertInside("the fitted cover", fitted.image.rect, fitted.viewport.rect, 2);
  assertInside("the preview frame", fitted.viewport.rect, {
    left: 0, top: 0, right: fitted.innerWidth, bottom: fitted.innerHeight,
  });
  const naturalAspect = fitted.image.naturalWidth / fitted.image.naturalHeight;
  const renderedAspect = fitted.image.rect.width / fitted.image.rect.height;
  assert(Math.abs(naturalAspect - renderedAspect) < 0.01,
    `the fitted cover must keep its aspect ratio: ${naturalAspect} vs ${renderedAspect}`);
  assert.equal(fitted.scrollY, 0, "opening the preview must not move the app shell");

  assert(fitted.controls, "the zoom controls must render");
  assertInside("the zoom controls", fitted.controls, {
    left: 0, top: 0, right: fitted.innerWidth, bottom: fitted.innerHeight,
  });

  // 1. Aim the wheel at the middle of the image, not the dialog chrome.
  const centerX = fitted.image.rect.x + fitted.image.rect.width / 2;
  const centerY = fitted.image.rect.y + fitted.image.rect.height / 2;

  // 2. Zoom in deliberately, so there is something to scroll.
  await (await driver.findElement(By.css("[data-testid='image-preview-zoom-in']"))).click();
  await driver.sleep(300);
  const zoomed = await measure(driver);
  assert(zoomed.image.rect.width > fitted.image.rect.width + 1,
    `zoom in must enlarge the cover: ${zoomed.image.rect.width} vs ${fitted.image.rect.width}`);
  assert(zoomed.viewport.scrollHeight > zoomed.viewport.clientHeight
    || zoomed.viewport.scrollWidth > zoomed.viewport.clientWidth,
    `the zoomed cover must overflow its viewport so scrolling is meaningful: ${JSON.stringify(zoomed.viewport)}`);

  // 3. A plain wheel scrolls the image and must not change its zoom.
  const widthBeforeWheel = zoomed.image.rect.width;
  await wheel(driver, centerX, centerY, 500);
  const scrolled = await measure(driver);
  assert(scrolled.viewport.scrollTop > 0,
    `a plain wheel must scroll the zoomed cover: ${JSON.stringify(scrolled.viewport)}`);
  assert(Math.abs(scrolled.image.rect.width - widthBeforeWheel) < 1,
    `a plain wheel must not zoom the cover: ${scrolled.image.rect.width} vs ${widthBeforeWheel}`);
  assert.equal(scrolled.scrollY, 0, "scrolling the preview must not move the app shell");
  console.log(`[EVIDENCE] plain wheel: scrollTop=${scrolled.viewport.scrollTop}`
    + ` imageWidth=${Math.round(scrolled.image.rect.width)} scrollY=${scrolled.scrollY}`);

  // 4. Ctrl+wheel zooms instead of scrolling. Some WebKitWebDriver builds do
  //    not carry the Control modifier into the wheel event, so fall back to a
  //    real WheelEvent with ctrlKey set when the driver drops it.
  const scrollBeforeCtrl = scrolled.viewport.scrollTop;
  const widthBeforeCtrl = scrolled.image.rect.width;
  await wheel(driver, centerX, centerY, -300, { control: true });
  let ctrlWheeled = await measure(driver);
  if (ctrlWheeled.image.rect.width <= widthBeforeCtrl + 1) {
    console.log("[EVIDENCE] driver dropped the Control modifier; dispatching a real ctrl+wheel event");
    await driver.executeScript(`
      const viewport = document.querySelector("[data-testid='image-preview-viewport']");
      const box = viewport.getBoundingClientRect();
      viewport.dispatchEvent(new WheelEvent("wheel", {
        deltaY: -300,
        ctrlKey: true,
        bubbles: true,
        cancelable: true,
        clientX: box.x + box.width / 2,
        clientY: box.y + box.height / 2,
      }));
    `);
    await driver.sleep(400);
    ctrlWheeled = await measure(driver);
  }
  assert(ctrlWheeled.image.rect.width > widthBeforeCtrl + 1,
    `Ctrl+wheel must zoom the cover: ${ctrlWheeled.image.rect.width} vs ${widthBeforeCtrl}`);
  assert.equal(ctrlWheeled.scrollY, 0, "Ctrl+wheel must not move the app shell");
  console.log(`[EVIDENCE] ctrl+wheel: imageWidth ${Math.round(widthBeforeCtrl)}`
    + ` -> ${Math.round(ctrlWheeled.image.rect.width)}`
    + ` viewportScroll ${scrollBeforeCtrl} -> ${ctrlWheeled.viewport.scrollTop}`);

  // 5. Reset returns to the fitted size; the dialog closes cleanly.
  await (await driver.findElement(By.css("[data-testid='image-preview-reset']"))).click();
  await driver.sleep(300);
  const reset = await measure(driver);
  assert(
    Math.abs(reset.image.rect.width - fitted.image.rect.width) <= 2.5
      && Math.abs(reset.image.rect.height - fitted.image.rect.height) <= 2.5,
    `reset must restore the fitted size: ${reset.image.rect.width}x${reset.image.rect.height}`
      + ` vs ${fitted.image.rect.width}x${fitted.image.rect.height}`,
  );

  const close = await driver.findElement(
    By.xpath("//button[.//span[normalize-space()='Close']]"),
  );
  assert(await close.isDisplayed(), "the dialog close control must be visible");
  await close.click();
  await driver.wait(async () => (await driver.findElements(
    By.css("[data-testid='image-preview-viewport']"),
  )).length === 0, 10_000, "the preview dialog did not close");
  assert.equal((await measure(driver)), null, "the preview viewport must be gone after Close");

  console.log(`[SUCCESS] cover preview dialog acceptance passed (workspace ${library})`);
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
