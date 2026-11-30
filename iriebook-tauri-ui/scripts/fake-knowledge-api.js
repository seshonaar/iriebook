#!/usr/bin/env node
/**
 * Fake knowledge-revision endpoint for the native M4.12 journey.
 *
 * Local, credential-free, OpenAI-compatible. It exists because the knowledge review needs a model
 * answer in the revision schema (`{"changes":[...]}`) and the shipped deterministic provider
 * echoes the prompt instead. The real adapter, prompt assembly, resolution and approval run
 * unmodified; only the model endpoint is substituted.
 *
 * Scope: test tree only. Mode is set per run through POST /mode so one stub serves both an
 * answering run and a valid no-change run:
 *   add      -> one terminology addition
 *   nochange -> {"changes":[]}
 *
 * Anti-false-positive: it refuses to answer unless the prompt carries the accepted translation
 * marker, so an empty changes list can never stand in for "the prompt never arrived".
 */

import { createServer } from "http";

const PORT = Number(process.env.KNOWLEDGE_STUB_PORT || 9793);
let mode = "add";

const CHANGE = {
  action: "add",
  kind: { category: "terminology", source: "ferryman", preferred: "ferryman" },
  rationale: "The accepted chapter keeps the ferryman's trade in the wording, so keep that term fixed.",
};
/** A second proposal so the journey can reject one item and prove rejects are absent. */
const REJECTED = {
  action: "add",
  kind: { category: "world_fact", text: "The harbour closes at dusk." },
  rationale: "The chapter names the hour, so the setting can be recorded.",
};

function payload() {
  return mode === "nochange" ? { changes: [] } : { changes: [CHANGE, REJECTED] };
}

const server = createServer((request, response) => {
  let body = "";
  request.on("data", chunk => { body += chunk; });
  request.on("end", () => {
    const path = new URL(request.url ?? "/", "http://127.0.0.1").pathname;
    process.stderr.write(`[FAKE-KNOWLEDGE] ${request.method} ${path} mode=${mode}\n`);
    if (request.method === "POST" && path.endsWith("/mode")) {
      try {
        const next = JSON.parse(body).mode;
        if (next === "add" || next === "nochange") mode = next;
      } catch { /* keep current */ }
      response.writeHead(200, { "Content-Type": "application/json" });
      response.end(JSON.stringify({ mode }));
      return;
    }
    if (request.method === "GET" && path.endsWith("/models")) {
      response.writeHead(200, { "Content-Type": "application/json" });
      response.end(JSON.stringify({ data: [{ id: "stub-reviewer", context_length: 8192 }] }));
      return;
    }
    if (request.method === "POST" && path.endsWith("/chat/completions")) {
      let request_ = {};
      try { request_ = JSON.parse(body); } catch { /* fall through to refusal */ }
      const user = (request_.messages ?? [])
        .filter(message => message.role === "user")
        .map(message => String(message.content ?? ""))
        .join("\n");
      if (!user.includes("<<<ACCEPTED") || !user.includes("ferryman")) {
        response.writeHead(500, { "Content-Type": "application/json" });
        response.end(JSON.stringify({ error: { message:
          "The knowledge stub saw no accepted translation; refusing to answer rather than "
          + "returning an empty change set." } }));
        return;
      }
      response.writeHead(200, { "Content-Type": "application/json" });
      response.end(JSON.stringify({
        choices: [{ message: { role: "assistant", content: JSON.stringify(payload()) }, finish_reason: "stop" }],
        usage: { prompt_tokens: 256, completion_tokens: 64 },
      }));
      return;
    }
    response.writeHead(404, { "Content-Type": "application/json" });
    response.end(JSON.stringify({ error: { message: `No stub route for ${request.method} ${path}` } }));
  });
});

server.listen(PORT, "127.0.0.1", () => {
  process.stderr.write(`[FAKE-KNOWLEDGE] listening on http://127.0.0.1:${PORT}/v1\n`);
});

for (const signal of ["SIGTERM", "SIGINT"]) {
  process.on(signal, () => server.close(() => process.exit(0)));
}
