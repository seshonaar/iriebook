#!/usr/bin/env node
// Native Tauri smoke test. All files/config are isolated; no AI or remote Git calls.
import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native translation E2E requires WebKitWebDriver; set WEBKIT_WEBDRIVER_PATH or install webkit2gtk-driver. Missing: ${nativeDriver}`);
const temp = mkdtempSync("/tmp/opencode/translation-e2e-");
const library = path.join(temp, "library");
const original = path.join(library, "original", "novel.md");
mkdirSync(path.dirname(original), { recursive: true });
writeFileSync(original, "## First chapter\nOriginal prose\n");
writeFileSync(path.join(path.dirname(original), "metadata.yaml"), "title: Original title\nauthor: Test Author\nlanguage: ro\n");
const port = Number(process.env.TRANSLATION_DRIVER_PORT || 9665);
const env = { ...process.env, IRIEBOOK_WORKSPACE: library,
  XDG_CONFIG_HOME: path.join(temp, "config"), XDG_DATA_HOME: path.join(temp, "data") };
let driver;
const owned = [];
function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "inherit", env, ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}
async function ready(url, child) {
  for (let i = 0; i < 100; i++) {
    if (child.exitCode !== null) throw new Error(`Test process exited: ${child.exitCode}`);
    try { if ((await fetch(url)).ok) return; } catch { /* Still starting. */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw new Error(`Test service did not start: ${url}`);
}
try {
  // Never terminate an existing dev server or WebDriver owned by another session.
  for (const url of ["http://127.0.0.1:1420", `http://127.0.0.1:${port}/status`]) {
    let busy = false;
    try { await fetch(url); busy = true; } catch { /* Port is free. */ }
    assert(!busy, `Test port already in use: ${url}`);
  }
  await buildTauriBinary(path.join(ui, "src-tauri/Cargo.toml"));
  const vite = start(process.execPath, [path.join(ui, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", "1420", "--strictPort"], { cwd: ui });
  await ready("http://127.0.0.1:1420", vite);
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver", ["--native-driver", nativeDriver, "--port", String(port), "--native-port", String(port + 1)]);
  await ready(`http://127.0.0.1:${port}/status`, server);
  driver = await new Builder().usingServer(`http://127.0.0.1:${port}`)
    .withCapabilities({ browserName: "wry", "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") } }).build();
  const button = text => By.xpath(`//button[normalize-space()='${text}']`);
  await (await driver.wait(until.elementLocated(button("Create translation edition")), 20000)).click();
  await driver.findElement(By.css("input[id$='-name']")).sendKeys("Literary English");
  await driver.findElement(By.css("input[id$='-folder']")).sendKeys("english");
  await driver.findElement(By.css("input[id$='-target']")).sendKeys("en");
  await driver.findElement(button("Create edition")).click();
  const editionPath = path.join(path.dirname(original), "translations/english/manuscript.md");
  await driver.wait(async () => existsSync(editionPath) && (await driver.findElements(By.css("[data-testid='book-item']"))).length === 2, 15000);
  const choose = async value => {
    await driver.findElement(By.css(`#edition-filter option[value='${value}']`)).click();
  };
  await choose("translations");
  await driver.wait(async () => {
    const rows = await driver.findElements(By.css("[data-testid='book-item']"));
    return rows.length === 1 && await rows[0].getAttribute("data-book-path") === editionPath;
  }, 10000);
  await choose("originals");
  await driver.wait(async () => {
    const rows = await driver.findElements(By.css("[data-testid='book-item']"));
    return rows.length === 1 && await rows[0].getAttribute("data-book-path") === original;
  }, 10000);
  console.log(`PASS: native edition creation and filters; fixtures retained at ${temp}`);
} finally {
  try { if (driver) await driver.quit(); }
  finally { for (const child of owned.reverse()) child.kill("SIGTERM"); }
}
