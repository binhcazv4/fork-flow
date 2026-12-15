#!/usr/bin/env node
// Flow command harness: video through the signed-in Higgsfield CLI (happy_wan, happy_wan_prime).
// Flow writes request.json ({prompt, model, ratio, video:{resolution,durationSeconds}, images, output, directory})
// and expects an mp4 at request.output. Connected image nodes arrive as reference images, in edge order.
// Every paid job is appended to ~/.local/state/flow-costs/ledger.jsonl.
import { readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { createWithRetry, estimate, jobIds, record } from "./hf-common.mjs";

const input = process.argv[process.argv.indexOf("--input") + 1] || process.env.FLOW_JOB_INPUT;
const req = JSON.parse(await readFile(input, "utf8"));
const model = req.model || "happy_wan";
const ratios = new Set(["21:9", "16:9", "4:3", "1:1", "3:4", "9:16"]);
const resolutions = new Set(["480p", "720p", "1080p"]);
const duration = Math.max(2, Math.min(15, req.video?.durationSeconds || 4));
const resolution = resolutions.has(req.video?.resolution) ? req.video.resolution : "720p";
const images = (req.images || []).slice(0, 9);
const dir = req.directory || path.dirname(input);

const params = ["--prompt", req.prompt, "--duration", String(duration), "--resolution", resolution,
  "--aspect_ratio", ratios.has(req.ratio) ? req.ratio : "9:16", "--generate_audio", "false"];
for (const image of images) params.push("--image-references", image);

const credits = await estimate(model, params);
if (!Number.isFinite(credits) || credits < 0) throw new Error("Price unavailable, submission cancelled");
console.log(`Higgsfield ${model} · ${duration}s ${resolution} · ${images.length} refs · ~${credits ?? "?"} credits — submitting`);
const ids = jobIds(dir);
let job = {};
try {
  const res = await createWithRetry(model, [...params, "--wait", "--wait-timeout", "45m", "--json"]);
  job = res.job;
  await writeFile(path.join(dir, "higgsfield.json"), res.raw);
} catch (e) {
  await record({ ...ids, provider: "higgsfield-video", model, credits: 0, estimate: credits, status: "failed", error: e.message.slice(0, 200) });
  throw e;
}
const find = (o) => typeof o === "string" ? (/\.mp4(\?|$)/.test(o) ? o : null)
  : o && typeof o === "object" ? Object.values(o).map(find).find(Boolean) : null;
const url = find(job);
await record({ ...ids, provider: "higgsfield-video", model, hfJob: job.id, credits: job.status === "completed" ? credits : 0, estimate: credits, status: job.status, duration, resolution });
if (job.status !== "completed" || !url) throw new Error(`Higgsfield job ${job.id} ended ${job.status} without a video`);
console.log(`Higgsfield job ${job.id} done — downloading`);
const r = await fetch(url);
if (!r.ok) throw new Error(`download failed ${r.status}`);
await writeFile(req.output, Buffer.from(await r.arrayBuffer()));
console.log(`saved ${req.output}`);
