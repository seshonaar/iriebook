// Shared native-E2E helpers for the migrated selection controls.
//
// Standard Select renders a Radix trigger button (`role=combobox`) and portals its
// options (`role=option`) into the document body. The discovery Combobox renders a
// trigger button and a cmdk search input inside a portaled popover. Drivers must
// click the portal options instead of assigning a native <select> value.

import { By, Key } from "selenium-webdriver";

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

export function xpathLiteral(value) {
  if (!value.includes("'")) return `'${value}'`;
  if (!value.includes('"')) return `"${value}"`;
  return `concat(${value.split("'").map((part, index) => `${index ? `"'",` : ""}'${part}'`).join(",")})`;
}

export function comboboxByLabel(label) {
  return By.xpath(`//button[@role='combobox' and @aria-label=${xpathLiteral(label)}]`);
}

export const selectTriggerByLabel = comboboxByLabel;

export function normalizedText(value) {
  return String(value ?? "").replace(/\s+/g, " ").trim();
}

export function optionMatches(text, expected, mode = "exact") {
  const haystack = normalizedText(text);
  if (expected instanceof RegExp) return expected.test(haystack);
  const needle = normalizedText(expected);
  if (mode === "contains") return haystack.includes(needle);
  if (mode === "prefix") return haystack.startsWith(needle);
  return haystack === needle;
}

function isStaleOrMissing(error) {
  return ["StaleElementReferenceError", "NoSuchElementError"].includes(error?.name);
}

async function visibleElements(driver, locator) {
  const result = [];
  let elements = [];
  try {
    elements = await driver.findElements(locator);
  } catch (error) {
    if (isStaleOrMissing(error)) return result;
    throw error;
  }
  for (const element of elements) {
    try {
      if (await element.isDisplayed()) result.push(element);
    } catch (error) {
      if (!isStaleOrMissing(error)) throw error;
    }
  }
  return result;
}

export async function findVisibleTrigger(driver, locator, timeout, message) {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      const visible = await visibleElements(driver, locator);
      if (visible.length > 0) return visible[0];
    } catch (error) {
      lastError = error;
      if (!isStaleOrMissing(error)) throw error;
    }
    await sleep(100);
  }
  throw lastError ?? new Error(message ?? `combobox not visible: ${locator}`);
}

async function clickElement(driver, element, label) {
  await driver.executeScript("arguments[0].scrollIntoView({block:'center'});", element);
  try {
    await element.click();
  } catch (error) {
    if (!["ElementClickInterceptedError", "ElementNotInteractableError"].includes(error.name)) throw error;
    await sleep(150);
    await driver.executeScript("arguments[0].click();", element);
  }
}

async function visibleOptionTexts(driver) {
  const options = [];
  for (const option of await visibleElements(driver, By.css("[role='option']"))) {
    try {
      options.push({ element: option, text: normalizedText(await option.getAttribute("textContent")) });
    } catch (error) {
      if (!isStaleOrMissing(error)) throw error;
    }
  }
  return options;
}

/**
 * Open a Standard Select trigger and choose the option matching `expected`.
 * Returns the chosen option's displayed label.
 */
export async function chooseSelectOption(driver, triggerLocator, expected, message, options = {}) {
  const { mode = "exact", timeout = 10000 } = options;
  const deadline = Date.now() + timeout;
  let lastError;
  let observed = [];
  while (Date.now() < deadline) {
    try {
      const trigger = await findVisibleTrigger(driver, triggerLocator, Math.max(100, deadline - Date.now()), message);
      if (!(await trigger.isEnabled())) {
        throw new Error(`select is disabled: ${message ?? expected}`);
      }
      if ((await trigger.getAttribute("aria-expanded")) !== "true") {
        await clickElement(driver, trigger, message);
      }
      const match = await (async () => {
        while (Date.now() < deadline) {
          observed = await visibleOptionTexts(driver);
          const found = observed.find(option => optionMatches(option.text, expected, mode));
          if (found) return found;
          const visible = await visibleElements(driver, triggerLocator);
          if (visible.length === 0 || (await visible[0].getAttribute("aria-expanded")) !== "true") return null;
          await sleep(100);
        }
        return null;
      })();
      if (!match) {
        // Options may not have loaded yet, or a rerender closed the portal; retry.
        await sleep(100);
        continue;
      }
      await clickElement(driver, match.element, `${message}: option ${match.text}`);
      const commitDeadline = Date.now() + 5000;
      while (Date.now() < commitDeadline) {
        try {
          const visible = await visibleElements(driver, triggerLocator);
          if (visible.length > 0) {
            const expanded = await visible[0].getAttribute("aria-expanded");
            const label = normalizedText(await visible[0].getAttribute("textContent"));
            if (expanded !== "true" && optionMatches(label, match.text, "exact")) return match.text;
          }
        } catch (error) {
          if (!isStaleOrMissing(error)) throw error;
        }
        await sleep(50);
      }
      throw new Error(`${message ?? "select"} did not commit ${match.text}`);
    } catch (error) {
      lastError = error;
      if (/^select is disabled/.test(error.message ?? "")) throw error;
      if (/did not commit/.test(error.message ?? "")) throw error;
      await sleep(150);
    }
  }
  if (observed.length > 0) {
    const available = observed.map(option => option.text).join(" | ");
    throw new Error(`${lastError?.message ?? message ?? "select"} (options: ${available})`);
  }
  throw lastError ?? new Error(message ?? `select option missing: ${expected}`);
}

export function chooseSelectOptionContaining(driver, triggerLocator, expected, message, options = {}) {
  return chooseSelectOption(driver, triggerLocator, expected, message, { ...options, mode: "contains" });
}

export function chooseSelectOptionPrefix(driver, triggerLocator, expected, message, options = {}) {
  return chooseSelectOption(driver, triggerLocator, expected, message, { ...options, mode: "prefix" });
}

export const KIND_LABEL = {
  open_router: "OpenRouter",
  open_code_go: "OpenCode Go",
  open_ai_compatible: "OpenAI-compatible server",
  deterministic: "Offline deterministic (no network)",
};

export async function chooseSourceAssignment(driver, triggerLocator, value, message, options = {}) {
  if (value === "new") {
    return chooseSelectOption(driver, triggerLocator, "Create a new empty chapter", message, options);
  }
  if (value === "") {
    return chooseSelectOption(driver, triggerLocator, "Choose explicitly…", message, options);
  }
  return chooseSelectOptionContaining(driver, triggerLocator, value, message, options);
}

export async function selectedControlLabel(driver, triggerLocator, timeout = 10000) {
  const trigger = await findVisibleTrigger(driver, triggerLocator, timeout, "selection control not visible");
  return normalizedText(await trigger.getAttribute("textContent"));
}

export async function waitForSelectedLabel(driver, triggerLocator, expected, message, timeout = 10000) {
  const deadline = Date.now() + timeout;
  let last = null;
  while (Date.now() < deadline) {
    try {
      last = await selectedControlLabel(driver, triggerLocator, Math.max(100, deadline - Date.now()));
      if (optionMatches(last, expected, "exact")) return last;
    } catch {
      // still settling
    }
    await sleep(100);
  }
  throw new Error(`${message ?? "select"}: expected ${expected}, saw ${JSON.stringify(last)}`);
}

export async function isControlDisabled(driver, triggerLocator, timeout = 10000) {
  const trigger = await findVisibleTrigger(driver, triggerLocator, timeout, "control not visible");
  return !(await trigger.isEnabled());
}

function coverOutputSelection(profile) {
  if (profile === "" || profile === null || profile === undefined) {
    return { expected: "EPUB cover", mode: "exact" };
  }
  if (profile === "draft_2_digital") return { expected: "Draft2Digital", mode: "prefix" };
  if (profile === "bookbite") return { expected: "Bookbite", mode: "prefix" };
  return { expected: profile, mode: "contains" };
}

export async function chooseCoverOutput(driver, profile, timeout = 20000, message) {
  const selection = coverOutputSelection(profile);
  return chooseSelectOption(driver, comboboxByLabel("Cover output"), selection.expected,
    message ?? `cover output selector missing for ${profile || "ebook"}`, { ...selection, timeout });
}

export async function openCombobox(driver, triggerLocator, message, timeout = 10000) {
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      const trigger = await findVisibleTrigger(driver, triggerLocator, Math.max(100, deadline - Date.now()), message);
      if (!(await trigger.isEnabled())) throw new Error(`combobox is disabled: ${message}`);
      if ((await trigger.getAttribute("aria-expanded")) !== "true") {
        await clickElement(driver, trigger, message);
      }
      const inputs = await visibleElements(driver, By.css("input[cmdk-input]"));
      if (inputs.length > 0) return inputs[0];
    } catch (error) {
      lastError = error;
      if (/^combobox is disabled/.test(error.message ?? "")) throw error;
    }
    await sleep(100);
  }
  throw lastError ?? new Error(message ?? "combobox popover did not open");
}

export async function comboboxQueryInput(driver, message) {
  const inputs = await visibleElements(driver, By.css("input[cmdk-input]"));
  if (inputs.length === 0) throw new Error(message ?? "combobox search input missing");
  return inputs[0];
}

export async function setComboboxQuery(driver, query, message) {
  const input = await comboboxQueryInput(driver, message);
  await clickElement(driver, input, message);
  const current = normalizedText(await input.getAttribute("value"));
  if (current) {
    await input.sendKeys(Key.chord(Key.CONTROL, "a"), Key.BACK_SPACE);
  }
  if (query) await input.sendKeys(query);
  await driver.wait(async () => {
    try { return normalizedText(await input.getAttribute("value")) === normalizedText(query); }
    catch { return false; }
  }, 5000, `${message ?? "combobox"}: search input did not take ${JSON.stringify(query)}`);
  return input;
}

export async function comboboxOptionTexts(driver) {
  return (await visibleOptionTexts(driver)).map(option => option.text);
}

export async function comboboxOptionValues(driver) {
  const values = [];
  for (const option of await visibleElements(driver, By.css("[cmdk-item]"))) {
    values.push(await option.getAttribute("data-value"));
  }
  return values;
}

export async function chooseComboboxOption(driver, triggerLocator, optionValue, message, options = {}) {
  const { query, timeout = 10000 } = options;
  const deadline = Date.now() + timeout;
  let lastError;
  while (Date.now() < deadline) {
    try {
      await openCombobox(driver, triggerLocator, message, Math.max(500, deadline - Date.now()));
      if (query !== undefined) await setComboboxQuery(driver, query, message);
      const option = await (async () => {
        const until = Date.now() + Math.max(500, deadline - Date.now());
        while (Date.now() < until) {
          const visible = await visibleElements(driver, By.css("[cmdk-item]"));
          for (const candidate of visible) {
            if ((await candidate.getAttribute("data-value")) === optionValue) return candidate;
          }
          await sleep(100);
        }
        return null;
      })();
      if (!option) throw new Error(`${message ?? "combobox"}: option ${optionValue} not visible`);
      await clickElement(driver, option, `${message}: option ${optionValue}`);
      await driver.wait(async () => {
        try {
          const trigger = await findVisibleTrigger(driver, triggerLocator, 1000, message);
          return (await trigger.getAttribute("aria-expanded")) !== "true";
        } catch { return false; }
      }, 5000, `${message ?? "combobox"} did not close after selecting ${optionValue}`);
      return optionValue;
    } catch (error) {
      lastError = error;
      await driver.actions().sendKeys(Key.ESCAPE).perform().catch(() => {});
      await sleep(150);
    }
  }
  throw lastError ?? new Error(message ?? `combobox option missing: ${optionValue}`);
}
