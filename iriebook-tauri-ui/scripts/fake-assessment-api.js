#!/usr/bin/env node
/**
 * Fake assessment endpoint for the native M4.10 journey.
 *
 * A local, credential-free OpenAI-compatible endpoint. It exists because the shipped
 * deterministic provider echoes the user message verbatim, which is not the strict JSON the
 * assessment gate requires: every batch would resolve as Invalid(Malformed), so the report could
 * never carry a finding. This stub answers with findings whose targets are quoted from the
 * fixture's translation text, so the real adapter, prompt assembly, response parsing and the
 * verification gate all run unmodified.
 *
 * Scope: test tree only. No production code, no fallback, no branch in the adapter. The journey
 * states the substitution: provenance in the record reads open_ai_compatible / stub-reviewer.
 *
 * Answer shape is the one the prompt asks for and nothing more: {"findings":[...]}. No verdict,
 * no coverage, no snapshot, no span - those are the engine's facts, and handing them to the model
 * is exactly what the design forbids.
 */

import { createServer } from "http";

const PORT = Number(process.env.ASSESSMENT_STUB_PORT || 9790);

/**
 * The two findings the journey needs. Targets are quoted exactly from the fixture translation
 * (see e2e-assessment-test.js) and every one occurs exactly once in the assessed batch, which is
 * the rule the resolver enforces.
 *
 * - ready: carries a suggestion, so the surface offers preview and apply.
 * - no-suggestion: no suggestion, so the row resolves but cannot be applied.
 *
 * `ambiguous` and `absent` are never returned by this stub: they are the gate's answer to later
 * text edits, and the journey induces them by editing the translation.
 */
const FINDINGS = [
  {
    category: "meaning",
    severity: "major",
    target: "Mara counted the coins twice",
    rationale: "The repetition reads as hesitation in the source; the translation states it as a plain count.",
    suggestion: "Mara counted the coins a second time",
  },
  {
    category: "voice",
    severity: "minor",
    target: "the ferry left the harbour",
    rationale: "The departure is reported flatly; the source keeps the lanterns as the subject of the leaving.",
  },
];

const calls = [];

function answer(body) {
  let request;
  try {
    request = JSON.parse(body);
  } catch {
    return { status: 400, payload: { error: { message: "Request was not JSON" } } };
  }
  const user = (request.messages ?? [])
    .filter(message => message.role === "user")
    .map(message => String(message.content ?? ""))
    .join("\n");
  const present = FINDINGS.filter(finding => user.includes(finding.target));
  if (!present.length) {
    return {
      status: 500,
      payload: {
        error: {
          message: "The assessment stub saw no fixture text; the prompt did not quote the targets "
            + "the journey planted. Refusing to answer rather than returning an empty findings list.",
        },
      },
    };
  }
  return {
    status: 200,
    payload: {
      // Only findings whose target occurs in this batch's text: a batch that does not contain
      // them gets a legitimate empty answer.
      choices: [{
        message: { role: "assistant", content: JSON.stringify({ findings: present }) },
        finish_reason: "stop",
      }],
      usage: { prompt_tokens: 128, completion_tokens: 64 },
    },
  };
}

const server = createServer((request, response) => {
  let body = "";
  request.on("data", chunk => { body += chunk; });
  request.on("end", () => {
    const path = new URL(request.url ?? "/", "http://127.0.0.1").pathname;
    calls.push({ method: request.method, path });
    process.stderr.write(`[FAKE-ASSESSMENT] ${request.method} ${path}\n`);
    if (request.method === "GET" && path.endsWith("/models")) {
      response.writeHead(200, { "Content-Type": "application/json" });
      response.end(JSON.stringify({ data: [{ id: "stub-reviewer", context_length: 8192 }] }));
      return;
    }
    if (request.method === "POST" && path.endsWith("/chat/completions")) {
      const { status, payload } = answer(body);
      response.writeHead(status, { "Content-Type": "application/json" });
      response.end(JSON.stringify(payload));
      return;
    }
    response.writeHead(404, { "Content-Type": "application/json" });
    response.end(JSON.stringify({ error: { message: `No stub route for ${request.method} ${path}` } }));
  });
});

server.listen(PORT, "127.0.0.1", () => {
  process.stderr.write(`[FAKE-ASSESSMENT] listening on http://127.0.0.1:${PORT}/v1\n`);
});

for (const signal of ["SIGTERM", "SIGINT"]) {
  process.on(signal, () => {
    process.stderr.write(`[FAKE-ASSESSMENT] ${signal}: ${calls.length} request(s) served\n`);
    server.close(() => process.exit(0));
  });
}
