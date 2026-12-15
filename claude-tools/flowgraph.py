#!/usr/bin/env python3
"""Flow graph clusters for the video selected by FG_PROJECT and FG_WF.

Each cluster = generate (or video-generate) with inline text + output node, inside its own
section in the "XƯỞNG" lane (below the existing lanes). Reference images are REAL edges, in order,
from the board's existing image node for that file (no re-upload, no copy); a file that is not yet
on the board gets one shared asset node in the "INPUT" section, reused by every later cluster.

  flowgraph.py cluster ID "Title" --kind image|video --provider P --model M --prompt-file F
                       [--ref /abs/img ...] [--ratio 9:16] [--duration 4] [--resolution 720p] [--quality high]
  flowgraph.py estimate ID          -> credits for one run of the cluster's generator (0 for Codex)
  flowgraph.py run ID [--yes]       -> run only that cluster's generator (paid providers need --yes)
  flowgraph.py note ID ok|bad|neutral "note"  -> tone + note on the section (failures stay visible)
  flowgraph.py rm ID                -> remove a cluster (shared assets stay)
"""
import json, os, subprocess, sys, time, uuid, urllib.request, urllib.error

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import flowlive as fl  # noqa: E402  (api, upload, ROOT, PROJECT, TONES)

WF = fl.WF   # one workflow per video, set FG_WF
NAME = os.environ.get("FG_NAME", WF)

USAGE = os.environ.get("FLOW_USAGE_SCRIPT",os.path.expanduser("~/flow-wgpu-native/tools/usage.mjs"))
PAID = {"higgsfield-video", "higgsfield-image"}
IN_Y = 0             # INPUT asset row
CL_Y = 1100          # clusters row
CL_W = 1300          # cluster pitch


ALL_WF = [WF]


def get():
    try:
        return fl.api("GET", f"/api/workflows/{WF}")
    except urllib.error.HTTPError as e:
        if e.code != 404:
            raise
        return {"id": WF, "name": NAME, "projectId": fl.PROJECT,
                "viewport": {"x": 0, "y": 0, "zoom": 0.3}, "nodes": [], "edges": []}


def put(wf):
    if len(wf["nodes"]) > 1000: raise ValueError("Limit: 1000 nodes per video")
    body = {k: wf[k] for k in ("id", "name", "projectId", "viewport", "nodes", "edges", "revision") if k in wf}
    if "revision" not in body:
        return fl.api("POST", "/api/workflows?singleVideo=1", body)
    return fl.api("PUT", f"/api/workflows/{WF}", body)


def board_urls():
    """subtitle (path relative to ROOT) -> stored asset URL, from the main board."""
    try:
        b = fl.api("GET", f"/api/workflows/{fl.WF}")
    except urllib.error.HTTPError:
        return {}
    return {n["data"].get("subtitle"): n["data"]["images"][0] for n in b["nodes"]
            if n["type"] == "image" and n["data"].get("images")}


def save(mutate, tries=6):
    for t in range(tries):
        wf = get()
        if wf.get("projectId") != fl.PROJECT: raise ValueError("Project mismatch")
        mutate(wf)
        relayout(wf)
        try:
            return put(wf)
        except urllib.error.HTTPError as e:
            if e.code == 409 and t < tries - 1:
                time.sleep(0.4)
                continue
            raise SystemExit(f"PUT failed {e.code}: {e.read()[:400]}")


STAGES = [("nhan-vat", "NHÂN VẬT"), ("outfit", "OUTFIT"), ("boi-canh", "BỐI CẢNH"),
          ("vat-logo", "VẬT MANG LOGO"), ("video", "VIDEO"), ("khac", "KHÁC")]
PREFIX = {"char": "nhan-vat", "outfit": "outfit", "out": "outfit", "set": "boi-canh", "bg": "boi-canh",
          "logo": "vat-logo", "obj": "vat-logo", "video": "video", "shot": "video", "sb": "video"}
CW, CH = 1010, 850      # one cluster (prompt + generator + output)
MAX_W = 12000            # stage wrap width
PER_ROW = 6              # clusters per row inside a stage before wrapping
G_PAD, G_TOP, G_GAP, C_GAP = 50, 110, 260, 160
S_PAD, S_TOP, S_GAP = 60, 130, 420


def stage_of(cid, d):
    return d.get("stage") or PREFIX.get(cid.split("_")[0].lower(), "khac")


def group_of(cid, d):
    return d.get("group") or (cid.rsplit("_", 1)[0] if "_" in cid else cid)


GROUP_WORDS = {"char": "Nhân vật", "outfit": "Outfit", "set": "Bối cảnh", "logo": "Vật logo", "video": "Video"}


def group_title(gr):
    head, _, tail = gr.partition("_")
    return f"{GROUP_WORDS.get(head.lower(), head)} {tail}".strip()


def relayout(wf):
    """Stages = rows top->bottom; inside a stage, groups (A, B, ...) run left->right, each in its own
    frame; a stage wraps to a new line after PER_ROW clusters. INPUT is a column on the left."""
    nodes = {n["id"]: n for n in wf["nodes"]}
    wf["nodes"] = [n for n in wf["nodes"] if not n["id"].startswith(("g:stage:", "g:grp:"))]
    nodes = {n["id"]: n for n in wf["nodes"]}
    # INPUT column
    x0 = 0
    inp = nodes.get("g:in")
    if inp:
        mem = [m for m in inp["data"]["members"] if m in nodes]
        cols = max(1, -(-len(mem) // 4))
        for i, m in enumerate(mem):
            nodes[m]["position"] = {"x": 50 + (i // 4) * 470, "y": 110 + (i % 4) * 640}
        inp["position"] = {"x": 0, "y": 0}
        inp["data"]["width"] = 100 + cols * 470
        inp["data"]["height"] = 130 + max(1, min(4, len(mem))) * 640
        x0 = inp["data"]["width"] + 400
    secs = sorted((n for n in wf["nodes"] if n["type"] == "section" and n["id"].startswith("g:sec:")),
                  key=lambda s: s["data"].get("order", 0))
    by_stage = {}
    for s in secs:
        cid = s["id"][len("g:sec:"):]
        st, gr = stage_of(cid, s["data"]), group_of(cid, s["data"])
        by_stage.setdefault(st, {}).setdefault(gr, []).append((cid, s))
    # Keep manual sections and the agent board separate in a single workflow.
    y = max([n["position"]["y"] + n["data"].get("height",700) + 300 for n in wf["nodes"] if not n["id"].startswith("g:")] or [0])
    if inp:
        for nid in [inp["id"],*mem]:
            nodes[nid]["position"]["y"] += y
    frames = []
    CAP = 99000                                   # reserve frame padding
    per_g = max(1, (MAX_W - 2 * S_PAD - 2 * G_PAD + C_GAP) // (CW + C_GAP))
    inner = {}
    for n in wf["nodes"]:
        pass
    for st, title in STAGES:
        groups = by_stage.get(st)
        if not groups:
            continue
        part, sy = 1, y
        sx, gy = x0 + S_PAD, y + S_TOP
        used, row_h, right = 0, 0, sx

        def close(bottom):
            frames.append((0, {"id": f"g:stage:{st}:{part}", "type": "section",
                               "position": {"x": x0, "y": sy},
                               "data": {"label": title if part == 1 else f"{title} (tiếp)",
                                        "width": right - x0 + S_PAD, "height": bottom - sy, "tone": "neutral",
                                        "members": []}}))

        for gr, items in groups.items():
            n = len(items)
            cols = min(n, per_g)
            rows = -(-n // per_g)
            gw = 2 * G_PAD + cols * CW + (cols - 1) * C_GAP
            gh = G_TOP + rows * CH + (rows - 1) * C_GAP + G_PAD
            if used and (used + cols > PER_ROW or sx + gw - x0 + S_PAD > MAX_W):   # wrap the stage
                sx, gy, used = x0 + S_PAD, gy + row_h + G_GAP, 0
                row_h = 0
            if gy + gh + S_PAD - sy > CAP and gy > sy + S_TOP:                    # split the stage frame
                close(gy - G_GAP + S_PAD)
                part += 1
                sy = gy - G_GAP + S_PAD + 120
                gy = sy + S_TOP
                right = sx
            members = []
            for k, (cid, sec) in enumerate(items):
                cx = sx + G_PAD + (k % per_g) * (CW + C_GAP)
                cy = gy + G_TOP + (k // per_g) * (CH + C_GAP)
                sec["position"] = {"x": cx, "y": cy}
                sec["data"]["width"], sec["data"]["height"] = CW, CH
                members.append(sec["id"])
                for nid, (dx, dy) in {f"g:{cid}:p": (50, 110), f"g:{cid}:g": (50, 400 if f"g:{cid}:p" in nodes else 110), f"g:{cid}:o": (552, 110)}.items():
                    if nid in nodes:
                        nodes[nid]["position"] = {"x": cx + dx, "y": cy + dy}
                        members.append(nid)
            frames.append((1, {"id": f"g:grp:{gr}", "type": "section", "position": {"x": sx, "y": gy},
                               "data": {"label": items[0][1]["data"].get("groupTitle") or group_title(gr),
                                        "width": gw, "height": gh, "tone": "neutral", "members": members}}))
            sx += gw + G_GAP
            right = max(right, sx - G_GAP)
            used += cols
            row_h = max(row_h, gh)
        close(gy + row_h + S_PAD)
        y = gy + row_h + S_PAD + S_GAP
    # draw/hit order: stage frames, group frames, cluster sections, then cards
    rest = [n for n in wf["nodes"]]
    secs_ids = {s["id"] for s in secs}
    wf["nodes"] = ([f for lvl, f in frames if lvl == 0] + [f for lvl, f in frames if lvl == 1]
                   + [n for n in rest if n["id"] in secs_ids or n["id"] == "g:in"]
                   + [n for n in rest if n["id"] not in secs_ids and n["id"] != "g:in"])


def asset_node(wf, path):
    """The one shared asset node for this file in INPUT (created once, URL reused from the board)."""
    rel = os.path.relpath(path, fl.ROOT)
    for n in wf["nodes"]:
        if n["type"] == "image" and n["data"].get("subtitle") == rel:
            return n["id"]
    inp = next((n for n in wf["nodes"] if n["id"] == "g:in"), None)
    if inp is None:
        inp = {"id": "g:in", "type": "section", "position": {"x": 0, "y": IN_Y},
               "data": {"label": "INPUT · ảnh nguồn dùng chung", "width": 400, "height": 700,
                        "tone": "neutral", "members": []}}
        wf["nodes"].append(inp)
    nid = "g:a:" + uuid.uuid5(uuid.NAMESPACE_URL, rel).hex[:10]
    if not any(n["id"] == nid for n in wf["nodes"]):
        wf["nodes"].append({"id": nid, "type": "image", "position": {"x": 0, "y": 0},
                            "data": {"label": os.path.basename(path), "subtitle": rel,
                                     "images": [fl.upload(path)]}})
        inp["data"]["members"].append(nid)
    return nid


def cmd_cluster(cid, title, kind, provider, model, prompt, refs, ratio, duration, resolution, quality):
    if provider == "codex" and kind != "image": raise ValueError("Codex is only for images")
    if not prompt.strip(): raise ValueError("Empty prompt")
    # Upload new assets before entering the retry loop, so a 409 retry never re-uploads.
    wf0 = get()
    if wf0.get("projectId") != fl.PROJECT: raise ValueError("Project mismatch")
    board = board_urls()
    pre = {}
    for r in refs:
        rel = os.path.relpath(r, fl.ROOT)
        if not any(n["type"] == "image" and n["data"].get("subtitle") == rel for n in wf0["nodes"]):
            pre[r] = board.get(rel) or fl.upload(r)
    _upload = fl.upload
    fl.upload = lambda p: pre.get(p) or _upload(p)
    video = kind == "video"
    gid, pid, oid, sid = f"g:{cid}:g", f"g:{cid}:p", f"g:{cid}:o", f"g:sec:{cid}"

    def mutate(wf):
        old = {n["id"]:n for n in wf["nodes"]}
        if any(e["source"] == pid and e["target"] != gid or e["target"] == pid for e in wf["edges"]):
            raise ValueError("Shared prompt: edit the existing graph instead")
        wf["nodes"] = [n for n in wf["nodes"] if n["id"] not in (gid, pid, oid, sid)]
        wf["edges"] = [e for e in wf["edges"] if e["target"] not in (gid, oid)]
        order = 1 + max([n["data"].get("order", 0) for n in wf["nodes"] if n["id"].startswith("g:sec:")] or [0])
        previous = old.get(sid, {}).get("data", {})
        order = previous.get("order", order)
        wf["nodes"].append({"id": sid, "type": "section", "position": {"x": 0, "y": 0},
                            "data": {**previous, "label": f"XƯỞNG · {title}", "width": 400, "height": 400, "tone": previous.get("tone", "neutral"),
                                     "members": [gid, oid], "order": order}})
        g = {"label": f"{'Video' if video else 'Ảnh'} · {provider}/{model}", "providerId": provider, "model": model,
             "count": 1, "seed": 42, "ratio": ratio, "text": prompt}
        if video:
            g["video"] = {"resolution": resolution, "durationSeconds": duration, "mode": "reference"}
        else:
            g["quality"] = quality
        wf["nodes"].append({"id": gid, "type": "video-generate" if video else "generate",
                            "position": {"x": 0, "y": 0}, "data": g})
        wf["nodes"].append({"id": oid, "type": "video-output" if video else "output",
                            "position": {"x": 0, "y": 0}, "data": {"label": f"Kết quả · {cid}"}})
        if oid in old:
            for key in ("picked", "shot"):
                if key in old[oid]["data"]:
                    wf["nodes"][-1]["data"][key] = old[oid]["data"][key]
        else:
            wf["nodes"][-1]["data"]["shot"] = {"scene":cid,"order":order,"duration":duration if video else 0}
        for i, r in enumerate(refs):  # edge order == reference order
            src = asset_node(wf, r)
            wf["edges"].append({"id": f"{gid}<{i:02d}", "source": src, "target": gid,
                                "sourceHandle": "image", "targetHandle": "image"})
        out = "video" if video else "image"
        wf["edges"].append({"id": f"{gid}>{oid}", "source": gid, "target": oid,
                            "sourceHandle": out, "targetHandle": out})

    try:
        r = save(mutate)
    finally:
        fl.upload = _upload
    print(f"cluster {cid}: {len(refs)} refs · {provider}/{model} (rev {r.get('revision')})")


def gen_node(cid):
    wf = get()
    n = next((n for n in wf["nodes"] if n["id"] == f"g:{cid}:g"), None)
    if n is None:
        raise SystemExit(f"no cluster {cid}")
    return n


def estimate(n):
    d = n["data"]
    if d.get("providerId") not in PAID:
        return 0 if d.get("providerId") == "codex" else None
    out = subprocess.check_output(["node", USAGE, "estimate", json.dumps(d)], text=True)
    return json.loads(out)["credits"]


def cmd_run(cid, yes):
    wf=get()
    n=next(n for n in wf["nodes"] if n["id"]==f"g:{cid}:g")
    plan=fl.api("POST","/api/plan",{"workflowId":WF,"options":{"nodeId":n["id"]}})
    if plan.get("revision")!=wf.get("revision") or plan.get("total")!=1 or plan.get("nodes",{}).get(n["id"])!=1:
        raise SystemExit("Review the updated or multi-job plan in Flow Native")
    cost = estimate(n)
    print(f"{cid}: {n['data'].get('providerId')}/{n['data'].get('model')} · ~{cost} credits")
    if cost is None: raise SystemExit("Missing price, run cancelled")
    if cost and not yes:
        raise SystemExit("paid run: re-run with --yes after the user approves the cost")
    run = fl.api("POST", "/api/runs", {"workflowId": WF, "projectId": fl.PROJECT,
                                       "options": {"nodeId": n["id"]},
                                       "expectedRevision":wf["revision"], "requestId": f"fg-{cid}-{int(time.time())}", "concurrency": 1})
    print(f"run {run['id']} · {run.get('status')} · jobs {run.get('total')}")


def cmd_note(cid, tone, note):
    def mutate(wf):
        for n in wf["nodes"]:
            if n["id"] == f"g:sec:{cid}":
                n["data"]["tone"] = fl.TONES[tone]
                base = n["data"]["label"].split(" — ")[0]
                n["data"]["label"] = f"{base} — {note}" if note else base
    save(mutate)


def cmd_rm(cid):
    ids = {f"g:{cid}:{k}" for k in "pgo"} | {f"g:sec:{cid}"}
    save(lambda wf: (wf.__setitem__("nodes", [n for n in wf["nodes"] if n["id"] not in ids]),
                     wf.__setitem__("edges", [e for e in wf["edges"] if e["source"] not in ids and e["target"] not in ids])))


def cmd_picks(wfs):
    """Print the user's picks (data.picked) as text, one line each — no images opened."""
    for wid in wfs:
        try:
            wf = fl.api("GET", f"/api/workflows/{wid}")
        except Exception as e:
            print(f"{wid}: {e}"); continue
        secs = {m: n["data"].get("label", "") for n in wf["nodes"] if n["type"] == "section"
                for m in n["data"].get("members", [])}
        picked = [n for n in wf["nodes"] if n.get("data", {}).get("picked")]
        print(f"{wid}: {len(picked)} picked")
        for n in picked:
            d = n["data"]
            src = d.get("subtitle") or (d.get("images") or d.get("videos") or [""])[0]
            print(f"  - [{secs.get(n['id'], '-')}] {d.get('label', n['id'])} | {src}")


if __name__ == "__main__":
    a = sys.argv[1:]
    if not a:
        raise SystemExit(__doc__)
    if a[0] == "cluster":
        opts = {"--kind": "image", "--provider": "codex", "--model": "native", "--prompt-file": None,
                "--ratio": "9:16", "--duration": "4", "--resolution": "720p", "--quality": "high"}
        refs, pos, i = [], [], 1
        while i < len(a):
            if a[i] == "--ref": refs.append(os.path.abspath(a[i + 1])); i += 2
            elif a[i] in opts: opts[a[i]] = a[i + 1]; i += 2
            else: pos.append(a[i]); i += 1
        prompt = open(opts["--prompt-file"]).read().strip()
        cmd_cluster(pos[0], pos[1], opts["--kind"], opts["--provider"], opts["--model"], prompt, refs,
                    opts["--ratio"], int(opts["--duration"]), opts["--resolution"], opts["--quality"])
    elif a[0] == "estimate":
        print(estimate(gen_node(a[1])))
    elif a[0] == "run":
        cmd_run(a[1], "--yes" in a)
    elif a[0] == "note":
        cmd_note(a[1], a[2], a[3] if len(a) > 3 else "")
    elif a[0] == "layout":
        save(lambda wf: None)
    elif a[0] == "picks":
        cmd_picks(a[1:] or ALL_WF)
    elif a[0] == "rm":
        cmd_rm(a[1])
