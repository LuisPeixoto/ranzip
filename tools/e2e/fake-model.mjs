// A model server for tests and rehearsals: it speaks the OpenAI chat protocol on the loopback and answers from a script, by the role of
// whoever asks. The product uses it as any other provider (a `[[provider]]` in `providers.toml`), so nothing in it knows it is a test.
// Usage: node tools/e2e/fake-model.mjs SCRIPT.mjs [PORT] [LOG]   (the script exports `lanes`)
import { createServer } from "node:http";
import { appendFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { resolve } from "node:path";

/** `providers.toml` for a data folder that works with the server at `port`, and nothing else. */
export const providersToml = (port) => `[[provider]]
name = "fake"
kind = "openai-chat"
base_url = "http://127.0.0.1:${port}/v1"

[[model]]
provider = "fake"
id = "worker"
context_window = 200000
max_output = 8000
tools = true
input = 1.0
output = 1.0

[alias]
default = "fake/worker"
`;

/**
 * Answer by lanes. A lane is `{ name, match, turns }`: the first lane whose `match` is found in the system prompt takes its next turn.
 * A turn is `{ say }`, `{ call: [tool, args] }`, or a function of the request that gives one; `delay` (milliseconds) makes it slow, and a
 * slow turn whose caller goes away is given again to the next one, so that a rehearsal can close the application in the middle of a round. A request with no lane, or a lane with no
 * turns left, is answered with a sentence that says so, and kept in `unexpected`.
 */
export function startFakeModel(lanes, { port = 0, log } = {}) {
  const unexpected = [];
  let calls = 0;
  const next = (request) => {
    const system = request.messages.filter((m) => m.role === "system").map((m) => textOf(m.content)).join("\n");
    const lane = lanes.find((l) => l.match.test(system));
    let turn = lane?.turns.shift();
    if (typeof turn === "function") turn = turn(request);
    if (!turn) {
      unexpected.push({ lane: lane?.name ?? null, system: system.slice(0, 160) });
      turn = { say: "The script has nothing more for me." };
    }
    if (log) appendFileSync(log, JSON.stringify({ lane: lane?.name ?? null, system: system.slice(0, 160), last: textOf(request.messages.at(-1)?.content).slice(0, 600), turn }) + "\n");
    return { turn, lane };
  };
  const server = createServer((req, res) => {
    let body = "";
    req.on("data", (chunk) => (body += chunk));
    req.on("end", () => {
      if (req.method === "GET" && req.url.endsWith("/models")) return json(res, { data: [{ id: "worker", object: "model" }] });
      if (req.method !== "POST" || !req.url.endsWith("/chat/completions")) return json(res, { error: { message: "no such path" } }, 404);
      const request = JSON.parse(body);
      const { turn, lane } = next(request);
      const answer = () => {
        const delta = turn.call
          ? { tool_calls: [{ index: 0, id: `fake_${++calls}`, type: "function", function: { name: turn.call[0].replaceAll(".", "_"), arguments: JSON.stringify(turn.call[1] ?? {}) } }] }
          : { content: turn.say };
        const chunks = [
          { model: "worker", choices: [{ index: 0, delta }] },
          { model: "worker", choices: [{ index: 0, delta: {}, finish_reason: turn.call ? "tool_calls" : "stop" }] },
          { model: "worker", choices: [], usage: { prompt_tokens: 100, completion_tokens: 20 } },
        ];
        res.writeHead(200, { "content-type": "text/event-stream" });
        for (const chunk of chunks) res.write(`data: ${JSON.stringify(chunk)}\n\n`);
        res.end("data: [DONE]\n\n");
      };
      if (!turn.delay) return answer();
      const timer = setTimeout(answer, turn.delay);
      res.on("close", () => {
        if (res.writableEnded) return;
        clearTimeout(timer);
        lane?.turns.unshift({ ...turn, delay: 0 });
      });
    });
  });
  return new Promise((ready) => server.listen(port, "127.0.0.1", () => ready({ port: server.address().port, unexpected, close: () => server.close() })));
}

const textOf = (content) => (typeof content === "string" ? content : Array.isArray(content) ? content.map((p) => p.text ?? "").join(" ") : "");

function json(res, value, status = 200) {
  res.writeHead(status, { "content-type": "application/json" });
  res.end(JSON.stringify(value));
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [script, port = "8123", log] = process.argv.slice(2);
  if (!script) {
    console.error("Usage: node tools/e2e/fake-model.mjs SCRIPT.mjs [PORT] [LOG]");
    process.exit(2);
  }
  const { lanes } = await import(pathToFileURL(resolve(script)).href);
  const running = await startFakeModel(lanes, { port: Number(port), log });
  console.log(`listening on 127.0.0.1:${running.port}`);
}
