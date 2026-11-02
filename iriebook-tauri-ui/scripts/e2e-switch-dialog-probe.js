#!/usr/bin/env node
// Probe: can the test environment drive the REAL rfd folder dialog for
// settled library switching? The session is Wayland-native, so the app is
// launched on XWayland (WINIT_UNIX_BACKEND=x11, test-env-only) where the
// chooser window is discoverable. Fires the app's own Ctrl+O shortcut,
// drives the chooser by window id (Ctrl+L + path + Return) WITHOUT issuing
// any WebDriver call while the modal is open (the modal dead-ends the
// webview endpoint), waits for the dialog to close via xdotool, then
// asserts the app actually switched catalogs.
import assert from "node:assert/strict";
import { execSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";

setTimeout(() => { console.error("PROBE HARD TIMEOUT"); process.exit(2); }, 150000).unref();

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = "/usr/bin/WebKitWebDriver";
const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/translation-switch-probe-"));
const makeRoot = (name, chapterA, chapterB) => {
  const book = path.join(scratch, name, "original");
  mkdirSync(book, { recursive: true });
  writeFileSync(path.join(book, "novel.md"), `## ${chapterA}\nAlpha text.\n\n## ${chapterB}\nBeta text.\n`);
  writeFileSync(path.join(book, "metadata.yaml"), `title: ${name} title\nauthor: T\nlanguage: ro\n`);
  return path.join(scratch, name);
};
const rootA = makeRoot("root-a", "Chapter One", "Chapter Two");
const rootB = makeRoot("root-b", "Chapter Alpha", "Chapter Beta");
const owned = [];
const env = { ...process.env, GDK_BACKEND: "x11", TMPDIR: scratch,
  XDG_CONFIG_HOME: path.join(scratch, "cfg"), XDG_DATA_HOME: path.join(scratch, "data") };
let driver;
const sh = cmd => { try { return execSync(cmd, { encoding: "utf8" }).trim(); } catch (e) { return `ERR:${String(e.message).slice(0, 80)}`; } };
const dialogWindows = () => sh(`xdotool search --onlyvisible getwindowname %@ 2>/dev/null | awk '/^[0-9]+$/{id=$1; next} tolower($0) !~ /irie book/{print id}'`).split("\n").filter(Boolean);
const quitWithTimeout = async (driver, ms) => await Promise.race([
  driver.quit().then(() => "quit ok").catch(e => `quit err ${String(e.message).slice(0, 60)}`),
  new Promise(r => setTimeout(() => r("quit TIMEOUT"), ms)),
]);

try {
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  const vite = spawn(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { stdio: "ignore", cwd: ui });
  owned.push(vite);
  for (let i = 0; i < 100; i++) { try { if ((await fetch("http://127.0.0.1:1420")).ok) break; } catch {} await new Promise(r => setTimeout(r, 100)); }
  const drv = spawn("tauri-driver", ["--native-driver", nativeDriver, "--port", "9713", "--native-port", "9714"], { stdio: "ignore", env: { ...env, IRIEBOOK_WORKSPACE: rootA } });
  owned.push(drv);
  for (let i = 0; i < 100; i++) { try { if ((await fetch("http://127.0.0.1:9713/status")).ok) break; } catch {} await new Promise(r => setTimeout(r, 100)); }
  driver = await new Builder().usingServer("http://127.0.0.1:9713")
    .withCapabilities({ browserName: "wry", "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
  const locate = (loc, t = 10000, m) => driver.wait(until.elementLocated(loc), t, m ?? "not found: " + loc);
  await driver.wait(async () => (await driver.findElements(By.css("li[data-testid='book-item']"))).length === 1, 20000, "initial list");
  const bookPathA = await (await locate(By.css("li[data-book-path]"))).getAttribute("data-book-path");
  assert.ok(bookPathA.startsWith(rootA), "expected rootA book");
  console.log("rootA list ok:", bookPathA);

  await (await locate(By.css("li[data-book-path]"))).click();
  await Promise.race([
    driver.actions().keyDown("\uE009").sendKeys("o").keyUp("\uE009").perform(),
    new Promise(r => setTimeout(() => r("shortcut raced on (modal may hold the endpoint)"), 3000)),
  ]);
  // Modal is (possibly) up: from here on, no WebDriver calls until it closes.
  let dialogId = "";
  for (let i = 0; i < 20 && !dialogId; i++) {
    await new Promise(r => setTimeout(r, 300));
    dialogId = dialogWindows()[0] ?? "";
  }
  console.log("dialog windows:", dialogWindows().length ? dialogWindows() : "(none)");
  assert.ok(dialogId, "no chooser window appeared after Ctrl+O");
  sh(`xdotool windowactivate ${dialogId}`);
  sh(`xdotool windowfocus ${dialogId}`);
  await new Promise(r => setTimeout(r, 400));
  sh(`xdotool key --window ${dialogId} --clearmodifiers ctrl+l`);
  await new Promise(r => setTimeout(r, 400));
  sh(`xdotool type --window ${dialogId} --delay 25 ${JSON.stringify(rootB)}`);
  await new Promise(r => setTimeout(r, 300));
  sh(`xdotool key --window ${dialogId} --clearmodifiers Return`);
  // Wait for the chooser to close; re-confirm with Return if still up.
  for (let i = 0; i < 25 && dialogWindows().length; i++) {
    await new Promise(r => setTimeout(r, 400));
    if (i === 8) { console.log("chooser still up, second Return"); sh(`xdotool key --window ${dialogId} --clearmodifiers Return`); }
    if (i === 16) { console.log("chooser still up, third Return"); sh(`xdotool key --window ${dialogId} --clearmodifiers Return`); }
  }
  assert.ok(!dialogWindows().length, "chooser window never closed");
  console.log("chooser closed; polling UI for the switched catalog");
  let switched = false;
  for (let i = 0; i < 40 && !switched; i++) {
    await new Promise(r => setTimeout(r, 300));
    try {
      for (const p of await driver.findElements(By.css("li[data-book-path]"))) {
        if ((await p.getAttribute("data-book-path")).startsWith(rootB)) switched = true;
      }
    } catch { /* stale rows during re-render */ }
  }
  const after = await Promise.all((await driver.findElements(By.css("li[data-book-path]"))).map(e => e.getAttribute("data-book-path")));
  console.log("books after:", after);
  assert.ok(switched, "switch to rootB did not land");
  console.log("PROBE PASS: real rfd dialog driven on XWayland; settled switch landed");
} finally {
  if (driver) console.log("quit:", await quitWithTimeout(driver, 12000));
  for (const c of owned.reverse()) { try { c.kill("SIGTERM"); } catch {} }
  sh("pkill -f iriebook-tauri-ui 2>/dev/null; true");
}
