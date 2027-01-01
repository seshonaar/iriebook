// Shared native-E2E flow for creating a translation edition from the Translations tab.
//
// The creation control moved off Books. Every native journey must open Translations first,
// verify the source manuscript is preselected, submit the same form, and only then switch
// back to Books when a later step needs book rows.

import assert from "node:assert/strict";
import { By, until } from "selenium-webdriver";
import { comboboxByLabel } from "./e2e-controls.js";

const tab = label => By.xpath(`//button[@role='tab' and normalize-space()='${label}']`);
const button = label => By.xpath(`//button[normalize-space()='${label}']`);
const workspace = By.css("section[aria-label='Bilingual editorial workspace']");
const activeEdition = comboboxByLabel("Translation edition");


export async function switchTab(driver, label) {
  let lastError;
  for (let attempt = 0; attempt < 3; attempt++) {
    const element = await driver.wait(until.elementLocated(tab(label)), 10_000, `${label} tab did not appear`);
    await driver.executeScript("arguments[0].scrollIntoView({block: 'center'});", element);
    try {
      await element.click();
    } catch (error) {
      if (error.name !== "ElementNotInteractableError" && error.name !== "ElementClickInterceptedError") throw error;
      await driver.executeScript("arguments[0].click();", element);
    }
    try {
      await waitForTab(driver, label);
      return;
    } catch (error) {
      lastError = error;
      await new Promise(resolve => setTimeout(resolve, 250));
    }
  }
  throw lastError;
}

async function waitForTab(driver, label) {
  await driver.wait(async () => driver.executeScript(`
    const tab = [...document.querySelectorAll("[role='tab']")]
      .find(element => element.textContent?.trim() === arguments[0]);
    return tab?.getAttribute("aria-selected") === "true";
  `, label), 10_000, `${label} tab did not become active`);
}

export async function waitForTranslationWorkspace(driver, timeout = 20_000) {
  await driver.wait(async () => driver.executeScript(
    "const sections = document.querySelectorAll(\"section[aria-label='Bilingual editorial workspace']\");"
    + "return [...sections].some(section => !!section.offsetParent);",
  ), timeout, "translation workspace did not open");
  return workspace;
}

async function selectedOption(driver, control) {
  return driver.executeScript(`
    const element = arguments[0];
    if (element.tagName === "SELECT") {
      const option = element.options?.[element.selectedIndex] ?? null;
      return {
        value: element.value ?? "",
        text: option?.textContent?.trim() ?? "",
        index: element.selectedIndex,
      };
    }
    return {
      value: element.value ?? "",
      text: (element.textContent ?? "").replace(/\s+/g, " ").trim(),
      index: null,
    };
  `, control);
}

/**
 * Create an edition through the Translations workspace.
 *
 * @param {WebDriver} driver
 * @param {object} options
 * @param {string} options.name
 * @param {string} [options.folder] accepted for old call sites; production allocates the folder
 * @param {string} [options.target]
 * @param {string} [options.sourceName] expected selected source display text
 * @param {boolean} [options.returnToBooks] explicitly switch back for row-based steps
 * @returns {Promise<{value: string, text: string, index: number|null}>}
 */
export async function createTranslationEdition(driver, {
  name,
  folder: _folder,
  target = "en",
  sourceName,
  returnToBooks = true,
} = {}) {
  await switchTab(driver, "Translations");
  const create = await driver.wait(
    until.elementLocated(button("Create translation edition")),
    10_000,
    "Create translation edition did not appear on Translations",
  );
  await create.click();

  const form = await driver.wait(until.elementLocated(By.css("form")), 10_000, "edition form did not open");
  const sourceSelect = await form.findElement(By.css("select, [role='combobox']"));
  const source = await selectedOption(driver, sourceSelect);
  assert.ok(source.text, "Source manuscript combobox must show a preselected manuscript");
  if (sourceName) {
    assert.match(source.text, new RegExp(sourceName.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")),
      `Source manuscript was not preselected for ${sourceName}: ${source.text}`);
  }

  const nameInput = await form.findElement(By.css("input[id$='-name']"));
  await nameInput.clear();
  await nameInput.sendKeys(name);
  const targetInput = await form.findElement(By.css("input[id$='-target']"));
  await targetInput.clear();
  await targetInput.sendKeys(target);
  await (await form.findElement(button("Create edition"))).click();

  await driver.wait(until.elementLocated(By.css("li[data-sonner-toast][data-type='success']")),
    10_000, "edition creation success toast did not appear");
  await waitForTab(driver, "Translations");
  await driver.wait(async () => {
    const pickers = await driver.findElements(activeEdition);
    if (pickers.length === 0) return false;
    try {
      const text = await driver.executeScript(
        "return (arguments[0].textContent ?? '').replace(/\\s+/g, ' ').trim();", pickers[0]);
      return text !== "" && text !== "Choose an edition"
        && text !== "No translation editions in this library yet.";
    } catch { return false; }
  }, 10_000, "creation did not open the new edition on Translations");
  const active = await driver.executeScript(`
    const picker = document.querySelector("button[role='combobox'][aria-label='Translation edition']");
    return {
      value: picker?.getAttribute("value") ?? "",
      text: (picker?.textContent ?? "").replace(/\s+/g, " ").trim(),
      header: document.querySelector("header")?.innerText ?? "",
    };
  `);
  try {
    await waitForTranslationWorkspace(driver);
  } catch (error) {
    throw new Error(`creation ${name} did not open its translation workspace: ${error.message}`);
  }

  if (returnToBooks) await switchTab(driver, "Books");
  return { ...source, activeValue: active.value, activeText: active.text, activeHeader: active.header };
}
