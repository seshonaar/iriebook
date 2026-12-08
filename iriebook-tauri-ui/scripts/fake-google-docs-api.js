#!/usr/bin/env node
/**
 * Fake Google Docs API Server
 *
 * Mocks the Google Drive API v3 endpoints needed for listing and exporting Google Docs.
 * Used in e2e tests to avoid real Google API calls.
 *
 * Endpoints:
 * - GET /drive/v3/files - List documents (requires Bearer token)
 * - GET /drive/v3/files/:id/export - Export document as markdown (requires Bearer token)
 *
 * The default scenario keeps the original fixture used by the Google auth e2e test.
 * A caller can pass `docs` to serve per-document content or an export failure, which
 * lets a build-results journey mix built, blocked, and download-failed books without
 * touching production code.
 */

import { createServer } from "http";

const DEFAULT_PORT = 8788;
// Valid tokens from fake-oauth-server.js
const EXPECTED_ACCESS_TOKEN = "fake_access_token_12345"; // Initial token
const EXPECTED_REFRESHED_TOKEN = "fake_access_token_12345_refreshed"; // Refreshed token

const DEFAULT_DOCS = [
  {
    id: "fake_doc_id_001",
    name: "Sample Google Doc for Testing",
    modifiedTime: "2024-01-25T12:00:00.000Z",
  },
  {
    id: "fake_doc_id_002",
    name: "Another Test Document",
    modifiedTime: "2024-01-24T10:30:00.000Z",
  },
];

const DEFAULT_MARKDOWN_CONTENT = `# Sample Google Doc

This is fake content from a mocked Google Doc.

## Chapter 1

"Hello," she said.

"World," he replied.
`;

function normalizeDocs(docs) {
  if (!docs) {
    return DEFAULT_DOCS.map((doc) => ({
      ...doc,
      content: DEFAULT_MARKDOWN_CONTENT,
      exportStatus: 200,
      exportError: null,
    }));
  }
  return docs.map((doc) => ({
    id: doc.id,
    name: doc.name,
    modifiedTime: doc.modifiedTime || "2024-01-01T00:00:00.000Z",
    content: doc.content ?? DEFAULT_MARKDOWN_CONTENT,
    exportStatus: doc.exportStatus ?? 200,
    exportError: doc.exportError ?? null,
  }));
}

function exportDocumentId(pathname) {
  const match = pathname.match(/^\/drive\/v3\/files\/([^/]+)\/export/);
  return match ? decodeURIComponent(match[1]) : null;
}

function createHandler(docs) {
  return function handleRequest(req, res) {
    const { pathname } = new URL(req.url, `http://localhost:${DEFAULT_PORT}`);

    console.log(`[FAKE-GOOGLE-API] ${req.method} ${pathname}`);

    // Verify Authorization header for all endpoints
    const authHeader = req.headers.authorization;
    if (!authHeader) {
      console.log("[FAKE-GOOGLE-API] Missing Authorization header");
      res.writeHead(401, { "Content-Type": "application/json" });
      res.end(JSON.stringify({ error: { message: "Unauthorized: Missing Authorization header", code: 401 } }));
      return;
    }

    const validTokens = [
      `Bearer ${EXPECTED_ACCESS_TOKEN}`,
      `Bearer ${EXPECTED_REFRESHED_TOKEN}`,
    ];

    if (!validTokens.includes(authHeader)) {
      console.log(`[FAKE-GOOGLE-API] Invalid token: "${authHeader}"`);
      res.writeHead(401, { "Content-Type": "application/json" });
      res.end(JSON.stringify({ error: { message: "Unauthorized: Invalid token", code: 401 } }));
      return;
    }

    // List documents endpoint
    if (pathname === "/drive/v3/files" || pathname.startsWith("/drive/v3/files?")) {
      console.log(`[FAKE-GOOGLE-API] Returning ${docs.length} document(s)`);
      res.writeHead(200, { "Content-Type": "application/json" });
      res.end(JSON.stringify({
        files: docs.map(({ id, name, modifiedTime }) => ({ id, name, modifiedTime })),
      }));
      return;
    }

    // Export document as markdown
    const docId = exportDocumentId(pathname);
    if (docId !== null) {
      const doc = docs.find((candidate) => candidate.id === docId);
      if (!doc) {
        res.writeHead(404, { "Content-Type": "application/json" });
        res.end(JSON.stringify({ error: { message: `Unknown document ${docId}`, code: 404 } }));
        return;
      }
      if (doc.exportStatus !== 200 || doc.exportError) {
        const status = doc.exportStatus === 200 ? 500 : doc.exportStatus;
        const message = doc.exportError || "Simulated export failure";
        console.log(`[FAKE-GOOGLE-API] Export ${docId} failed: ${message}`);
        res.writeHead(status, { "Content-Type": "application/json" });
        res.end(JSON.stringify({ error: { message, code: status } }));
        return;
      }
      console.log(`[FAKE-GOOGLE-API] Returning content for ${docId}`);
      res.writeHead(200, { "Content-Type": "text/plain" });
      res.end(doc.content);
      return;
    }

    res.writeHead(404);
    res.end("Not Found");
  };
}

export function startFakeGoogleDocsApi({ port = DEFAULT_PORT, docs = null } = {}) {
  const scenario = normalizeDocs(docs);
  return new Promise((resolve) => {
    const server = createServer(createHandler(scenario));
    server.listen(port, "127.0.0.1", () => {
      console.log(`[FAKE-GOOGLE-API] Listening on http://127.0.0.1:${port}`);
      resolve(server);
    });
  });
}

export function stopFakeGoogleDocsApi(server) {
  return new Promise((resolve) => {
    if (!server) {
      resolve();
      return;
    }
    server.close(() => {
      console.log("[FAKE-GOOGLE-API] Server stopped");
      resolve();
    });
  });
}

// Allow running standalone for manual testing
if (import.meta.url === `file://${process.argv[1]}`) {
  startFakeGoogleDocsApi().then(() => {
    console.log("[FAKE-GOOGLE-API] Running in standalone mode. Press Ctrl+C to exit.");
  });
}
