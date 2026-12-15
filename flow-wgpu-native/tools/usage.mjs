#!/usr/bin/env node
// Usage snapshot for the Flow native app (prints one JSON object).
//   node usage.mjs                    -> balances, quotas and spend per project
//   node usage.mjs estimate '<json>'  -> {credits} for {providerId, model, ratio, video, image}
// Sources: Higgsfield CLI, Codex session logs, Claude Code statusline cache, the harness cost ledger.
import { readFile, readdir, stat } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import path from "node:path";
import os from "node:os";

const HOME = os.homedir();
const FLOW = process.env.FLOW_URL || "http://127.0.0.1:4310";
const json = (s) => { try { return JSON.parse(s); } catch { return null; } };
const hf = (args) => {
  const r = spawnSync("higgsfield", [...args, "--json"], { encoding: "utf8", timeout: 20000 });
  return r.status === 0 ? json(r.stdout) : null;
};

if (process.argv[2] === "estimate") {
  const n = json(process.argv[3] || "{}") || {};
  let credits = 0;
  if (n.providerId === "higgsfield-video") {
    const v = n.video || {};
    credits = hf(["generate", "cost", n.model || "happy_wan", "--prompt", "x", "--duration", String(v.durationSeconds || 4),
      "--resolution", v.resolution || "720p", "--aspect_ratio", n.ratio || "9:16"])?.credits ?? null;
  } else if (n.providerId === "higgsfield-image") {
    credits = hf(["generate", "cost", n.model || "seedream_v5_pro", "--prompt", "x", "--aspect_ratio", n.ratio || "9:16",
      "--resolution", n.image?.resolution || "2k"])?.credits ?? null;
  }
  const copies = Math.max(1, n.count || 1);
  console.log(JSON.stringify({ credits: credits == null ? null : credits * copies, perJob: credits, copies }));
  process.exit(0);
}

async function codexLimits() {
  const root = path.join(HOME, ".codex/sessions");
  const files = [];
  const walk = async (d, depth) => {
    for (const e of await readdir(d, { withFileTypes: true }).catch(() => [])) {
      const p = path.join(d, e.name);
      if (e.isDirectory() && depth < 4) await walk(p, depth + 1);
      else if (e.name.startsWith("rollout-") && e.name.endsWith(".jsonl")) files.push(p);
    }
  };
  await walk(root, 0);
  const withTime = await Promise.all(files.map(async (f) => [f, (await stat(f)).mtimeMs]));
  withTime.sort((a, b) => b[1] - a[1]);
  let best = null;
  for (const [f] of withTime.slice(0, 8)) {
    const lines = (await readFile(f, "utf8")).trimEnd().split("\n");
    for (let i = lines.length - 1; i >= 0; i--) {
      if (!lines[i].includes('"rate_limits"')) continue;
      const v = json(lines[i]);
      const rl = v?.payload?.rate_limits || v?.rate_limits || v?.payload?.info?.rate_limits;
      if (!rl) continue;
      const ts = Date.parse(v.timestamp || 0) || 0;
      if (!best || ts > best.ts) best = { ts, rl };
      break;
    }
  }
  if (!best) return null;
  const w = (x) => x && { usedPercent: x.used_percent, windowMinutes: x.window_minutes, resetsAt: x.resets_at };
  return { primary: w(best.rl.primary), secondary: w(best.rl.secondary), observedAt: Math.round(best.ts / 1000) };
}

async function claudeLimits() {
  const d = json(await readFile(path.join(HOME, ".cache/flow-usage/claude-statusline.json"), "utf8").catch(() => ""));
  const rl = d?.rate_limits;
  if (!rl) return null;
  const w = (x) => x && { usedPercent: x.used_percentage ?? x.utilization, resetsAt: x.resets_at };
  return { fiveHour: w(rl.five_hour), sevenDay: w(rl.seven_day), observedAt: d._saved_at };
}

async function spend() {
  const dir = path.join(HOME, ".local/state/flow-costs");
  const base = json(await readFile(path.join(dir, "baseline.json"), "utf8").catch(() => "{}")) || {};
  const lines = (await readFile(path.join(dir, "ledger.jsonl"), "utf8").catch(() => "")).split("\n").filter(Boolean).map(json).filter(Boolean);
  const runs = await fetch(`${FLOW}/api/runs`).then((r) => r.json()).catch(() => []);
  const byRun = new Map((Array.isArray(runs) ? runs : runs.runs || []).map((r) => [r.id, r.projectId]));
  const projects = {};
  for (const [k, v] of Object.entries(base)) if (!k.startsWith("_")) projects[k] = { credits: v, jobs: 0, baseline: v };
  const today = new Date().toISOString().slice(0, 10);
  let todayCredits = 0;
  for (const e of lines) {
    const p = byRun.get(e.runId) || "unknown";
    projects[p] ??= { credits: 0, jobs: 0, baseline: 0 };
    projects[p].credits += e.credits || 0;
    projects[p].jobs += 1;
    if ((e.ts || "").startsWith(today)) todayCredits += e.credits || 0;
  }
  return { projects, todayCredits, ledgerJobs: lines.length };
}

const harnesses = fetch(`${FLOW}/api/providers/usage`).then((r) => r.json())
  .then((d) => (d.accounts || []).filter((a) => a.billing === "subscription" || a.billing === "provider"))
  .catch(() => null);
const [codex, claude, sp, accounts] = await Promise.all([codexLimits(), claudeLimits(), spend(), harnesses]);
const acct = hf(["account", "status"]);
console.log(JSON.stringify({
  at: Math.round(Date.now() / 1000),
  higgsfield: acct ? { credits: acct.credits, plan: acct.subscription_plan_type } : null,
  codex, claude, spend: sp, accounts,
}));
