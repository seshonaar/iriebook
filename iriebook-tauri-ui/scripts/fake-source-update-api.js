#!/usr/bin/env node
/**
 * Fake source-update endpoint for the native M5.8/M5.9 journeys.
 *
 * Local, credential-free, OpenAI-compatible. It exists because the source-update runner needs a
 * model answer in the `{"edits":[...]}` schema and the shipped deterministic provider echoes the
 * prompt instead. The real adapter, prompt assembly, resolution, proposal publication, application
 * and coverage advancement run unmodified; only the model endpoint is substituted.
 *
 * Mode is set per run through POST /mode:
 *   target: ready | mixed | ambiguous | absent
 *     ready      every edit quotes a distinct working paragraph
 *     mixed      the first edit quotes an ambiguous word, the second an absent phrase, rest ready
 *     ambiguous  every edit quotes a word that occurs many times
 *     absent     every edit quotes a phrase that never occurs
 *   delay_ms: how long a completion waits before answering
 *   invalid: return non-JSON so the batch is rejected
 *
 * The action always matches the source-change kind: replace -> replace, insert -> insert_after,
 * delete -> delete. A replace/insert replacement never contains the target, so applying it makes
 * the target disappear from the working text on purpose.
 *
 * Anti-false-positive: it refuses to answer unless the prompt carries the source-change markers,
 * so a completed operation can never come from a stub that never saw a real prompt.
 */

import { createServer } from "http";

const PORT = Number(process.env.SOURCE_UPDATE_STUB_PORT || 9799);
let delayMs = 1200;
let invalid = false;
let targetMode = "ready";

function userText(body) {
  try {
    const request = JSON.parse(body);
    return (request.messages ?? [])
      .filter(message => message.role === "user")
      .map(message => String(message.content ?? ""))
      .join("\n");
  } catch {
    return "";
  }
}

function changes(prompt) {
  return [...prompt.matchAll(/\[change ([0-9a-f]{64})\] kind=(insert|replace|delete)/g)]
    .map(match => ({ id: match[1], kind: match[2] }));
}

/** Sentences of the authoritative working text. A sentence is a stable, unique target even when
 *  the editor stores the chapter without blank lines. */
function workingTargets(prompt) {
  const match = /<<<WORKING\n([\s\S]*?)\nWORKING>>>/.exec(prompt);
  if (!match) return [];
  return match[1].split(/(?<=[.!?])\s+/).map(sentence => sentence.trim()).filter(Boolean);
}

function targetFor(mode, index, paragraphs) {
  if (mode === "ambiguous") return "the";
  if (mode === "absent") return "zzz no such phrase zzz";
  if (mode === "mixed") {
    if (index === 0) return "the";
    if (index === 1) return "zzz no such phrase zzz";
  }
  return paragraphs.length ? paragraphs[index % paragraphs.length] : "";
}

function answer(prompt) {
  const list = changes(prompt);
  const paragraphs = workingTargets(prompt);
  const edits = list.map((change, index) => {
    const target = targetFor(targetMode, index, paragraphs);
    const edit = {
      change: change.id,
      action: change.kind === "delete" ? "delete"
        : change.kind === "insert" ? "insert_after" : "replace",
      target,
      rationale: "The changed source passage requires this literal edit in place.",
    };
    if (change.kind !== "delete") edit.replacement = "A rewritten sentence for this change.";
    return edit;
  });
  return { edits };
}

const server = createServer((request, response) => {
  let body = "";
  request.on("data", chunk => { body += chunk; });
  request.on("end", () => {
    const path = new URL(request.url ?? "/", "http://127.0.0.1").pathname;
    process.stderr.write(`[FAKE-SOURCE-UPDATE] ${request.method} ${path} target=${targetMode}\n`);
    if (request.method === "POST" && path.endsWith("/mode")) {
      try {
        const next = JSON.parse(body);
        if (Number.isFinite(next.delay_ms)) delayMs = Number(next.delay_ms);
        if (typeof next.invalid === "boolean") invalid = next.invalid;
        if (["ready", "mixed", "ambiguous", "absent"].includes(next.target)) targetMode = next.target;
      } catch { /* keep current */ }
      response.writeHead(200, { "Content-Type": "application/json" });
      response.end(JSON.stringify({ delay_ms: delayMs, invalid, target: targetMode }));
      return;
    }
    if (request.method === "GET" && path.endsWith("/models")) {
      response.writeHead(200, { "Content-Type": "application/json" });
      response.end(JSON.stringify({ data: [{ id: "stub-updater", context_length: 8192 }] }));
      return;
    }
    if (request.method === "POST" && path.endsWith("/chat/completions")) {
      const prompt = userText(body);
      if (!prompt.includes("Source changes:") || !/\[change [0-9a-f]{64}\]/.test(prompt)
        || !prompt.includes("<<<WORKING")) {
        response.writeHead(500, { "Content-Type": "application/json" });
        response.end(JSON.stringify({ error: { message:
          "The source-update stub saw no change prompt; refusing to answer rather than "
          + "returning an empty edit list." } }));
        return;
      }
      setTimeout(() => {
        if (invalid) {
          response.writeHead(200, { "Content-Type": "application/json" });
          response.end(JSON.stringify({
            choices: [{ message: { role: "assistant", content: "this is not json" }, finish_reason: "stop" }],
            usage: { prompt_tokens: 512, completion_tokens: 32 },
          }));
          return;
        }
        response.writeHead(200, { "Content-Type": "application/json" });
        response.end(JSON.stringify({
          choices: [{ message: { role: "assistant", content: JSON.stringify(answer(prompt)) }, finish_reason: "stop" }],
          usage: { prompt_tokens: 512, completion_tokens: 96 },
        }));
      }, delayMs);
      return;
    }
    response.writeHead(404, { "Content-Type": "application/json" });
    response.end(JSON.stringify({ error: { message: `unhandled ${request.method} ${path}` } }));
  });
});

server.listen(PORT, "127.0.0.1", () => {
  process.stderr.write(`[FAKE-SOURCE-UPDATE] listening on ${PORT} delay=${delayMs} target=${targetMode}\n`);
});
