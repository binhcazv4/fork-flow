// Shared helpers for the Higgsfield Flow command harnesses:
// run the CLI, estimate cost, and append every paid job to the cost ledger.
import { appendFile, mkdir } from "node:fs/promises";
import { spawn } from "node:child_process";
import path from "node:path";
import os from "node:os";

export const LEDGER_DIR = path.join(os.homedir(), ".local/state/flow-costs");
export const LEDGER = path.join(LEDGER_DIR, "ledger.jsonl");

export function hf(args) {
  return new Promise((resolve, reject) => {
    const child = spawn("higgsfield", args, { stdio: ["ignore", "pipe", "pipe"] });
    let stdout = "", stderr = "";
    child.stdout.on("data", (c) => (stdout += c));
    child.stderr.on("data", (c) => {
      stderr += c;
      const line = c.toString().trim().split("\n").pop();
      if (line) console.log(line.slice(0, 200));
    });
    child.on("error", reject);
    child.on("close", (code) =>
      code === 0 ? resolve(stdout) : reject(new Error(`higgsfield exited ${code}: ${stderr.slice(-800)}`)));
  });
}

// Flow job folders look like .../.flow/runs/<runId>/<jobId>
export function jobIds(dir) {
  const parts = (dir || "").split(path.sep);
  const i = parts.lastIndexOf("runs");
  return i >= 0 ? { runId: parts[i + 1] || null, jobId: parts[i + 2] || null } : { runId: null, jobId: null };
}

export async function estimate(model, args) {
  try {
    const out = JSON.parse(await hf(["generate", "cost", model, ...args, "--json"]));
    return typeof out.credits === "number" ? out.credits : null;
  } catch {
    return null;
  }
}

export async function record(entry) {
  await mkdir(LEDGER_DIR, { recursive: true });
  await appendFile(LEDGER, JSON.stringify({ ts: new Date().toISOString(), ...entry }) + "\n");
}

// The remote side may already have accepted the job after a 5xx. Never auto-resubmit.
export async function createWithRetry(model, args) {
  const out = await hf(["generate", "create", model, ...args]);
  return { raw: out, job: JSON.parse(out)[0] || {} };
}
