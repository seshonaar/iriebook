#!/usr/bin/env node
// Native Ducesa office-cat acceptance (compact real-app smoke):
// A. Default-visible, localized cat on the status bar with clickable petting
//    (purr clip, localized bubble, hearts), real pointer drag to a pinned spot,
//    settings show/hide, and persistence across fresh app processes.
// B. Reset position returns her home; hiding persists across a fresh process
//    and re-enabling works; real tab switches hop to the active tab panel with
//    the side-view hop sheet and back home when that panel disappears.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { spawn, spawnSync } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { switchTab } from "./e2e-translation-creation.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native Ducesa E2E requires WebKitWebDriver. Missing: ${nativeDriver}`);

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/ducesa-cat-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const gitGlobalConfig = path.join(scratch, "gitconfig");
writeFileSync(gitGlobalConfig, "");
const basePort = Number(process.env.DUCESA_DRIVER_PORT || 9940);
const vitePort = Number(process.env.IRIEBOOK_E2E_VITE_PORT || 1420);
const viteUrl = `http://127.0.0.1:${vitePort}`;

const owned = [];
let vite = null;
let driver = null;
let driverPortCursor = 0;
let stage = "init";

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}

async function ready(url, child) {
  for (let i = 0; i < 200; i += 1) {
    if (child?.exitCode !== null) throw new Error(`process exited: ${child.exitCode}`);
    try {
      if ((await fetch(url)).ok) return;
    } catch { /* starting */ }
    await sleep(100);
  }
  throw new Error(`service did not start: ${url}`);
}

async function poll(probe, timeout, message, interval = 100) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    const value = await probe();
    if (value) return value;
    await sleep(interval);
  }
  throw new Error(message);
}

function writeBook(library) {
  const originalDir = path.join(library, "original");
  mkdirSync(originalDir, { recursive: true });
  writeFileSync(path.join(originalDir, "novel.md"), "## Chapter One\n\nA calm room for a small office cat.\n");
  writeFileSync(path.join(originalDir, "metadata.yaml"),
    "title: Ducesa Library\nauthor: E2E Author\nlanguage: en\n");
}

function profileDirs() {
  const root = path.join(scratch, "profile");
  const dirs = {
    config: path.join(root, "config"),
    data: path.join(root, "data"),
    cache: path.join(root, "cache"),
    state: path.join(root, "state"),
  };
  for (const dir of Object.values(dirs)) mkdirSync(dir, { recursive: true });
  return dirs;
}

const profile = profileDirs();

async function bootSession(library) {
  const port = basePort + (driverPortCursor++) * 2;
  const env = {
    ...process.env,
    TMPDIR: tmpDir,
    GIT_CONFIG_GLOBAL: gitGlobalConfig,
    GIT_CONFIG_NOSYSTEM: "1",
    GIT_TERMINAL_PROMPT: "0",
    XDG_CONFIG_HOME: profile.config,
    XDG_DATA_HOME: profile.data,
    XDG_CACHE_HOME: profile.cache,
    XDG_STATE_HOME: profile.state,
    IRIEBOOK_WORKSPACE: library,
  };
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(port), "--native-port", String(port + 1)],
    { env });
  await ready(`http://127.0.0.1:${port}/status`, server);
  const session = await new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({
      browserName: "wry",
      "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") },
    }).build();
  await session.manage().setTimeouts({ implicit: 0 });
  await session.wait(async () => (await session.findElements(By.css("li[data-testid='book-item']"))).length > 0,
    30000, "book row did not load");
  return session;
}

async function closeDriver() {
  if (!driver) return;
  try { await driver.quit(); } catch { /* gone */ }
  driver = null;
  await sleep(700);
}

async function locate(locator, timeout = 15000, message) {
  return driver.wait(until.elementLocated(locator), timeout, message ?? `Element not found: ${locator}`);
}

async function catSnapshot() {
  return driver.executeScript(`
    const overlay = document.querySelector("[data-testid='ducesa-overlay']");
    const cat = document.querySelector("[data-testid='ducesa-cat']");
    const sprite = document.querySelector("[data-testid='ducesa-sprite']");
    const bubble = document.querySelector("[data-testid='ducesa-bubble']");
    const pet = document.querySelector("button[aria-label='Pet Ducesa']");
    const status = document.querySelector("[data-cat-perch='status']");
    const rect = (el) => {
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return { left: r.left, top: r.top, right: r.right, bottom: r.bottom, width: r.width, height: r.height };
    };
    const panels = [...document.querySelectorAll("[data-cat-perch='panel']")]
      .filter(el => {
        const r = el.getBoundingClientRect();
        const style = getComputedStyle(el);
        return r.width > 0 && r.height > 0 && style.display !== "none" && style.visibility !== "hidden";
      })
      .map(el => ({
        rect: rect(el),
        active: el.closest("[role='tabpanel']")?.getAttribute("data-state") === "active",
      }));
    return {
      overlayExists: !!overlay,
      overlayPointerEvents: overlay ? getComputedStyle(overlay).pointerEvents : null,
      cat: cat ? {
        clip: cat.getAttribute("data-clip"),
        pettable: cat.getAttribute("data-pettable") === "true",
        transform: cat.style.transform,
        rect: rect(cat),
      } : null,
      sprite: sprite ? {
        clip: sprite.getAttribute("data-clip"),
        frame: sprite.getAttribute("data-frame"),
        backgroundImage: getComputedStyle(sprite).backgroundImage,
      } : null,
      bubble: bubble ? { key: bubble.getAttribute("data-bubble"), text: (bubble.textContent || "").trim() } : null,
      hearts: document.querySelectorAll("[data-testid='ducesa-heart']").length,
      petButton: pet ? {
        label: pet.getAttribute("aria-label"),
        title: pet.getAttribute("title"),
        rect: rect(pet),
      } : null,
      statusRect: rect(status),
      panels,
      storedEnabled: localStorage.getItem("iriebook.ducesa-enabled"),
      storedPosition: localStorage.getItem("iriebook.ducesa-position"),
      viewport: { width: window.innerWidth, height: window.innerHeight },
    };
  `);
}

function anchorOf(snapshot) {
  return { x: snapshot.cat.rect.left + 48, y: snapshot.cat.rect.top + 88.8 };
}

function assertHome(snapshot, label) {
  assert.ok(snapshot.overlayExists && snapshot.cat, `${label}: Ducesa overlay/cat missing`);
  assert.equal(snapshot.cat.pettable, true, `${label}: cat must be pettable on the calm status perch`);
  assert.ok(snapshot.petButton, `${label}: Pet Ducesa button missing`);
  assert.equal(snapshot.petButton.label, "Pet Ducesa", `${label}: localized pet label mismatch`);
  assert.equal(snapshot.petButton.title, "Pet Ducesa", `${label}: localized pet title mismatch`);
  const status = snapshot.statusRect;
  const anchor = anchorOf(snapshot);
  const centerX = status.left + status.width / 2;
  assert.ok(Math.abs(anchor.x - centerX) <= 3, `${label}: cat x ${anchor.x} not centered on status bar ${centerX}`);
  assert.ok(Math.abs(anchor.y - status.top) <= 3, `${label}: cat paws y ${anchor.y} not on status bar top ${status.top}`);
}

async function waitForOverlay(timeout = 15000) {
  return poll(async () => {
    const snapshot = await catSnapshot();
    return snapshot.overlayExists && snapshot.cat ? snapshot : null;
  }, timeout, "Ducesa overlay did not appear");
}

async function waitForPettable(timeout = 15000) {
  return poll(async () => {
    const snapshot = await catSnapshot();
    if (!snapshot.overlayExists || !snapshot.cat || !snapshot.cat.pettable || !snapshot.petButton) return null;
    if (snapshot.cat.clip === "walk" || snapshot.cat.clip === "hop") return null;
    return snapshot;
  }, timeout, "Ducesa never became pettable");
}

async function waitForHome(timeout = 10000) {
  return poll(async () => {
    const snapshot = await catSnapshot();
    if (!snapshot.overlayExists || !snapshot.cat || !snapshot.cat.pettable) return null;
    if (snapshot.cat.clip === "walk" || snapshot.cat.clip === "hop") return null;
    const status = snapshot.statusRect;
    const anchor = anchorOf(snapshot);
    const centerX = status.left + status.width / 2;
    if (Math.abs(anchor.x - centerX) > 3 || Math.abs(anchor.y - status.top) > 3) return null;
    return snapshot;
  }, timeout, "Ducesa did not settle home on the status bar");
}

async function settingsState() {
  return driver.executeScript(`
    const dialog = document.querySelector("[data-testid='settings-dialog']");
    if (!dialog) return null;
    const r = dialog.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) return null;
    const toggle = dialog.querySelector("[role='switch'][aria-label='Show Ducesa']");
    const reset = [...dialog.querySelectorAll("button")]
      .find(button => (button.textContent || "").trim() === "Reset position");
    return {
      text: dialog.innerText || "",
      title: (dialog.querySelector("h2")?.textContent || "").trim(),
      toggleChecked: toggle ? Boolean(toggle.checked) : null,
      resetDisabled: reset ? reset.disabled : null,
    };
  `);
}

async function openSettings() {
  const button = await locate(By.css("[data-testid='open-settings']"), 10000, "Settings gear missing");
  assert.equal(await button.getAttribute("aria-label"), "Settings", "settings gear aria-label");
  assert.equal(await button.getAttribute("title"), "Settings", "settings gear title");
  await button.click();
  return poll(() => settingsState(), 10000, "Settings dialog did not open");
}

async function toggleShowDucesa(expected) {
  const toggle = await locate(By.css("[data-testid='settings-dialog'] [role='switch'][aria-label='Show Ducesa']"),
    5000, "Show Ducesa switch missing");
  await (await toggle.findElement(By.xpath(".."))).click();
  const state = await poll(async () => {
    const current = await settingsState();
    return current && current.toggleChecked === expected ? current : null;
  }, 5000, `Show Ducesa did not become ${expected ? "on" : "off"}`);
  return state;
}

async function closeSettings() {
  await (await locate(By.css("[data-testid='settings-dialog'] > button"), 5000, "Settings close button missing")).click();
  await poll(async () => (await settingsState()) === null, 5000, "Settings dialog did not close");
}

async function resetFromSettings() {
  const reset = await locate(By.xpath("//*[@data-testid='settings-dialog']//button[normalize-space()='Reset position']"),
    5000, "Reset position missing");
  assert.equal(await reset.isEnabled(), true, "Reset position must be enabled for a saved spot");
  await reset.click();
  await poll(async () => {
    const state = await settingsState();
    return state && state.resetDisabled === true
      && state.text.includes("Drag Ducesa to pin her in a cozy spot.") ? state : null;
  }, 5000, "Reset position did not clear the saved spot");
}

async function petWithClick() {
  const start = await waitForPettable();
  assert.equal(start.cat.pettable, true, "cat must be pettable before click");
  await (await locate(By.css("button[aria-label='Pet Ducesa']"), 5000, "Pet Ducesa button missing")).click();
  const after = await poll(async () => {
    const snapshot = await catSnapshot();
    return snapshot.cat?.clip === "purr" && snapshot.bubble?.key === "purr" ? snapshot : null;
  }, 2000, "clicking Ducesa did not trigger purr");
  assert.equal(after.sprite.clip, "purr", "purr clip mismatch");
  assert.ok(after.sprite.backgroundImage.includes("ducesa-purr"), "purr sprite sheet mismatch");
  assert.equal(after.bubble.text, "purrrrr…", "localized purr bubble mismatch");
  assert.equal(after.hearts, 3, "petting must spawn three hearts");
}

async function waitForPurrEnd() {
  await poll(async () => {
    const snapshot = await catSnapshot();
    return snapshot.overlayExists && snapshot.cat
      && snapshot.cat.clip !== "purr" && snapshot.bubble?.key !== "purr";
  }, 6000, "purr reaction did not finish");
}

async function dragCatToPin() {
  let lastError = null;
  for (let attempt = 0; attempt < 3; attempt += 1) {
    const start = await waitForPettable();
    const homeAnchor = anchorOf(start);
    await sleep(100);
    const fresh = await catSnapshot();
    const startX = Math.round(fresh.petButton.rect.left + fresh.petButton.rect.width / 2);
    const startY = Math.round(fresh.petButton.rect.top + fresh.petButton.rect.height / 2);
    const endX = Math.round(startX - Math.min(160, Math.max(0, startX - 20)));
    const endY = Math.round(startY - Math.min(180, Math.max(0, startY - 20)));
    try {
      await driver.actions({ async: true })
        .move({ x: startX, y: startY })
        .press()
        .move({ x: endX, y: endY, duration: 300 })
        .release()
        .perform();
      const pinned = await poll(async () => {
        const snapshot = await catSnapshot();
        return snapshot.cat?.pettable && snapshot.storedPosition ? snapshot : null;
      }, 4000, "dragging did not pin Ducesa");
      const stored = JSON.parse(pinned.storedPosition);
      const anchor = anchorOf(pinned);
      assert.ok(Math.abs(stored.x - anchor.x) <= 2 && Math.abs(stored.y - anchor.y) <= 2,
        "stored spot must match the dragged anchor");
      assert.ok(Math.hypot(anchor.x - homeAnchor.x, anchor.y - homeAnchor.y) > 100,
        "dragging must move Ducesa from home");
      return pinned;
    } catch (error) {
      lastError = error;
      await sleep(250);
    }
  }
  throw lastError ?? new Error("dragging Ducesa did not pin her");
}

async function waitForHop(start, predicate, timeout, message) {
  let sawHop = false;
  let sawHopSheet = false;
  const result = await poll(async () => {
    const snapshot = await catSnapshot();
    if (snapshot.cat?.clip === "hop") {
      sawHop = true;
      if (snapshot.sprite?.backgroundImage.includes("ducesa-hop")) sawHopSheet = true;
    }
    return predicate(snapshot) ? snapshot : null;
  }, timeout, message, 30);
  assert.equal(sawHop, true, `${message}: hop clip was never observed`);
  assert.equal(sawHopSheet, true, `${message}: side-view hop sheet was never observed`);
  return result;
}

async function main() {
  for (const candidate of [vitePort, ...Array.from({ length: 16 }, (_, index) => basePort + index)]) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }

  stage = "build";
  await buildTauriBinary(path.join(ui, "src-tauri", "Cargo.toml"));
  vite = start(process.execPath,
    [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1",
      "--port", String(vitePort), "--strictPort"],
    { cwd: ui, detached: true });
  await ready(viteUrl, vite);

  const library = path.join(scratch, "library");
  writeBook(library);

  stage = "default-and-pin";
  driver = await bootSession(library);
  let snapshot = await waitForOverlay();
  assertHome(snapshot, "default launch");
  assert.equal(snapshot.overlayPointerEvents, "none", "overlay must ignore pointer events");
  assert.equal(snapshot.sprite.clip, "idle", "default sprite clip");
  assert.ok(snapshot.sprite.backgroundImage.includes("ducesa-idle"), "default idle sheet");
  assert.equal(snapshot.storedEnabled, null, "default preference is on without a stored override");
  assert.equal(snapshot.storedPosition, null, "default cat has no pinned position");
  const frames = new Set();
  for (let i = 0; i < 8; i += 1) {
    const current = await catSnapshot();
    if (current.sprite) frames.add(current.sprite.frame);
    await sleep(110);
  }
  assert.ok(frames.size >= 2, `default sprite must animate; saw ${JSON.stringify([...frames])}`);

  let settings = await openSettings();
  assert.equal(settings.title, "Settings", "settings dialog title must be localized");
  assert.ok(settings.text.includes("Application preferences."), "settings description must be localized");
  for (const text of ["Ducesa", "Show Ducesa", "Preferred spot", "Reset position"]) {
    assert.ok(settings.text.includes(text), `settings must include ${JSON.stringify(text)}`);
  }
  assert.equal(settings.toggleChecked, true, "Show Ducesa defaults on");
  assert.equal(settings.resetDisabled, true, "Reset position starts disabled");
  await closeSettings();

  await petWithClick();
  await waitForPurrEnd();
  const pinned = await dragCatToPin();
  const pinnedPosition = pinned.storedPosition;
  const pinnedAnchor = anchorOf(pinned);
  await sleep(400);
  await closeDriver();

  stage = "restore-reset-hide";
  driver = await bootSession(library);
  snapshot = await waitForPettable();
  assert.equal(snapshot.storedPosition, pinnedPosition, "pinned position must survive a fresh app process");
  snapshot = await poll(async () => {
    const current = await catSnapshot();
    if (!current.cat?.pettable) return null;
    const anchor = anchorOf(current);
    return Math.abs(anchor.x - pinnedAnchor.x) <= 2 && Math.abs(anchor.y - pinnedAnchor.y) <= 2 ? current : null;
  }, 5000, "pinned position was not restored");
  settings = await openSettings();
  assert.equal(settings.resetDisabled, false, "Reset position must be enabled for a saved spot");
  assert.ok(settings.text.includes("Ducesa is staying where you placed her."), "pinned hint must show");
  await resetFromSettings();
  snapshot = await waitForHome(5000);
  assert.equal(snapshot.storedPosition, null, "Reset position must clear the saved spot");
  assertHome(snapshot, "after reset position");
  await toggleShowDucesa(false);
  await poll(async () => !(await catSnapshot()).overlayExists, 3000, "hiding Ducesa did not remove the overlay");
  assert.equal((await catSnapshot()).storedEnabled, "false", "hidden preference must persist");
  await closeSettings();
  await sleep(400);
  await closeDriver();

  stage = "hidden-persist-and-tab-hop";
  driver = await bootSession(library);
  await sleep(400);
  assert.equal((await catSnapshot()).overlayExists, false, "hidden Ducesa must stay hidden after restart");
  settings = await openSettings();
  assert.equal(settings.toggleChecked, false, "Show Ducesa must remain off after restart");
  await toggleShowDucesa(true);
  snapshot = await waitForOverlay();
  snapshot = await waitForHome(5000);
  assertHome(snapshot, "after re-enabling");
  assert.equal((await catSnapshot()).storedEnabled, "true", "re-enabled preference must persist");
  await closeSettings();

  await switchTab(driver, "Analysis");
  await sleep(150);
  await switchTab(driver, "Books");
  const landed = await waitForHop(
    snapshot,
    (current) => {
      if (!current.cat?.pettable || !current.petButton || !current.cat.rect) return false;
      if (current.cat.clip === "walk" || current.cat.clip === "hop") return false;
      const anchor = anchorOf(current);
      return current.panels.some(panel => panel.active
        && Math.abs(anchor.x - (panel.rect.left + panel.rect.width / 2)) <= 3
        && Math.abs(anchor.y - panel.rect.top) <= 3);
    },
    8000,
    "tab change did not hop onto the active panel",
  );
  assert.equal(landed.cat.pettable, true, "landed cat must be pettable on the calm panel");

  await switchTab(driver, "Analysis");
  const home = await waitForHop(
    snapshot,
    (current) => {
      if (!current.cat?.pettable || !current.cat.rect || !current.statusRect) return false;
      if (current.cat.clip === "walk" || current.cat.clip === "hop") return false;
      const anchor = anchorOf(current);
      const centerX = current.statusRect.left + current.statusRect.width / 2;
      return Math.abs(anchor.x - centerX) <= 3 && Math.abs(anchor.y - current.statusRect.top) <= 3;
    },
    8000,
    "tab change did not hop back home",
  );
  assertHome(home, "after returning from vanished tab panel");
  console.log("TAB HOP ok: real tab change hopped to the active panel and back home with the side-view hop sheet");
  console.log("DEFAULT/PET/SETTINGS ok: localized visible cat, animation, purr bubble/hearts, drag pin persistence, reset and hide/show persistence");
  console.log(`PASS: native Ducesa office-cat acceptance; fixtures retained at ${scratch}`);
  stage = "done";
}

try {
  await main();
} catch (error) {
  console.error(`[STAGE] native Ducesa office-cat acceptance failed during: ${stage}`);
  throw error;
} finally {
  if (driver) { try { await driver.quit(); } catch { /* gone */ } }
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
  if (vite) { try { process.kill(-vite.pid, "SIGTERM"); } catch { /* gone */ } }
}
