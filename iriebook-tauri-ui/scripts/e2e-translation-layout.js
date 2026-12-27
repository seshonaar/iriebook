// Shared native helpers for the Manuscript / Chapter tools split.
//
// Manuscript is the default surface and owns both editors. Tools live behind the Chapter tools
// tab. Keep these helpers text-based so the tests follow the user-visible labels.

import { By, until } from "selenium-webdriver";

const tab = label => By.xpath(`//*[self::button or @role='tab'][normalize-space()='${label}']`);

export async function waitForTabSelected(driver, label, timeout = 10_000) {
  await driver.wait(async () => driver.executeScript(`
    return [...document.querySelectorAll("[role='tab'], button")]
      .some(element => element.textContent?.trim() === arguments[0]
        && element.getAttribute("aria-selected") === "true"
        && !!element.offsetParent);
  `, label), timeout, `${label} tab did not become active`);
}

async function clickTab(driver, label, timeout = 10_000) {
  await driver.wait(async () => {
    for (const element of await driver.findElements(tab(label))) {
      try {
        if (!(await element.isDisplayed())) continue;
        await driver.executeScript("arguments[0].scrollIntoView({block: 'center'});", element);
        await element.click();
        return true;
      } catch { /* hidden retained workspace or re-render */ }
    }
    return false;
  }, timeout, `${label} tab did not become clickable`);
  await waitForTabSelected(driver, label, timeout);
}

export async function openManuscript(driver) {
  await clickTab(driver, "Manuscript");
}

export async function openChapterTools(driver) {
  await clickTab(driver, "Chapter tools");
}

/** Open Chapter tools, then one of its subtabs: Translate, Review & assess, Instructions, Source freshness. */
export async function openTool(driver, label) {
  await openChapterTools(driver);
  await clickTab(driver, label);
}

/**
 * Refresh external changes now lives in the chapter actions menu, not on a visible button.
 * `press` is the calling script's own helper so the menu is opened the same way as the rest.
 */
export async function refreshExternalChanges(press) {
  await press(By.css("[data-testid='editor-actions-menu']"), 15000, "chapter actions menu missing");
  await press(By.xpath("//*[@role='menuitem'][normalize-space()='Refresh external changes']"), 15000,
    "refresh external changes menu item missing");
}
