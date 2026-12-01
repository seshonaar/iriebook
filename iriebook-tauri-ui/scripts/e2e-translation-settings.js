// Shared translation-settings access for the native E2E scripts.
//
// The workspace header opens a modal dialog; connections and role assignment live on its
// "AI Connection" tab. Scripts used to expand an inline disclosure, so every flow that
// configures a model now goes through these helpers instead.
import { By } from "selenium-webdriver";

export const settingsTrigger = By.css("[aria-label='Translation settings']");
export const connectionsTab = By.xpath("//button[@role='tab' and normalize-space()='AI Connection']");
export const connectionsSection = By.css("[data-testid='connections-section']");
export const settingsClose = By.xpath(
  "//div[.//*[@data-testid='connections-section']]//button[.//span[normalize-space()='Close']]");

/**
 * Open the settings dialog on its AI Connection tab.
 *
 * `press` and `locate` are the calling script's own helpers; they already handle scrolling,
 * toast settlement and visibility waits, so the shared flow behaves like the rest of the test.
 * Idempotent: a dialog that is already showing the connections section is left alone.
 */
export async function openConnections(driver, press, locate) {
  if ((await driver.findElements(connectionsSection)).length > 0) return;
  await press(settingsTrigger, 15000, "translation settings trigger missing");
  await press(connectionsTab, 15000, "AI connection tab missing");
  await locate(connectionsSection, 10000, "connections section missing");
}

/**
 * Close the settings dialog if it is open.
 *
 * The dialog is modal, so a flow that returns to the editor must dismiss it or every later
 * click lands on the overlay instead of the workspace.
 */
export async function closeSettings(driver, press) {
  if ((await driver.findElements(connectionsSection)).length === 0) return;
  await press(settingsClose, 10000, "settings close button missing");
  await driver.wait(async () => (await driver.findElements(connectionsSection)).length === 0,
    10000, "the settings dialog did not close");
}
