#!/usr/bin/env node
// Local OpenAI-compatible endpoint that advertises a long model list with context windows.
// Test-only fixture; no production behavior is simulated beyond the advertised model catalog.

import { createServer } from "http";

const PORT = Number(process.env.MODEL_DISCOVERY_STUB_PORT || 9805);

const models = [];
for (let index = 0; index < 60; index++) {
  const suffix = String(index).padStart(2, "0");
  models.push({
    id: `lab-${suffix}/model-${suffix}`,
    object: "model",
    owned_by: "discovery-lab",
    context_length: 4096 + index * 1024,
  });
}
models.push(
  { id: "acme/needle-beta", object: "model", owned_by: "acme", context_length: 262144 },
  { id: "acme/needle-omega", object: "model", owned_by: "acme", context_length: 1000000 },
);

const server = createServer((request, response) => {
  const pathname = new URL(request.url ?? "/", "http://127.0.0.1").pathname;
  if (request.method === "GET" && pathname.endsWith("/models")) {
    response.writeHead(200, { "Content-Type": "application/json" });
    response.end(JSON.stringify({ object: "list", data: models }));
    return;
  }
  response.writeHead(404, { "Content-Type": "application/json" });
  response.end(JSON.stringify({ error: { message: `No discovery fixture route for ${request.method} ${pathname}` } }));
});

server.listen(PORT, "127.0.0.1", () => {
  process.stderr.write(`[MODEL-DISCOVERY-FIXTURE] listening on http://127.0.0.1:${PORT}/v1 (${models.length} models)\n`);
});

for (const signal of ["SIGTERM", "SIGINT"]) {
  process.on(signal, () => {
    server.close(() => process.exit(0));
  });
}
