#!/usr/bin/env node
// Native acceptance for non-blocking translation workspace loading
// (production b165a18 + ab93d16).
//
// Seeds a synthetic source, creates a translation edition through the UI, then boots a
// fresh app session with an LD_PRELOAD test shim that holds the first open of the
// edition's existing chapters.json for several seconds before returning to the real
// libc open. Selecting the edition and opening Translations must paint the polite
// opening status/spinner and keep the webview queryable while the worker is still
// inside that read; when it finishes, the status clears and the real workspace loads.
//
// No production edit or test hook: the shim and fixtures live in the scratch directory.
import assert from "node:assert/strict";
import {
  existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync,
} from "node:fs";
import { spawn, spawnSync } from "node:child_process";
import path from "node:path";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { createTranslationEdition } from "./e2e-translation-creation.js";
import { openTool, waitForTabSelected } from "./e2e-translation-layout.js";

const ui = path.resolve(import.meta.dirname, "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver),
  `Native translation opening E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH. Missing: ${nativeDriver}`);

const scratch = mkdtempSync("/tmp/opencode/translation-opening-e2e-");
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const port = Number(process.env.TRANSLATION_OPENING_PORT || 9841);
const slowMs = Number(process.env.TRANSLATION_OPENING_DELAY_MS || 4500);
const library = path.join(scratch, "library");
const originalDir = path.join(library, "original");
const original = path.join(originalDir, "novel.md");
const metadata = path.join(originalDir, "metadata.yaml");
const SOURCE_TEXT = "The lanterns were still burning when the ferry left the harbour.";
mkdirSync(originalDir, { recursive: true });
writeFileSync(original, `## Chapter One\n\n${SOURCE_TEXT}\n`);
writeFileSync(metadata, "title: Opening title\nauthor: Test Author\nlanguage: ro\n");
const editionBookPath = path.join(originalDir, "translations", "en", "manuscript.md");
const chaptersJson = path.join(path.dirname(editionBookPath), ".iriebook", "translation", "chapters.json");
const trace = path.join(scratch, "slow-open.trace");

const owned = [];
const sessionDrivers = new Map();
let liveDriver;
let vite = null;
let viteOwned = false;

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

async function ensureVite() {
  try {
    const current = await fetch("http://127.0.0.1:1420");
    if (current.ok) return;
  } catch { /* start our own */ }
  vite = start(process.execPath,
    [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"],
    { cwd: ui });
  viteOwned = true;
  await ready("http://127.0.0.1:1420", vite);
}

async function bootSession(driverPort, envExtra) {
  const env = {
    ...process.env,
    TMPDIR: tmpDir,
    IRIEBOOK_WORKSPACE: library,
    ...envExtra,
  };
  const drv = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(driverPort), "--native-port", String(driverPort + 1)],
    { env });
  await ready(`http://127.0.0.1:${driverPort}/status`, drv);
  const driver = await new Builder().usingServer(`http://127.0.0.1:${driverPort}`)
    .withCapabilities({
      browserName: "wry",
      "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") },
    }).build();
  await driver.manage().setTimeouts({ implicit: 0 });
  sessionDrivers.set(driver, { proc: drv, port: driverPort });
  liveDriver = driver;
  await driver.wait(async () =>
    (await driver.findElements(By.css("[data-testid='book-item']"))).length >= 1,
  30000, "book list did not load");
  return driver;
}

async function retire(driver) {
  liveDriver = null;
  try { await driver.quit(); } catch { /* already gone */ }
  const session = sessionDrivers.get(driver);
  if (!session) return;
  sessionDrivers.delete(driver);
  const idx = owned.indexOf(session.proc);
  if (idx >= 0) owned.splice(idx, 1);
  try { session.proc.kill("SIGTERM"); } catch { /* gone */ }
  for (let i = 0; i < 60; i++) {
    try { await fetch(`http://127.0.0.1:${session.port}/status`); } catch { return; }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
}

function buildSlowShim() {
  const source = String.raw`
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <sys/syscall.h>

static int (*real_open)(const char*, int, ...);
static int (*real_open64)(const char*, int, ...);
static int (*real_openat)(int, const char*, int, ...);
static int (*real_openat64)(int, const char*, int, ...);
static int slept = 0;

__attribute__((constructor)) static void init(void) {
    real_open = dlsym(RTLD_NEXT, "open");
    real_open64 = dlsym(RTLD_NEXT, "open64");
    real_openat = dlsym(RTLD_NEXT, "openat");
    real_openat64 = dlsym(RTLD_NEXT, "openat64");
}

static void trace(const char *msg) {
    const char *tracepath = getenv("IRIEBOOK_E2E_SLOW_TRACE");
    const char *label = getenv("IRIEBOOK_E2E_SLOW_LABEL");
    if (!tracepath || !*tracepath) return;
    int fd = syscall(SYS_openat, AT_FDCWD, tracepath, O_WRONLY | O_CREAT | O_APPEND, 0644);
    if (fd < 0) return;
    char buf[256];
    int n = snprintf(buf, sizeof(buf), "%s %s\n", msg, label ? label : "");
    if (n > 0) {
        ssize_t ignored = write(fd, buf, (size_t)n);
        (void)ignored;
    }
    close(fd);
}

static int should_slow(const char *path) {
    const char *suffix = getenv("IRIEBOOK_E2E_SLOW_SUFFIX");
    if (!suffix || !*suffix || !path) return 0;
    size_t plen = strlen(path), slen = strlen(suffix);
    if (plen < slen || strcmp(path + plen - slen, suffix) != 0) return 0;
    if (__sync_lock_test_and_set(&slept, 1)) return 0;
    return 1;
}

static void slow(void) {
    const char *ms = getenv("IRIEBOOK_E2E_SLOW_MS");
    long delay = ms ? atol(ms) : 4500;
    trace("begin");
    struct timespec req = { delay / 1000, (delay % 1000) * 1000000L };
    while (nanosleep(&req, &req) == -1) {}
    trace("end");
}

int open(const char *path, int flags, ...) {
    mode_t mode = 0;
    if (flags & O_CREAT) { va_list ap; va_start(ap, flags); mode = va_arg(ap, mode_t); va_end(ap); }
    if (should_slow(path)) slow();
    return real_open(path, flags, mode);
}
int open64(const char *path, int flags, ...) {
    mode_t mode = 0;
    if (flags & O_CREAT) { va_list ap; va_start(ap, flags); mode = va_arg(ap, mode_t); va_end(ap); }
    if (should_slow(path)) slow();
    return real_open64(path, flags, mode);
}
int openat(int dirfd, const char *path, int flags, ...) {
    mode_t mode = 0;
    if (flags & O_CREAT) { va_list ap; va_start(ap, flags); mode = va_arg(ap, mode_t); va_end(ap); }
    if (should_slow(path)) slow();
    return real_openat(dirfd, path, flags, mode);
}
int openat64(int dirfd, const char *path, int flags, ...) {
    mode_t mode = 0;
    if (flags & O_CREAT) { va_list ap; va_start(ap, flags); mode = va_arg(ap, mode_t); va_end(ap); }
    if (should_slow(path)) slow();
    return real_openat64(dirfd, path, flags, mode);
}
`;
  const sourcePath = path.join(scratch, "slow-open.c");
  const libraryPath = path.join(scratch, "slow-open.so");
  writeFileSync(sourcePath, source);
  const compiled = spawnSync("cc", ["-shared", "-fPIC", "-O2", "-o", libraryPath, sourcePath, "-ldl"],
    { encoding: "utf8" });
  assert.equal(compiled.status, 0,
    `could not compile the LD_PRELOAD test shim with cc: ${compiled.stderr ?? compiled.error}`);
  return libraryPath;
}

let stage = "init";
try {
  for (let candidate = port; candidate < port + 4; candidate++) {
    let busy = false;
    try { await fetch(`http://127.0.0.1:${candidate}/status`); busy = true; } catch { /* free */ }
    try { await fetch(`http://127.0.0.1:${candidate}`); busy = true; } catch { /* free */ }
    assert(!busy, `Test port already in use: ${candidate}`);
  }

  stage = "build";
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  await ensureVite();

  // Phase 1 creates the real edition and initializes its durable workspace.
  stage = "create-edition";
  const creator = await bootSession(port, {
    XDG_CONFIG_HOME: path.join(scratch, "create-config"),
    XDG_DATA_HOME: path.join(scratch, "create-data"),
  });
  await createTranslationEdition(creator, {
    name: "Opening English",
    target: "en",
    returnToBooks: false,
  });
  await creator.wait(async () => existsSync(chaptersJson), 15000,
    "edition creation did not initialize chapters.json");
  await creator.wait(async () => creator.executeScript(`
    return [...document.querySelectorAll(".cm-content[aria-label='Translation Markdown']")]
      .some(element => !!element.offsetParent);
  `), 15000, "created edition workspace did not finish opening");
  await retire(creator);

  // Phase 2 boots fresh UI state with a slow first open of the existing chapters.json.
  stage = "slow-session";
  const shim = buildSlowShim();
  rmSync(trace, { force: true });
  const slowEnv = {
    XDG_CONFIG_HOME: path.join(scratch, "open-config"),
    XDG_DATA_HOME: path.join(scratch, "open-data"),
    LD_PRELOAD: shim,
    IRIEBOOK_E2E_SLOW_SUFFIX: "/.iriebook/translation/chapters.json",
    IRIEBOOK_E2E_SLOW_MS: String(slowMs),
    IRIEBOOK_E2E_SLOW_TRACE: trace,
    IRIEBOOK_E2E_SLOW_LABEL: "editorial-open",
  };
  const driver = await bootSession(port + 2, slowEnv);
  const editionRow = By.xpath(
    `//li[@data-book-path='${editionBookPath}']//div[contains(@class,'font-medium')]`,
  );
  await (await driver.wait(until.elementLocated(editionRow), 15000,
    "created edition book row did not appear")).click();
  await driver.wait(async () => driver.executeScript(`
    return Boolean(document.querySelector("section[aria-label='Bilingual editorial workspace']"));
  `), 10000, "translation editor shell was not mounted for the selected edition");
  assert.equal(existsSync(trace), false,
    "opening the edition before Translations must not have triggered the delayed read");

  stage = "opening-pending";
  const translationsTab = await driver.wait(until.elementLocated(
    By.xpath("//button[@role='tab' and normalize-space()='Translations']"),
  ), 10000, "Translations tab missing");
  const clickedAt = Date.now();
  await translationsTab.click();
  let busy = null;
  const busyDeadline = Date.now() + 3000;
  while (Date.now() < busyDeadline) {
    const snapshot = await driver.executeScript(`
      const status = document.querySelector("[data-testid='editor-opening']");
      const spinner = document.querySelector("[data-testid='editor-opening-spinner']");
      const workspace = [...document.querySelectorAll(".cm-content[aria-label='Source Markdown']")]
        .some(element => !!element.offsetParent);
      return {
        visible: Boolean(status) && status.offsetParent !== null,
        role: status?.getAttribute("role") ?? null,
        live: status?.getAttribute("aria-live") ?? null,
        text: status?.textContent?.trim() ?? null,
        spinnerClass: spinner?.getAttribute("class") ?? null,
        workspaceVisible: workspace,
        activeTab: document.querySelector("[role='tab'][aria-selected='true']")?.textContent?.trim() ?? null,
      };
    `);
    if (snapshot.visible) {
      const queryStarted = Date.now();
      const probe = await driver.executeScript(
        "return { buttons: document.querySelectorAll('button').length, title: document.title };",
      );
      busy = {
        ...snapshot,
        elapsed: Date.now() - clickedAt,
        responsiveMs: Date.now() - queryStarted,
        probe,
        trace: existsSync(trace) ? readFileSync(trace, "utf8") : "",
      };
      break;
    }
    await new Promise(resolve => setTimeout(resolve, 30));
  }
  if (!busy) {
    const cleanupTrace = existsSync(trace) ? readFileSync(trace, "utf8") : "missing";
    const diag = await driver.executeScript(`
      return {
        activeTab: document.querySelector("[role='tab'][aria-selected='true']")?.textContent?.trim() ?? null,
        opening: document.querySelector("[data-testid='editor-opening']")?.textContent?.trim() ?? null,
        alert: document.querySelector("[role='alert']")?.textContent?.trim() ?? null,
        selectedEdition: document.querySelector("button[role='combobox'][aria-label='Translation edition']")?.textContent?.replace(/\s+/g, " ").trim() ?? null,
        workspaces: document.querySelectorAll("section[aria-label='Bilingual editorial workspace']").length,
      };
    `);
    console.error(`[debug] opening diagnostics ${JSON.stringify(diag)} trace=${cleanupTrace}`);
  }
  assert.ok(busy, "opening status did not paint while the delayed read was pending");
  assert.equal(busy.activeTab, "Translations");
  assert.equal(busy.role, "status");
  assert.equal(busy.live, "polite");
  assert.equal(busy.text, "Opening or saving editorial work…");
  assert.match(busy.spinnerClass ?? "", /motion-safe:animate-spin/);
  assert.equal(busy.workspaceVisible, false,
    "workspace editors must not appear while the opening worker is still pending");
  assert.ok(busy.probe.buttons > 0, "webview DOM must remain queryable during the pending open");
  assert.match(busy.trace, /begin editorial-open/,
    "the delayed chapters.json read did not start before the status painted");
  assert.doesNotMatch(busy.trace, /end editorial-open/,
    "the status must paint while the opening worker is still blocked");
  console.log(`BUSY ok: opening status painted in ${busy.elapsed}ms ` +
    `(responsive query ${busy.responsiveMs}ms) while the delayed read was pending`);

  stage = "opening-complete";
  await driver.wait(async () => {
    const state = await driver.executeScript(`
      const status = document.querySelector("[data-testid='editor-opening']");
      const source = [...document.querySelectorAll(".cm-content[aria-label='Source Markdown']")]
        .some(element => !!element.offsetParent);
      const translation = [...document.querySelectorAll(".cm-content[aria-label='Translation Markdown']")]
        .some(element => !!element.offsetParent);
      return !status && source && translation;
    `);
    return state;
  }, 20000, "translation workspace did not open after the delayed read completed");
  const completedElapsed = Date.now() - clickedAt;
  assert.ok(completedElapsed >= 4000,
    `opening completed too early to prove the delayed read was consumed: ${completedElapsed}ms`);
  const traceAfter = readFileSync(trace, "utf8");
  assert.match(traceAfter, /begin editorial-open/);
  assert.match(traceAfter, /end editorial-open/);
  assert.equal(await driver.executeScript(
    "return document.querySelectorAll(\"[data-testid='editor-opening']\").length;",
  ), 0, "opening status must clear after the workspace arrives");

  stage = "workspace-content";
  await driver.wait(async () => {
    for (const element of await driver.findElements(
      By.xpath("//nav//button[contains(normalize-space(), 'Chapter One')]"),
    )) {
      try { if (await element.isDisplayed()) { await element.click(); return true; } }
      catch { /* re-rendered */ }
    }
    return false;
  }, 10000, "manuscript chapter was not selectable after opening");
  await driver.wait(async () => driver.executeScript(`
    const contents = [...document.querySelectorAll(".cm-content[aria-label='Source Markdown']")]
      .filter(element => !!element.offsetParent);
    return contents.some(element => element.textContent.includes(arguments[0]));
  `, SOURCE_TEXT), 10000, "the loaded workspace did not show the chapter source text");
  assert.ok(existsSync(chaptersJson), "chapters.json must survive the delayed open");

  const visibleWorkspaceAlerts = () => driver.executeScript(`
    return [...document.querySelectorAll("section[aria-label='Bilingual editorial workspace'] [role='alert']")]
      .filter(element => element.offsetParent !== null)
      .map(element => ({
        testId: element.getAttribute("data-testid"),
        text: element.textContent?.trim() ?? "",
      }));
  `);
  const assertNoVisibleAlerts = async label => {
    const alerts = await visibleWorkspaceAlerts();
    assert.deepEqual(alerts, [], `visible workspace alert(s) after ${label}: ${JSON.stringify(alerts)}`);
  };

  // The projections read alongside the workspace now share the blocking transport;
  // opening each tool panel exercises those commands without any synthetic delay.
  const visiblePanel = async (testId, timeout = 15000, extraTestId = null) => {
    const deadline = Date.now() + timeout;
    while (Date.now() < deadline) {
      const state = await driver.executeScript(`
        const panel = document.querySelector("[data-testid='" + arguments[0] + "']");
        const extra = arguments[1] ? document.querySelector("[data-testid='" + arguments[1] + "']") : panel;
        return {
          ready: Boolean(panel?.offsetParent && extra?.offsetParent),
          alerts: [...document.querySelectorAll("section[aria-label='Bilingual editorial workspace'] [role='alert']")]
            .filter(element => element.offsetParent !== null)
            .map(element => ({
              testId: element.getAttribute("data-testid"),
              text: element.textContent?.trim() ?? "",
            })),
        };
      `, testId, extraTestId);
      if (state.alerts.length) {
        assert.deepEqual(state.alerts, [], `visible workspace alert(s) while opening ${testId}`);
      }
      if (state.ready) return;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
    assert.fail(`${testId} projection did not settle without an error`);
  };

  await assertNoVisibleAlerts("the delayed workspace open");
  await openTool(driver, "Review & assess");
  await waitForTabSelected(driver, "Review & assess");
  await visiblePanel("assessment-section");
  await assertNoVisibleAlerts("opening Review & assess");
  await openTool(driver, "Instructions");
  await waitForTabSelected(driver, "Instructions");
  await visiblePanel("instructions-panel", 15000, "manual-instructions-book");
  const knowledgeTabs = await driver.executeScript(`
    return [...document.querySelectorAll("[role='tab'], button")]
      .filter(element => element.offsetParent !== null && element.textContent?.trim() === "Knowledge")
      .length;
  `);
  assert.equal(knowledgeTabs, 0, "the retired Knowledge tab must not be visible");
  await assertNoVisibleAlerts("opening Instructions");
  await openTool(driver, "Source freshness");
  await waitForTabSelected(driver, "Source freshness");
  await visiblePanel("source-update-section", 15000, "source-coverage-counts");
  await assertNoVisibleAlerts("opening Source freshness");
  await openTool(driver, "Translate");
  await waitForTabSelected(driver, "Translate");
  await visiblePanel("generation-section");
  await assertNoVisibleAlerts("opening Translate");
  console.log(`PASS: native translation opening stayed responsive for ${completedElapsed}ms ` +
    `(delay ${slowMs}ms); workspace and tool projections loaded at ${path.dirname(editionBookPath)}`);
  stage = "done";
} finally {
  if (stage !== "done") console.error(`[STAGE] translation opening progress failed during: ${stage}`);
  if (liveDriver) {
    const session = sessionDrivers.get(liveDriver);
    try { await liveDriver.quit(); } catch { /* gone */ }
    if (session) {
      sessionDrivers.delete(liveDriver);
      const idx = owned.indexOf(session.proc);
      if (idx >= 0) owned.splice(idx, 1);
      try { session.proc.kill("SIGTERM"); } catch { /* gone */ }
    }
    liveDriver = null;
  }
  for (const child of owned.reverse()) {
    try { child.kill("SIGTERM"); } catch { /* gone */ }
  }
  if (viteOwned && vite) {
    try { spawnSync("pkill", ["-P", String(vite.pid)]); } catch { /* gone */ }
    try { vite.kill("SIGTERM"); } catch { /* gone */ }
  }
}
