#!/usr/bin/env node
// Native local-revision acceptance (local Git without GitHub or any remote).
//
// Exercises real git repositories, the real Tauri command/blocking path and the
// rendered Git/Processing panels:
// A. Uninitialized local folder, disconnected and with no Git identity:
//    Save revision initializes the repository and standard .gitignore, sets a
//    repository-local fallback identity only because identity is missing, commits
//    locally with no remote, reports Clean (not NeedsPush), keeps Get latest
//    disabled with its tooltip, refuses backend sync, and its local revisions stay
//    visible and diffable in Changes. A second revision via ProcessingPanel keeps
//    the same local behavior.
// B. Non-GitHub remote with a stored GitHub token stays local: Save revision
//    commits locally without pushing, preserves an existing configured identity,
//    and still reports Clean with Get latest disabled.
// C. GitHub remote without credentials stays local: Save revision commits locally
//    without contacting/pushing to GitHub and reports Clean (not NeedsPush).
// D. Storing the provider credential moves a GitHub-remote workspace back to remote
//    sync: labels become Save to GitHub / Save to Cloud (Github), Get latest is
//    enabled, and a remote save commits and pushes to the configured origin.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { spawn, spawnSync } from "node:child_process";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";
import { buildTauriBinary } from "./e2e-framework.js";
import { switchTab } from "./e2e-translation-creation.js";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nativeDriver = process.env.WEBKIT_WEBDRIVER_PATH || "/usr/bin/WebKitWebDriver";
assert(existsSync(nativeDriver), `Native local-git E2E requires WebKitWebDriver. Missing: ${nativeDriver}`);

const scratch = mkdtempSync(path.join(os.homedir(), ".cache/opencode/local-git-save-e2e-"));
const tmpDir = path.join(scratch, "tmp");
mkdirSync(tmpDir, { recursive: true });
const gitGlobalConfig = path.join(scratch, "gitconfig");
writeFileSync(gitGlobalConfig, "");
const gitXdg = path.join(scratch, "git-xdg");
mkdirSync(gitXdg, { recursive: true });
const basePort = Number(process.env.LOCAL_GIT_DRIVER_PORT || 9860);
const vitePort = Number(process.env.IRIEBOOK_E2E_VITE_PORT || 1420);
const viteUrl = `http://127.0.0.1:${vitePort}`;

const owned = [];
let vite = null;

function start(binary, args, options = {}) {
  const child = spawn(binary, args, { stdio: "ignore", ...options });
  child.on("error", error => console.error(error));
  owned.push(child);
  return child;
}

async function ready(url, child) {
  for (let i = 0; i < 200; i++) {
    if (child?.exitCode !== null) throw new Error(`process exited: ${child.exitCode}`);
    try {
      if ((await fetch(url)).ok) return;
    } catch { /* starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw new Error(`service did not start: ${url}`);
}

const gitEnv = {
  ...process.env,
  GIT_CONFIG_GLOBAL: gitGlobalConfig,
  GIT_CONFIG_NOSYSTEM: "1",
  GIT_TERMINAL_PROMPT: "0",
  XDG_CONFIG_HOME: gitXdg,
};

function git(args, cwd, extraEnv = {}) {
  const result = spawnSync("git", args, { cwd, encoding: "utf8", env: { ...gitEnv, ...extraEnv } });
  if (result.status !== 0) {
    throw new Error(`git ${args.join(" ")} failed: ${result.stderr || result.stdout}`);
  }
  return result.stdout.trim();
}

const defaultPdfProfile = {
  id: "draft_2_digital",
  label: "Draft2Digital",
  page: { width: "5.5in", height: "8.5in" },
  title_page: { bottom_lines: [] },
  render: {
    enabled: true,
    font_family: "Liberation Serif",
    font_size: "11pt",
    line_spacing: 1.2,
    inner_margin: "2.2cm",
    outer_margin: "1.8cm",
    top_margin: "1.8cm",
    bottom_margin: "1.8cm",
    justified: true,
    pdf_engine: "xelatex",
  },
  copyright: { type: "standard" },
  identifier_display: "simple",
  readonly: true,
};

function writeBook(library, prose = "## Chapter One\n\nOriginal local prose.\n") {
  mkdirSync(path.join(library, "story"), { recursive: true });
  writeFileSync(path.join(library, "story", "story.md"), `# Local Story\n\n${prose}`);
  writeFileSync(path.join(library, "story", "metadata.yaml"),
    "title: Local Story\nauthor: E2E Author\nlanguage: ro\n");
  const profileDir = path.join(library, "story", "profiles", "pdf", "draft_2_digital");
  mkdirSync(profileDir, { recursive: true });
  writeFileSync(path.join(profileDir, "profile.json"),
    JSON.stringify(defaultPdfProfile, null, 2) + "\n");
}

function sessionEnv(sessionName, workspacePath, extraEnv = {}) {
  return {
    ...process.env,
    TMPDIR: tmpDir,
    GIT_CONFIG_GLOBAL: gitGlobalConfig,
    GIT_CONFIG_NOSYSTEM: "1",
    GIT_TERMINAL_PROMPT: "0",
    XDG_CONFIG_HOME: path.join(scratch, `config-${sessionName}`),
    XDG_DATA_HOME: path.join(scratch, `data-${sessionName}`),
    IRIEBOOK_WORKSPACE: workspacePath,
    ...extraEnv,
  };
}

async function bootSession(driverPort, workspacePath, sessionName, extraEnv = {}) {
  const server = start(process.env.TAURI_DRIVER_PATH || "tauri-driver",
    ["--native-driver", nativeDriver, "--port", String(driverPort), "--native-port", String(driverPort + 1)],
    { env: sessionEnv(sessionName, workspacePath, extraEnv) });
  await ready(`http://127.0.0.1:${driverPort}/status`, server);
  const driver = await new Builder().usingServer(`http://127.0.0.1:${driverPort}`)
    .withCapabilities({
      browserName: "wry",
      "tauri:options": { application: path.resolve(ui, "../target/debug/iriebook-tauri-ui") },
    }).build();
  await driver.manage().setTimeouts({ implicit: 0 });
  await driver.wait(async () => (await driver.findElements(By.css("li[data-testid='book-item']"))).length > 0,
    30000, "book row did not load");
  return driver;
}

const button = text => By.xpath(`//button[normalize-space()='${text}']`);
const dialogInput = By.css("input[placeholder='Enter revision description...']");
const statusParagraph = text => By.xpath(`//p[normalize-space()='${text}']`);

async function locate(driver, locator, timeout = 20000, message) {
  return driver.wait(until.elementLocated(locator), timeout, message ?? `Element not found: ${locator}`);
}

async function press(driver, locator, timeout = 15000, message) {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      for (const element of await driver.findElements(locator)) {
        try {
          await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
          if (!(await element.isDisplayed()) || !(await element.isEnabled())) continue;
          await element.click();
          return element;
        } catch (error) {
          if (["StaleElementReferenceError", "ElementNotInteractableError",
            "ElementClickInterceptedError"].includes(error.name)) continue;
          throw error;
        }
      }
    } catch (error) {
      lastError = error;
      if (!["StaleElementReferenceError", "NoSuchElementError"].includes(error.name)) throw error;
    }
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw lastError ?? new Error(message ?? `could not press ${locator}`);
}

async function buttonInfo(driver, text) {
  return driver.executeScript(`
    const want = arguments[0];
    return [...document.querySelectorAll("button")]
      .filter(button => button.offsetParent !== null
        && button.textContent.replace(/\\s+/g, " ").trim() === want)
      .map(button => ({
        text: button.textContent.replace(/\\s+/g, " ").trim(),
        disabled: button.disabled,
        title: button.getAttribute("title"),
      }));
  `, text);
}

async function waitForButton(driver, text, predicate, timeout, description) {
  const deadline = Date.now() + timeout;
  let seen = [];
  while (Date.now() < deadline) {
    seen = await buttonInfo(driver, text);
    if (seen.some(predicate)) return seen.find(predicate);
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw new Error(`${description}; visible buttons ${JSON.stringify(text)} = ${JSON.stringify(seen)}`);
}

async function selectedFolderReady(driver) {
  await driver.wait(async () => (await driver.findElements(By.css("li[data-testid='book-item']"))).length > 0,
    20000, "book list did not render");
}

async function invoke(driver, command, args = {}) {
  const raw = await driver.executeScript(`
    return window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1])
      .then(value => JSON.stringify({ ok: true, value }))
      .catch(error => JSON.stringify({ ok: false, error: String(error) }));
  `, command, args);
  return JSON.parse(raw);
}

async function storeGitHubToken(driver, token) {
  const result = await invoke(driver, "github_store_token", { token });
  assert.ok(result.ok, `github_store_token failed: ${JSON.stringify(result)}`);
}

async function workspaceMode(driver, library) {
  const result = await invoke(driver, "git_get_workspace_mode", { workspacePath: library });
  assert.ok(result.ok, `git_get_workspace_mode failed: ${JSON.stringify(result)}`);
  return result.value;
}

async function syncStatus(driver, library) {
  const result = await invoke(driver, "git_get_status", { workspacePath: library });
  assert.ok(result.ok, `git_get_status failed: ${JSON.stringify(result)}`);
  return typeof result.value === "string" ? result.value : result.value.status;
}

async function openRevision(driver, message) {
  const item = await locate(
    driver,
    By.xpath(`//*[@data-testid='revision-item'][contains(normalize-space(.), '${message}')]`),
    20000,
    `revision item missing: ${message}`,
  );
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", item);
  await new Promise(resolve => setTimeout(resolve, 200));
  await driver.actions({ async: true }).doubleClick(item).perform();
}

async function diffTabTitles(driver) {
  return driver.executeScript(
    "return [...document.querySelectorAll(\"[role='tab'][title]\")].map(tab => tab.getAttribute('title'));");
}

async function waitForDiffTabs(driver, expected, timeout = 30000) {
  const deadline = Date.now() + timeout;
  let seen;
  while (Date.now() < deadline) {
    seen = await diffTabTitles(driver);
    if (JSON.stringify(seen) === JSON.stringify(expected)) return seen;
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw new Error(`diff tabs expected ${JSON.stringify(expected)}, saw ${JSON.stringify(seen)}`);
}

async function activateDiffTab(driver, title) {
  const selector = `[role='tab'][title="${title.replace(/"/g, '\\"')}"]`;
  const tab = await locate(driver, By.css(selector), 15000, `diff tab missing: ${title}`);
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", tab);
  await tab.click();
  await driver.wait(async () => driver.executeScript(`
    return document.querySelector(arguments[0])?.getAttribute("aria-selected") === "true";
  `, selector), 5000, `diff tab did not become active: ${title}`);
}

async function waitForDiffView(driver, title, timeout = 15000) {
  const deadline = Date.now() + timeout;
  let view = null;
  while (Date.now() < deadline) {
    view = await driver.executeScript(`
      const views = [...document.querySelectorAll("[data-testid='diff-view']")]
        .filter(element => element.offsetParent !== null);
      const view = views[0];
      if (!view) return null;
      const collect = selector => [...view.querySelectorAll(selector)]
        .map(element => element.textContent || "").join("\\n");
      return {
        title: (view.querySelector("h3")?.textContent || "").trim(),
        left: collect("[data-testid='diff-left']"),
        right: collect("[data-testid='diff-right']"),
      };
    `);
    if (view && view.title === title) return view;
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw new Error(`visible diff view did not become ${JSON.stringify(title)}; saw ${JSON.stringify(view)}`);
}

async function closeDiffTabs(driver) {
  const deadline = Date.now() + 10000;
  while (Date.now() < deadline) {
    const count = await driver.executeScript(
      "return document.querySelectorAll(\"[role='tab'][title]\").length;");
    if (count === 0) return;
    await driver.executeScript(`
      const tab = document.querySelector("[role='tab'][title]");
      const close = tab?.querySelector("button");
      if (close) close.click();
    `);
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw new Error("diff tabs did not close");
}

async function saveRevision(driver, trigger, confirm, message, expectedStatus) {
  await press(driver, button(trigger), 15000, `${trigger} trigger missing`);
  const input = await locate(driver, dialogInput, 10000, "Commit dialog input missing");
  await input.sendKeys(message);
  const triggerLocator = confirm
    ? By.xpath(`//input[@placeholder='Enter revision description...']/parent::div//button[normalize-space()='${confirm}']`)
    : button(trigger);
  await press(driver, triggerLocator, 10000, `Commit dialog confirmation missing: ${confirm ?? trigger}`);
  if (expectedStatus) {
    await locate(driver, statusParagraph(expectedStatus), 30000, `Save status never appeared: ${expectedStatus}`);
  }
  await driver.wait(async () => (await driver.findElements(dialogInput)).length === 0,
    15000, "Commit dialog did not close after save");
}

async function waitForLocalHeadMessage(driver, library, message) {
  const deadline = Date.now() + 30000;
  let last = "";
  while (Date.now() < deadline) {
    const result = spawnSync("git", ["log", "-1", "--format=%s"], { cwd: library, encoding: "utf8", env: gitEnv });
    last = result.stdout.trim();
    if (result.status === 0 && last === message) return;
    await new Promise(resolve => setTimeout(resolve, 150));
  }
  throw new Error(`local HEAD message expected ${JSON.stringify(message)}, saw ${JSON.stringify(last)}`);
}

let driver = null;
let stage = "init";
try {
  for (const candidate of [vitePort, ...Array.from({ length: 10 }, (_, index) => basePort + index)]) {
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

  // ================= Scenario A: uninitialized local folder =================
  stage = "local-uninitialized";
  const aLibrary = path.join(scratch, "local-a");
  writeBook(aLibrary, "## Chapter One\n\nOriginal local prose.\n");
  assert.ok(!existsSync(path.join(aLibrary, ".git")), "scenario A starts uninitialized");
  driver = await bootSession(basePort, aLibrary, "local-a1");
  await selectedFolderReady(driver);

  await waitForButton(driver, "Save revision", button => !button.disabled, 20000,
    "ProcessingPanel local Save revision was not enabled");
  assert.deepEqual(await buttonInfo(driver, "Save to GitHub"), [],
    "local mode must not show Save to GitHub");
  const processingLatest = await waitForButton(driver, "Get latest from Github",
    button => button.disabled, 20000, "ProcessingPanel Get latest was not disabled in local mode");
  assert.equal(processingLatest.title,
    "Configure a Git remote and connect its account to get latest changes",
    "ProcessingPanel local Get latest must explain why it is unavailable");
  assert.equal(await workspaceMode(driver, aLibrary), "LocalRevision",
    "uninitialized folder must be local revision mode");
  assert.equal(await syncStatus(driver, aLibrary), "Uninitialized",
    "uninitialized folder must report Uninitialized before the first save");

  await switchTab(driver, "Changes");
  await locate(driver, By.xpath("//*[normalize-space()='Not connected to GitHub']"), 15000,
    "disconnected GitHub banner missing");
  await waitForButton(driver, "Connect GitHub", button => !button.disabled, 10000,
    "Connect GitHub button missing");
  await waitForButton(driver, "Save revision", button => !button.disabled, 15000,
    "local Save revision missing in GitSyncPanel");
  await waitForButton(driver, "Clone Repository", button => !button.disabled, 10000,
    "Clone Repository button missing before initialization");
  assert.deepEqual(await buttonInfo(driver, "Get latest from Github"), [],
    "uninitialized folder shows Clone Repository rather than Get latest");

  await saveRevision(driver, "Save revision", "Save revision", "Local revision one",
    "Revision saved successfully");
  await waitForLocalHeadMessage(driver, aLibrary, "Local revision one");
  assert.ok(existsSync(path.join(aLibrary, ".git")), "first local save must initialize a repository");
  assert.ok(existsSync(path.join(aLibrary, ".gitignore")), "first local save must create .gitignore");
  const aGitignore = readFileSync(path.join(aLibrary, ".gitignore"), "utf8");
  assert.ok(aGitignore.split(/\r?\n/).includes("irie/"), "local .gitignore must ignore irie/");
  assert.ok(aGitignore.split(/\r?\n/).includes("yard/"), "local .gitignore must ignore yard/");
  assert.equal(git(["status", "--porcelain"], aLibrary), "", "local save must leave a clean tree");
  assert.equal(git(["remote"], aLibrary), "", "local save must not add a remote");
  assert.equal(git(["config", "--local", "--get", "user.name"], aLibrary), "IrieBook",
    "missing identity must receive the repository-local fallback name");
  assert.equal(git(["config", "--local", "--get", "user.email"], aLibrary), "iriebook@local",
    "missing identity must receive the repository-local fallback email");
  assert.equal(readFileSync(gitGlobalConfig, "utf8"), "",
    "identity fallback must never write the global Git config");
  assert.ok(git(["ls-files"], aLibrary).split(/\r?\n/).includes(".gitignore"),
    "the generated .gitignore must be committed");
  assert.equal(await workspaceMode(driver, aLibrary), "LocalRevision",
    "local folder must remain local revision mode after saving");
  assert.equal(await syncStatus(driver, aLibrary), "Clean",
    "local commit without a remote must report Clean rather than NeedsPush");

  const latestAfterSave = await waitForButton(driver, "Get latest from Github",
    button => button.disabled, 20000, "Get latest was not disabled after local initialization");
  assert.equal(latestAfterSave.title,
    "Configure a Git remote and connect its account to get latest changes",
    "initialized local Get latest must show its unavailable tooltip");
  await waitForButton(driver, "Reset Local", button => !button.disabled, 10000,
    "Reset Local missing after local initialization");
  assert.deepEqual(await buttonInfo(driver, "Save to GitHub"), [],
    "local save must keep the Save revision label");
  await locate(driver, By.xpath("//*[@data-testid='revision-item'][contains(normalize-space(.), 'Local revision one')]"),
    20000, "local revision did not appear in Changes history");

  const directSync = await invoke(driver, "git_sync", { workspacePath: aLibrary });
  assert.ok(!directSync.ok && directSync.error.includes("Get latest is unavailable"),
    `backend git_sync must refuse local mode: ${JSON.stringify(directSync)}`);
  const editorialLatest = await invoke(driver, "editorial_get_latest", {
    request: { workspace_path: aLibrary, editors: [] },
  });
  assert.ok(editorialLatest.ok && editorialLatest.value.error?.includes("Get latest is unavailable"),
    `editorial Get latest must refuse local mode: ${JSON.stringify(editorialLatest)}`);
  console.log("LOCAL ROOT ok: first Save revision initialized repo/.gitignore/fallback identity, committed without a remote, reported Clean and refused sync");

  // A second revision via ProcessingPanel keeps local labels and durability.
  writeFileSync(path.join(aLibrary, "story", "story.md"),
    "# Local Story\n\n## Chapter One\n\nOriginal local prose.\n\nLocal second line.\n");
  await switchTab(driver, "Books");
  await waitForButton(driver, "Save revision", button => !button.disabled, 15000,
    "ProcessingPanel Save revision missing for second local revision");
  const processingLatestAgain = await waitForButton(driver, "Get latest from Github",
    button => button.disabled, 15000, "ProcessingPanel Get latest must remain disabled");
  assert.equal(processingLatestAgain.title,
    "Configure a Git remote and connect its account to get latest changes");
  await saveRevision(driver, "Save revision", "Save revision", "Local revision two", null);
  await waitForLocalHeadMessage(driver, aLibrary, "Local revision two");
  assert.equal(git(["status", "--porcelain"], aLibrary), "", "second local save must keep a clean tree");
  assert.equal(git(["remote"], aLibrary), "", "second local save must not add a remote");
  assert.equal(await syncStatus(driver, aLibrary), "Clean",
    "second local commit must remain Clean");
  assert.equal(git(["rev-list", "--count", "HEAD"], aLibrary), "2",
    "local repository must contain both local revisions");

  await switchTab(driver, "Changes");
  await locate(driver, By.xpath("//*[@data-testid='revision-item'][contains(normalize-space(.), 'Local revision two')]"),
    20000, "second local revision did not appear in Changes history");
  await openRevision(driver, "Local revision two");
  await waitForDiffTabs(driver, ["story.md"]);
  await activateDiffTab(driver, "story.md");
  const localDiff = await waitForDiffView(driver, "story.md");
  assert.ok(localDiff.right.includes("Local second line."),
    "local revision diff must show the second revision content");
  assert.ok(!localDiff.left.includes("Local second line."),
    "local revision diff left side must not contain the new line");
  await closeDiffTabs(driver);
  console.log("LOCAL REVISIONS ok: second Save revision committed locally and local history/diff stayed viewable without GitHub");

  await driver.quit();
  driver = null;

  // ================= Scenario B: non-GitHub remote stays local ==============
  stage = "local-non-github-remote";
  const bLibrary = path.join(scratch, "local-b");
  const bBare = path.join(scratch, "local-b-remote.git");
  writeBook(bLibrary, "## Chapter One\n\nNon-GitHub baseline.\n");
  git(["init", "--bare", "-b", "main", bBare], scratch);
  git(["init", "-b", "main"], bLibrary);
  git(["config", "user.name", "Existing Author"], bLibrary);
  git(["config", "user.email", "existing@example.test"], bLibrary);
  git(["add", "-A"], bLibrary);
  git(["commit", "-m", "Initial local baseline"], bLibrary);
  git(["remote", "add", "origin", `file://${bBare}`], bLibrary);
  git(["push", "-q", "-u", "origin", "main"], bLibrary);
  const bInitialHead = git(["rev-parse", "HEAD"], bLibrary);
  assert.equal(git(["--git-dir", bBare, "rev-parse", "main"], scratch), bInitialHead,
    "non-GitHub fixture must push its baseline");

  driver = await bootSession(basePort + 2, bLibrary, "local-b1");
  await selectedFolderReady(driver);
  await storeGitHubToken(driver, "e2e-local-token");
  await switchTab(driver, "Changes");
  await waitForButton(driver, "Disconnect", () => true, 15000,
    "stored GitHub token must show the connected GitHub control");
  await waitForButton(driver, "Save revision", button => !button.disabled, 15000,
    "non-GitHub remote must keep the local Save revision label");
  const bLatest = await waitForButton(driver, "Get latest from Github",
    button => button.disabled, 15000, "non-GitHub remote must keep Get latest disabled");
  assert.equal(bLatest.title, "Configure a Git remote and connect its account to get latest changes");
  assert.deepEqual(await buttonInfo(driver, "Save to GitHub"), [],
    "non-GitHub remote must not show Save to GitHub even with a provider token");
  const bAuth = await invoke(driver, "github_check_auth");
  assert.ok(bAuth.ok && bAuth.value === true, "provider token must be stored for scenario B");
  assert.equal(await workspaceMode(driver, bLibrary), "LocalRevision",
    "non-GitHub remote must stay local with the GitHub provider");
  assert.equal(await syncStatus(driver, bLibrary), "Clean", "baseline repository must start Clean");

  writeFileSync(path.join(bLibrary, "story", "story.md"),
    "# Local Story\n\n## Chapter One\n\nNon-GitHub baseline.\n\nNon-github local edit.\n");
  await saveRevision(driver, "Save revision", "Save revision", "Local revision non-github",
    "Revision saved successfully");
  await waitForLocalHeadMessage(driver, bLibrary, "Local revision non-github");
  assert.equal(git(["status", "--porcelain"], bLibrary), "", "non-GitHub local save must leave a clean tree");
  assert.notEqual(git(["rev-parse", "HEAD"], bLibrary), bInitialHead,
    "non-GitHub local save must advance local history");
  assert.equal(git(["--git-dir", bBare, "rev-parse", "main"], scratch), bInitialHead,
    "non-GitHub local save must not push to the configured remote");
  assert.equal(git(["rev-parse", "refs/remotes/origin/main"], bLibrary), bInitialHead,
    "non-GitHub local save must not fetch or advance remote-tracking state");
  assert.equal(git(["config", "--local", "--get", "user.name"], bLibrary), "Existing Author",
    "configured local identity name must be preserved");
  assert.equal(git(["config", "--local", "--get", "user.email"], bLibrary), "existing@example.test",
    "configured local identity email must be preserved");
  assert.equal(await workspaceMode(driver, bLibrary), "LocalRevision",
    "non-GitHub remote must remain local after saving");
  assert.equal(await syncStatus(driver, bLibrary), "Clean",
    "local commit ahead of a non-GitHub remote must report Clean rather than NeedsPush");
  assert.deepEqual(await buttonInfo(driver, "Save to GitHub"), [],
    "Save revision label must remain local after saving");
  const bLatestAfter = await waitForButton(driver, "Get latest from Github",
    button => button.disabled, 10000, "Get latest must remain disabled after local save");
  assert.equal(bLatestAfter.title, "Configure a Git remote and connect its account to get latest changes");
  console.log("NON-GITHUB ok: provider token plus a non-GitHub remote kept local labels, identity, Clean status and unpushed commits");

  await driver.quit();
  driver = null;

  // ================= Scenario C/D: GitHub remote mode transition ============
  stage = "github-mode-transition";
  const dLibrary = path.join(scratch, "local-d");
  const dBare = path.join(scratch, "local-d-remote.git");
  const dRemoteUrl = "https://github.com/e2e/local-git-save.git";
  writeBook(dLibrary, "## Chapter One\n\nGitHub baseline.\n");
  git(["init", "--bare", "-b", "main", dBare], scratch);
  git(["init", "-b", "main"], dLibrary);
  git(["config", "user.name", "Remote Author"], dLibrary);
  git(["config", "user.email", "remote@example.test"], dLibrary);
  git(["add", "-A"], dLibrary);
  git(["commit", "-m", "Initial remote baseline"], dLibrary);
  git(["remote", "add", "origin", dRemoteUrl], dLibrary);
  const dBareUrl = `file://${dBare}`;
  // URL rewriting lives only in the launched process environment: git CLI
  // fetches/pushes use it, while gix remote inspection used by core policy
  // still reads the configured GitHub URL and authenticates the remote mode.
  const dRewrite = [
    `'url.${dBareUrl}.insteadOf'='${dRemoteUrl}'`,
    `'url.${dBareUrl}.insteadOf'='https://e2e-local-token@github.com/e2e/local-git-save.git'`,
  ].join(" ");
  const dSessionEnv = { GIT_CONFIG_PARAMETERS: dRewrite };
  git(["push", "-q", "-u", "origin", "main"], dLibrary, dSessionEnv);
  const dInitialHead = git(["rev-parse", "HEAD"], dLibrary);
  assert.equal(git(["--git-dir", dBare, "rev-parse", "main"], scratch), dInitialHead,
    "GitHub fixture must push its baseline through the URL rewrite");
  assert.equal(git(["rev-parse", "refs/remotes/origin/main"], dLibrary), dInitialHead,
    "GitHub fixture baseline must have remote-tracking state");

  driver = await bootSession(basePort + 4, dLibrary, "local-d1", dSessionEnv);
  await selectedFolderReady(driver);
  await waitForButton(driver, "Save revision", button => !button.disabled, 15000,
    "GitHub remote without credentials must start in local ProcessingPanel labels");
  const dLocallyDisabled = await waitForButton(driver, "Get latest from Github",
    button => button.disabled, 15000, "GitHub remote without credentials must disable Get latest");
  assert.equal(dLocallyDisabled.title,
    "Configure a Git remote and connect its account to get latest changes");
  assert.equal(await workspaceMode(driver, dLibrary), "LocalRevision",
    "GitHub remote without credentials must be local revision mode");

  writeFileSync(path.join(dLibrary, "story", "story.md"),
    "# Local Story\n\n## Chapter One\n\nGitHub baseline.\n\nLocal change before credentials.\n");
  await saveRevision(driver, "Save revision", "Save revision", "Local revision before credentials", null);
  await waitForLocalHeadMessage(driver, dLibrary, "Local revision before credentials");
  assert.equal(git(["status", "--porcelain"], dLibrary), "",
    "local save without credentials must leave a clean tree");
  assert.equal(git(["--git-dir", dBare, "rev-parse", "main"], scratch), dInitialHead,
    "local save without credentials must not push to the GitHub remote");
  assert.equal(git(["rev-parse", "refs/remotes/origin/main"], dLibrary), dInitialHead,
    "local save without credentials must not fetch from the GitHub remote");
  assert.equal(await workspaceMode(driver, dLibrary), "LocalRevision",
    "GitHub remote without credentials must stay local after saving");
  assert.equal(await syncStatus(driver, dLibrary), "Clean",
    "local save on a credential-less GitHub remote must report Clean rather than NeedsPush");
  console.log("LOCAL CREDENTIAL-LESS ok: GitHub remote without credentials saved locally without network contact and reported Clean");

  await storeGitHubToken(driver, "e2e-local-token");
  await switchTab(driver, "Changes");
  await waitForButton(driver, "Save to GitHub", button => !button.disabled, 20000,
    "stored token plus GitHub remote must show Save to GitHub");
  await waitForButton(driver, "Get latest from Github", button => !button.disabled, 20000,
    "stored token plus GitHub remote must enable Get latest");
  assert.deepEqual(await buttonInfo(driver, "Save revision"), [],
    "remote mode must not show the local Save revision label");
  assert.equal(await workspaceMode(driver, dLibrary), "RemoteSync",
    "stored token plus GitHub remote must switch to remote sync mode");

  writeFileSync(path.join(dLibrary, "story", "story.md"),
    "# Local Story\n\n## Chapter One\n\nGitHub baseline.\n\nLocal change before credentials.\n\nRemote change with credentials.\n");
  await saveRevision(driver, "Save to GitHub", "Save to Cloud (Github)", "Remote revision pushed",
    "Committed and pushed successfully");
  await waitForLocalHeadMessage(driver, dLibrary, "Remote revision pushed");
  assert.equal(git(["status", "--porcelain"], dLibrary), "", "remote save must leave a clean tree");
  const dLocalHead = git(["rev-parse", "HEAD"], dLibrary);
  assert.equal(git(["--git-dir", dBare, "rev-parse", "main"], scratch), dLocalHead,
    "remote save must push to the configured origin");
  assert.equal(git(["rev-parse", "refs/remotes/origin/main"], dLibrary), dLocalHead,
    "remote save must update remote-tracking state");
  assert.equal(git(["config", "--local", "--get", "user.name"], dLibrary), "Remote Author",
    "remote save must preserve the configured identity name");
  assert.equal(git(["config", "--local", "--get", "user.email"], dLibrary), "remote@example.test",
    "remote save must preserve the configured identity email");
  assert.equal(await workspaceMode(driver, dLibrary), "RemoteSync",
    "remote save must stay in remote sync mode");
  assert.equal(await syncStatus(driver, dLibrary), "Clean",
    "remote save must leave sync status Clean");
  await waitForButton(driver, "Save to GitHub", button => !button.disabled, 10000,
    "remote labels must remain after saving");
  await waitForButton(driver, "Get latest from Github", button => !button.disabled, 10000,
    "Get latest must remain enabled after remote save");

  await switchTab(driver, "Books");
  await waitForButton(driver, "Save to GitHub", button => !button.disabled, 15000,
    "ProcessingPanel must show remote Save to GitHub after credentials");
  await waitForButton(driver, "Get latest from Github", button => !button.disabled, 15000,
    "ProcessingPanel must enable remote Get latest after credentials");
  assert.deepEqual(await buttonInfo(driver, "Save revision"), [],
    "ProcessingPanel must not show local labels in remote mode");
  console.log("REMOTE MODE ok: stored credentials restored Save to GitHub labels, enabled Get latest and pushed the revision");

  console.log(`PASS: native local git revision acceptance; fixtures retained at ${scratch}`);
  stage = "done";
} catch (error) {
  console.error(`[STAGE] native local git revision acceptance failed during: ${stage}`);
  throw error;
} finally {
  if (driver) { try { await driver.quit(); } catch { /* gone */ } }
  for (const child of owned.reverse()) { try { child.kill("SIGTERM"); } catch { /* gone */ } }
  if (vite) { try { process.kill(-vite.pid, "SIGTERM"); } catch { /* gone */ } }
}
