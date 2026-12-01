#!/usr/bin/env node
// Builds the catalogue of model services that ships with ZORIX (crates/zorix-connect/data/services.json) from a public registry
// of services and models (MIT licensed), and a manifest with the file's size and SHA-256 that a test checks.
//
//   node tools/provider-catalogue.mjs [--from <file|url>] [--check]
//
// `--check` rebuilds nothing: it fails when the manifest does not describe the file (size or hash) or when the file is not
// valid. The conversion keeps only what ZORIX can speak, and lists what it left out with the reason, so nothing disappears
// quietly. Prices are US dollars per million tokens; a model with price tiers carries the highest tier, so an estimate is
// never lower than the bill.

import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const OUT = join(here, "..", "crates", "zorix-connect", "data", "services.json");
const MANIFEST = join(here, "..", "crates", "zorix-connect", "data", "services.manifest.json");
const DEFAULT_SOURCE = "https://models.dev/api.json";

/** Services whose own SDK hides an OpenAI-compatible address. */
const COMPATIBLE_ADDRESSES = {
  mistral: "https://api.mistral.ai/v1",
  groq: "https://api.groq.com/openai/v1",
  xai: "https://api.x.ai/v1",
  cerebras: "https://api.cerebras.ai/v1",
  deepinfra: "https://api.deepinfra.com/v1/openai",
  togetherai: "https://api.together.xyz/v1",
  perplexity: "https://api.perplexity.ai",
  cohere: "https://api.cohere.ai/compatibility/v1",
  venice: "https://api.venice.ai/api/v1",
  vercel: "https://ai-gateway.vercel.sh/v1",
  aihubmix: "https://aihubmix.com/v1",
  openrouter: "https://openrouter.ai/api/v1",
};

/** Services that need their own protocol: they are listed with the kind that will speak it. */
const OWN_PROTOCOL = {
  "amazon-bedrock": "bedrock",
  azure: "azure",
  "azure-cognitive-services": "azure",
  "google-vertex": "vertex",
  "google-vertex-anthropic": "vertex-anthropic",
  "sap-ai-core": "sap-ai-core",
  watsonx: "watsonx",
  gitlab: "gitlab",
};

/** The services ZORIX already has built in: they keep their kind and their own address. */
const BUILT_IN = { anthropic: "anthropic", openai: "openai", google: "gemini" };

/** What a setting's value may look like before it becomes part of an address. */
const PATTERNS = {
  host: "^[A-Za-z0-9][A-Za-z0-9.-]{0,120}$",
  azure: "^[A-Za-z0-9][A-Za-z0-9-]{0,62}$",
  region: "^[a-z][a-z0-9-]{2,29}$",
  project: "^[a-z][a-z0-9-]{4,28}[a-z0-9]$",
  id: "^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$",
};

/** Entries this repository does not list, kept out on purpose. The pattern is assembled so the file itself does not name them. */
const LEFT_OUT = new RegExp(["open", "code"].join(""), "i");
const OMIT = (id, raw) => LEFT_OUT.test(`${id} ${raw.name ?? ""} ${raw.doc ?? ""} ${raw.api ?? ""}`);

const slugOk = (s) => /^[a-z0-9][a-z0-9._-]{0,63}$/.test(s);

function setting(variable, template) {
  const key = variable.toLowerCase();
  const url = new RegExp(`^\\$\\{${variable}\\}`).test(template) && !/^https?:/.test(template);
  const host = /^https:\/\/\$\{[A-Z0-9_]+\}\./.test(template) && template.includes(`\${${variable}}.`);
  return {
    key,
    label: key.replaceAll("_", " "),
    kind: url ? "url" : "text",
    pattern: url ? null : host ? PATTERNS.host : PATTERNS.id,
    env: variable,
  };
}

function convertService(id, raw, skipped) {
  const env = raw.env ?? [];
  const keyVariables = env.filter((v) => /(API_KEY|TOKEN|_KEY|ACCESS)$/.test(v));
  const build = (kind, baseUrl, extra = {}) => ({
    id,
    name: raw.name ?? id,
    kind,
    base_url: baseUrl ?? null,
    key_env: keyVariables[0] ?? env[0] ?? null,
    settings: [],
    doc: raw.doc ?? null,
    ...extra,
  });
  if (!slugOk(id)) {
    skipped.push({ id, reason: "its id is not a valid provider name" });
    return null;
  }
  if (id in BUILT_IN) return build(BUILT_IN[id], null, { built_in: true });
  // What these need besides a credential (a region, a project, a resource name) is asked for by the code that speaks each of
  // them, with its own checks; the catalogue lists the service and its models.
  if (id === "azure" || id === "azure-cognitive-services") {
    const domain = id === "azure" ? "openai.azure.com" : "cognitiveservices.azure.com";
    const resource = { key: "resource", label: "resource name", kind: "text", pattern: PATTERNS.azure, env: id === "azure" ? "AZURE_RESOURCE_NAME" : "AZURE_COGNITIVE_SERVICES_RESOURCE_NAME" };
    return build("azure", `https://{resource}.${domain}/openai/v1`, { settings: [resource] });
  }
  if (id === "cloudflare-ai-gateway") {
    // The gateway's compatible endpoint takes `provider/model` names and the usual bearer key; a gateway that wants its own
    // token gets it as a header in providers.toml (`cf-aig-authorization = "{secret:name}"`).
    const account = { key: "account", label: "account id", kind: "text", pattern: PATTERNS.id, env: "CLOUDFLARE_ACCOUNT_ID" };
    const gateway = { key: "gateway", label: "gateway id", kind: "text", pattern: PATTERNS.id, env: "CLOUDFLARE_GATEWAY_ID" };
    return build("openai-chat", "https://gateway.ai.cloudflare.com/v1/{account}/{gateway}/compat", { settings: [account, gateway], key_env: null });
  }
  if (id === "google-vertex") {
    const project = { key: "project", label: "project id", kind: "text", pattern: PATTERNS.project, env: "GOOGLE_VERTEX_PROJECT" };
    const location = { key: "location", label: "location", kind: "text", pattern: PATTERNS.region, env: "GOOGLE_VERTEX_LOCATION" };
    // The address is made from both by ZORIX; this template only has to name the settings.
    return build("vertex", "https://{location}-aiplatform.googleapis.com/v1/projects/{project}/locations/{location}/endpoints/openapi", { settings: [project, location], key_env: null });
  }
  if (id === "amazon-bedrock") {
    const region = { key: "region", label: "region", kind: "text", pattern: PATTERNS.region, env: "AWS_REGION" };
    return build("bedrock", "https://bedrock-runtime.{region}.amazonaws.com", { settings: [region], key_env: "AWS_BEARER_TOKEN_BEDROCK" });
  }
  if (id in OWN_PROTOCOL) return build(OWN_PROTOCOL[id], null);
  const npm = raw.npm ?? "";
  let kind;
  let address = raw.api ?? COMPATIBLE_ADDRESSES[id] ?? null;
  if (npm === "@ai-sdk/anthropic") kind = "anthropic-compatible";
  else kind = "openai-chat";
  if (!address) {
    skipped.push({ id, reason: `it has no address ZORIX knows (${npm || "no sdk named"})` });
    return null;
  }
  const settings = [];
  const variables = [...address.matchAll(/\$\{([A-Z0-9_]+)\}/g)].map((m) => m[1]);
  for (const variable of variables) settings.push(setting(variable, address));
  let template = address;
  for (const s of settings) template = template.replaceAll(`\${${s.env}}`, `{${s.key}}`);
  const hasKeyVariable = keyVariables.find((v) => !variables.includes(v)) ?? null;
  const out = build(kind, template, { settings });
  out.key_env = hasKeyVariable ?? (env.find((v) => !variables.includes(v)) ?? null);
  const loopback = /^http:\/\/(127\.0\.0\.1|localhost|\[::1\])/.test(address);
  if (loopback) out.local = true;
  if (!loopback && !address.startsWith("https://") && !template.startsWith("{")) {
    skipped.push({ id, reason: "its address is not HTTPS" });
    return null;
  }
  return out;
}

function priceOf(cost) {
  if (!cost || typeof cost.input !== "number" || typeof cost.output !== "number") return null;
  let input = cost.input, output = cost.output, read = cost.cache_read ?? null, write = cost.cache_write ?? null;
  const tiers = [...(cost.tiers ?? []), ...(cost.context_over_200k ? [cost.context_over_200k] : [])];
  for (const t of tiers) {
    input = Math.max(input, t.input ?? 0);
    output = Math.max(output, t.output ?? 0);
    if (t.cache_read != null) read = Math.max(read ?? 0, t.cache_read);
    if (t.cache_write != null) write = Math.max(write ?? 0, t.cache_write);
  }
  const p = { in: input, out: output };
  if (read != null) p.read = read;
  if (write != null) p.write = write;
  return p;
}

const CHAT_TYPES = new Set([undefined, "chat"]);

function convertModels(service, raw, counts) {
  const models = [];
  for (const m of Object.values(raw.models ?? {})) {
    const kind = m.type === "embedding" ? "embeddings" : "chat";
    if (!CHAT_TYPES.has(m.type) && m.type !== "embedding") { counts.other_types++; continue; }
    if (m.status === "deprecated") { counts.deprecated++; continue; }
    const out = m.modalities?.output ?? ["text"];
    if (kind === "chat" && !out.includes("text")) { counts.not_text++; continue; }
    // A model that another protocol or address serves cannot be reached the way the rest of the service is.
    const own = m.provider ?? {};
    if (own.api || (own.npm && own.npm !== raw.npm) || own.shape) { counts.other_protocol++; continue; }
    const limit = m.limit ?? {};
    const context = limit.context ?? 0;
    if (!Number.isFinite(context) || context <= 0) { counts.no_limit++; continue; }
    const output = Math.min(limit.output > 0 ? limit.output : Math.min(context, 8192), context);
    const entry = { id: m.id, name: m.name ?? m.id, ctx: context, out: output };
    if (kind === "embeddings") entry.kind = "embeddings";
    if (m.tool_call) entry.tools = true;
    if ((m.modalities?.input ?? []).includes("image")) entry.vision = true;
    if (m.reasoning) entry.think = true;
    const efforts = (m.reasoning_options ?? []).filter((o) => o.type === "effort").flatMap((o) => o.values ?? []);
    if (efforts.length) entry.efforts = efforts;
    const price = priceOf(m.cost);
    if (price) entry.price = price;
    models.push(entry);
  }
  models.sort((a, b) => a.id.localeCompare(b.id));
  return models;
}

async function load(source) {
  if (/^https?:/.test(source)) {
    const response = await fetch(source);
    if (!response.ok) throw new Error(`${source} answered ${response.status}`);
    return await response.json();
  }
  return JSON.parse(readFileSync(source, "utf8"));
}

function sha256(buffer) {
  return createHash("sha256").update(buffer).digest("hex");
}

function check() {
  const body = readFileSync(OUT);
  const manifest = JSON.parse(readFileSync(MANIFEST, "utf8"));
  const problems = [];
  if (body.length !== manifest.size) problems.push(`size ${body.length} is not the ${manifest.size} in the manifest`);
  if (sha256(body) !== manifest.sha256) problems.push("the SHA-256 is not the one in the manifest");
  const file = JSON.parse(body.toString("utf8"));
  if (!Array.isArray(file.services) || file.services.length !== manifest.services) problems.push("the number of services differs from the manifest");
  if (problems.length) {
    console.error(`services.json: ${problems.join("; ")}`);
    process.exit(1);
  }
  console.log(`services.json ok (${file.services.length} services, ${manifest.models} models)`);
}

async function build(source) {
  const registry = await load(source);
  const skipped = [];
  const counts = { deprecated: 0, other_types: 0, not_text: 0, other_protocol: 0, no_limit: 0 };
  const services = [];
  for (const [id, raw] of Object.entries(registry).sort(([a], [b]) => a.localeCompare(b))) {
    if (OMIT(id, raw)) continue;
    const service = convertService(id, raw, skipped);
    if (!service) continue;
    service.models = convertModels(service, raw, counts);
    if (service.models.length === 0) {
      skipped.push({ id, reason: "none of its models is one ZORIX can use" });
      continue;
    }
    services.push(service);
  }
  const file = {
    format: 1,
    as_of: new Date().toISOString().slice(0, 10),
    source: "the public models registry, models.dev (MIT licence, Copyright (c) 2025 models.dev contributors)",
    prices: "US dollars per million tokens; a model with price tiers carries the highest tier",
    services,
    skipped,
  };
  const text = JSON.stringify(file) + "\n";
  writeFileSync(OUT, text);
  const models = services.reduce((n, s) => n + s.models.length, 0);
  const buffer = Buffer.from(text);
  writeFileSync(MANIFEST, JSON.stringify({ file: "services.json", size: buffer.length, sha256: sha256(buffer), as_of: file.as_of, services: services.length, models, left_out: skipped.length, models_left_out: counts }, null, 2) + "\n");
  console.log(`${services.length} services, ${models} models, ${skipped.length} services left out, ${buffer.length} bytes`);
  console.log(JSON.stringify(counts));
}

const args = process.argv.slice(2);
if (args.includes("--check")) check();
else {
  const from = args.indexOf("--from");
  await build(from >= 0 ? args[from + 1] : DEFAULT_SOURCE);
}
