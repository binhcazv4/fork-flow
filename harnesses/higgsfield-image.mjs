#!/usr/bin/env node
// Flow command harness: Seedream 5 Pro images through the signed-in Higgsfield CLI.
// Project rule: Seedream is used ONLY to lock the character (face/skin/identity); everything else uses Codex.
// Flow writes request.json ({prompt, model, ratio, image:{resolution}, images, output, directory}).
// Every paid job is appended to ~/.local/state/flow-costs/ledger.jsonl.
import { readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { createWithRetry, estimate, jobIds, record } from "./hf-common.mjs";

const input = process.argv[process.argv.indexOf("--input") + 1] || process.env.FLOW_JOB_INPUT;
const req = JSON.parse(await readFile(input, "utf8"));
const model = req.model || "seedream_v5_pro";
const RATIOS = ["1:1", "4:3", "3:4", "16:9", "9:16", "3:2", "2:3", "21:9"];
const ratio = RATIOS.includes(req.ratio) ? req.ratio : "9:16";
const res = ["1k", "1.5k", "2k"].includes(req.image?.resolution) ? req.image.resolution : "2k";
const images = (req.images || []).slice(0, 10);
const dir = req.directory || path.dirname(input);

const params = ["--prompt", req.prompt, "--aspect_ratio", ratio, "--resolution", res];
for (const image of images) params.push("--image", image);

const credits = await estimate(model, params);
if (!Number.isFinite(credits) || credits < 0) throw new Error("Price unavailable, submission cancelled");
console.log(`Higgsfield ${model} · ${ratio} ${res} · ${images.length} refs · ~${credits ?? "?"} credits — submitting`);
const ids = jobIds(dir);
let job = {};
try {
  const out = await createWithRetry(model, [...params, "--wait", "--wait-timeout", "20m", "--json"]);
  job = out.job;
  await writeFile(path.join(dir, "higgsfield.json"), out.raw);
} catch (e) {
  await record({ ...ids, provider: "higgsfield-image", model, credits: 0, estimate: credits, status: "failed", error: e.message.slice(0, 200) });
  throw e;
}
await record({ ...ids, provider: "higgsfield-image", model, hfJob: job.id, credits: job.status === "completed" ? credits : 0, estimate: credits, status: job.status });
if (job.status !== "completed" || !job.result_url) throw new Error(`Higgsfield job ${job.id} ended ${job.status} without an image`);
console.log(`Higgsfield job ${job.id} done — downloading`);
const r = await fetch(job.result_url);
if (!r.ok) throw new Error(`download failed ${r.status}`);
await writeFile(req.output, Buffer.from(await r.arrayBuffer()));
console.log(`saved ${req.output}`);
