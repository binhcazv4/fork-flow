#!/usr/bin/env python3
"""Live single-workflow board for the B33 9:16 project.

Every image goes into ONE Flow workflow, pushed the moment it exists (PUT /api/workflows/:id),
so the open viewer updates in real time. Layout: horizontal lanes (one per stage); inside a lane,
sections sit left -> right in creation order; each section is a compact grid of at most 2 rows.

  flowlive.py add LANE SECTION_ID "Section title" "Node label" /abs/image.png [--tone ok|bad|neutral] [--landscape]
  flowlive.py add ... [--from /abs/ref.png ...]   (draws lineage edges ref -> new node)
  flowlive.py link /abs/dst.png /abs/src1.png [/abs/src2.png ...]
  flowlive.py tone SECTION_ID ok|bad|neutral ["new title"]
  flowlive.py layout
  flowlive.py reset   (empty the workflow)
"""
import json, subprocess, sys, time, urllib.request, urllib.error, os

SERVER = os.environ.get("FLOW_ORIGIN", "http://localhost:4310")
WF = os.environ.get("FG_WF","")
PROJECT = os.environ.get("FG_PROJECT","")
ROOT = os.environ.get("FG_ROOT", os.path.expanduser("~/Projects/"+PROJECT))
FLOW = os.path.expanduser("~/.claude/skills/flow-workflows/scripts/flow.mjs")
LANES = ["nhan-vat", "boi-canh", "vat-logo", "video"]
LANE_TITLES = {"nhan-vat": "NHÂN VẬT", "boi-canh": "BỐI CẢNH", "vat-logo": "VẬT MANG LOGO", "video": "VIDEO"}
LANE_H = 2000          # vertical pitch between lanes
TONES = {"ok": "cover", "bad": "quote", "neutral": "neutral"}
PORTRAIT = (400, 780)  # cell w, h
LANDSCAPE = (720, 480)
ROWS = 2


def api(method, path, body=None):
    if not WF or not PROJECT: raise ValueError("Set FG_WF and FG_PROJECT for this video")
    if method=="PUT" and body.get("projectId")!=PROJECT: raise ValueError("Project mismatch")
    req = urllib.request.Request(SERVER + path, method=method,
                                 data=None if body is None else json.dumps(body).encode(),
                                 headers={"content-type": "application/json"})
    with urllib.request.urlopen(req) as r:
        return json.loads(r.read() or b"null")


def get():
    try:
        return api("GET", f"/api/workflows/{WF}")
    except urllib.error.HTTPError as e:
        if e.code != 404:
            raise
        return {"id": WF, "name": os.environ.get("FG_NAME", WF), "projectId": PROJECT,
                "viewport": {"x": 0, "y": 0, "zoom": 0.25}, "nodes": [], "edges": []}


def put(wf):
    if len(wf["nodes"]) > 1000: raise ValueError("Limit: 1000 nodes per video")
    body = {k: wf[k] for k in ("id", "name", "projectId", "viewport", "nodes", "edges") if k in wf}
    if "revision" in wf:
        body["revision"] = wf["revision"]
    if "revision" not in body:
        return api("POST","/api/workflows?singleVideo=1",body)
    return api("PUT", f"/api/workflows/{WF}", body)


def upload(path):
    out = subprocess.check_output(["node", FLOW, "upload", path, "--json"], cwd=ROOT)
    return json.loads(out)[0]["url"]


def layout(wf):
    nodes = {n["id"]: n for n in wf["nodes"]}
    secs = [n for n in wf["nodes"] if n["type"] == "section" and n["id"].startswith("sec:")]
    for li, lane in enumerate(LANES):
        lane_secs = sorted((s for s in secs if s["id"].split(":")[1] == lane), key=lambda s: s["id"].split(":")[2])
        x = 0
        y0 = li * LANE_H
        for s in lane_secs:
            land = s["id"].split(":")[3] == "L"
            cw, ch = LANDSCAPE if land else PORTRAIT
            members = [m for m in s["data"]["members"] if m in nodes]
            cols = max(1, -(-len(members) // ROWS))
            for i, m in enumerate(members):
                nodes[m]["position"] = {"x": x + 30 + (i // ROWS) * cw, "y": y0 + 90 + (i % ROWS) * ch}
            rows = min(ROWS, max(1, len(members)))
            s["position"] = {"x": x, "y": y0}
            s["data"]["width"] = 30 + cols * cw
            s["data"]["height"] = 90 + rows * ch
            x += s["data"]["width"] + 80
    return wf


def save(mutate, tries=6):
    for t in range(tries):
        wf = get()
        mutate(wf)
        layout(wf)
        try:
            return put(wf)
        except urllib.error.HTTPError as e:
            if e.code == 409 and t < tries - 1:
                time.sleep(0.4)
                continue
            raise SystemExit(f"PUT failed {e.code}: {e.read()[:400]}")


def strip_section_extras(wf):
    """Section data only allows known keys server-side; keep our lane/order/landscape in the id/label instead if rejected."""
    return wf


def _link(wf, src_paths, dst_id):
    """Lineage edges: every node showing one of src_paths -> dst node (targetHandle 'lineage')."""
    import hashlib
    by_path = {}
    for n in wf["nodes"]:
        if n["type"] == "image":
            by_path.setdefault(n["data"].get("subtitle"), []).append(n["id"])
    for sp in src_paths:
        rel = os.path.relpath(sp, ROOT)
        for sid in by_path.get(rel, [])[-1:]:  # newest node holding that file
            if sid == dst_id:
                continue
            eid = "ln-" + hashlib.sha1(f"{sid}>{dst_id}".encode()).hexdigest()[:16]
            if not any(e["id"] == eid for e in wf["edges"]):
                wf["edges"].append({"id": eid, "source": sid, "target": dst_id,
                                    "sourceHandle": "image", "targetHandle": "lineage"})


def cmd_link(src_paths, dst_path):
    rel = os.path.relpath(dst_path, ROOT)
    def mutate(wf):
        for n in wf["nodes"]:
            if n["type"] == "image" and n["data"].get("subtitle") == rel:
                _link(wf, src_paths, n["id"])
    save(mutate)


def cmd_add(lane, sec_id, title, label, path, tone="neutral", landscape=False, refs=()):
    assert lane in LANES, lane
    url = upload(path)

    def mutate(wf):
        sec = next((n for n in wf["nodes"] if n["type"] == "section" and n["id"].startswith(f"sec:{lane}:") and n["id"].endswith(":" + sec_id)), None)
        if sec is None:
            order = 1 + max([int(n["id"].split(":")[2]) for n in wf["nodes"] if n["type"] == "section" and n["id"].startswith("sec:")] or [0])
            sid = f"sec:{lane}:{order:03d}:{'L' if landscape else 'P'}:{sec_id}"
            sec = {"id": sid, "type": "section", "position": {"x": 0, "y": 0},
                   "data": {"label": f"{LANE_TITLES[lane]} · {title}", "width": 400, "height": 400,
                            "tone": TONES[tone], "members": []}}
            wf["nodes"].append(sec)
        nid = f"{sec_id}:{len(sec['data']['members'])}:{int(time.time()*1000) % 100000}"
        is_video = path.lower().endswith((".mp4", ".mov", ".webm"))
        wf["nodes"].append({"id": nid, "type": "video" if is_video else "image", "position": {"x": 0, "y": 0},
                            "data": {"label": label, "subtitle": os.path.relpath(path, ROOT),
                                     ("videos" if is_video else "images"): [url]}})
        sec["data"]["members"].append(nid)
        _link(wf, refs, nid)

    r = save(mutate)
    print(f"added {label} -> {sec_id} (rev {r.get('revision') if isinstance(r, dict) else '?'})")


def cmd_tone(sec_id, tone, title=None):
    def mutate(wf):
        for n in wf["nodes"]:
            if n["type"] == "section" and n["id"].startswith("sec:") and n["id"].endswith(":" + sec_id):
                n["data"]["tone"] = TONES[tone]
                if title:
                    lane = n["id"].split(":")[1]
                    n["data"]["label"] = f"{LANE_TITLES[lane]} · {title}"
    save(mutate)


if __name__ == "__main__":
    a = sys.argv[1:]
    if a[0] == "add":
        tone, land, refs, pos, i = "neutral", False, [], [], 1
        while i < len(a):
            if a[i] == "--tone": tone = a[i + 1]; i += 2
            elif a[i] == "--from": refs.append(a[i + 1]); i += 2
            elif a[i] == "--landscape": land = True; i += 1
            else: pos.append(a[i]); i += 1
        cmd_add(pos[0], pos[1], pos[2], pos[3], pos[4], tone, land, refs)
    elif a[0] == "link":
        cmd_link(a[2:], a[1])
    elif a[0] == "tone":
        cmd_tone(a[1], a[2], a[3] if len(a) > 3 else None)
    elif a[0] == "reset":
        save(lambda wf: (wf["nodes"].clear(), wf["edges"].clear()))
        print("reset")
    elif a[0] == "layout":
        save(lambda wf: None)
        print("laid out")
