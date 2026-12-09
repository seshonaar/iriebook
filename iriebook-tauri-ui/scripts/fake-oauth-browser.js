#!/usr/bin/env node
// Test-only stand-in for a desktop browser during the fake OAuth flow.
//
// The app opens the authorization URL with xdg-open. The fake OAuth server
// answers with an HTML page whose script redirects to the app's loopback
// callback after a short delay. A real browser runs that script; this helper
// reads the same URL and performs the redirect request directly, so the journey
// can keep HOME and the session file isolated without depending on a desktop
// browser being reachable from the temporary home directory.
//
// Usage: node fake-oauth-browser.js <authorization-url>

const authorizationUrl = process.argv[2];
if (!authorizationUrl) {
  console.error("fake-oauth-browser: missing authorization URL");
  process.exit(2);
}

const authorize = await fetch(authorizationUrl);
const page = await authorize.text();
const callback = page.match(/window\.location\.href\s*=\s*"([^"]+)"/);
if (!callback) {
  console.error("fake-oauth-browser: the authorization page had no redirect target");
  process.exit(3);
}

await fetch(callback[1]);
console.log(`[fake-oauth-browser] completed ${callback[1]}`);
