use crate::gpu::{Geometry, Instance};
use eframe::egui::{self, Pos2, Rect, Vec2};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
#[derive(Clone, Copy)]
pub struct Kind {
    pub name: &'static str,
    pub width: f32,
    pub height: f32,
    pub color: [u8; 3],
    pub icon: &'static str,
    pub ports: &'static [Port],
}
#[derive(Clone, Copy)]
pub struct Port {
    pub ty: &'static str,
    pub out: bool,
    pub y: f32,
    pub label: &'static str,
}
const fn p(ty: &'static str, out: bool, y: f32, label: &'static str) -> Port {
    Port { ty, out, y, label }
}
pub const TYPES: [&str; 14] = [
    "video",
    "image",
    "prompt",
    "prompt-generate",
    "variations",
    "dataset",
    "prompt-set",
    "template",
    "filter",
    "section",
    "generate",
    "video-generate",
    "video-output",
    "output",
];
/// Cards are drawn this much larger than their logical layout size (web sizes).
pub const NODE_SCALE: f32 = 1.15;
pub fn kind(t: &str) -> Kind {
    match t {
        "video" => Kind {
            name: "Video",
            width: 292.,
            height: 355.,
            color: [170, 194, 239],
            icon: "video",
            ports: const { &[p("video", true, 156., "Video")] },
        },
        "image" => Kind {
            name: "Seed image",
            width: 292.,
            height: 355.,
            color: [168, 214, 181],
            icon: "image",
            ports: const { &[p("image", true, 156., "Image")] },
        },
        "prompt" => Kind {
            name: "Prompt",
            width: 310.,
            height: 160.,
            color: [197, 161, 232],
            icon: "prompt",
            ports: const {
                &[
                    p("image", false, 82., "Reference"),
                    p("text", false, 120., "Text"),
                    p("text", true, 106., "Prompt"),
                ]
            },
        },
        "prompt-generate" => Kind {
            name: "AI prompt",
            width: 300.,
            height: 430.,
            color: [211, 179, 240],
            icon: "agent",
            ports: const {
                &[
                    p("image", false, 85., "Reference"),
                    p("text", false, 124., "Brief"),
                    p("text", true, 260., "Prompt"),
                ]
            },
        },
        "variations" => Kind {
            name: "Prompt variations",
            width: 310.,
            height: 245.,
            color: [166, 184, 240],
            icon: "prompt",
            ports: const {
                &[
                    p("text", false, 116., "Prompt"),
                    p("text", true, 116., "Variants"),
                ]
            },
        },
        "dataset" => Kind {
            name: "Record list",
            width: 330.,
            height: 340.,
            color: [155, 191, 228],
            icon: "files",
            ports: const { &[p("text", true, 140., "Records")] },
        },
        "prompt-set" => Kind {
            name: "Prompt Set",
            width: 292.,
            height: 445.,
            color: [201, 171, 237],
            icon: "prompt",
            ports: const {
                &[
                    p("text", false, 110., "Shared direction"),
                    p("image", false, 145., "References"),
                    p("text", true, 180., "Scene prompts"),
                ]
            },
        },
        "template" => Kind {
            name: "Prompt template",
            width: 330.,
            height: 320.,
            color: [201, 171, 237],
            icon: "prompt",
            ports: const {
                &[
                    p("text", false, 105., "Records / text"),
                    p("image", false, 145., "Reference"),
                    p("text", true, 125., "Prompt"),
                ]
            },
        },
        "filter" => Kind {
            name: "Record filter",
            width: 230.,
            height: 208.,
            color: [226, 191, 137],
            icon: "tools",
            ports: const {
                &[
                    p("text", false, 98., "Records"),
                    p("text", true, 98., "Matched"),
                ]
            },
        },
        "section" => Kind {
            name: "Flow frame",
            width: 1200.,
            height: 650.,
            color: [140, 155, 130],
            icon: "section",
            ports: const { &[] },
        },
        "generate" => Kind {
            name: "Image generation",
            width: 324.,
            height: 367.,
            color: [217, 246, 140],
            icon: "generate",
            ports: const {
                &[
                    p("text", false, 85., "Prompt"),
                    p("image", false, 126., "Image"),
                    p("image", true, 123., "Result"),
                ]
            },
        },
        "video-generate" => Kind {
            name: "Video generation",
            width: 324.,
            height: 390.,
            color: [170, 194, 239],
            icon: "video",
            ports: const {
                &[
                    p("text", false, 85., "Prompt"),
                    p("image", false, 126., "Initial image"),
                    p("video", true, 123., "Video"),
                ]
            },
        },
        "video-output" => Kind {
            name: "Video collection",
            width: 310.,
            height: 467.,
            color: [158, 213, 189],
            icon: "output",
            ports: const { &[p("video", false, 155., "Videos")] },
        },
        _ => Kind {
            name: "Output collection",
            width: 310.,
            height: 467.,
            color: [158, 213, 189],
            icon: "output",
            ports: const {
                &[
                    p("image", false, 155., "Images"),
                    p("image", true, 290., "Collection"),
                ]
            },
        },
    }
}
#[derive(Clone)]
pub struct Node {
    pub id: String,
    pub ty: String,
    pub rect: Rect,
    pub title: String,
    pub data: Value,
    pub media: Vec<String>,
    pub media_count: usize,
    pub result_text: String,
    pub scene_status: HashMap<String, String>,
    pub running: bool,
    pub failed: bool,
}
#[derive(Clone)]
pub struct Edge {
    pub id: String,
    pub source: String,
    pub target: String,
    pub a: Pos2,
    pub b: Pos2,
    pub ty: String,
    pub emphasis: u8, // 0 none, 1 hover, 2 selected
}
pub fn generation_y(d: &Value) -> f32 {
    let count = d["modes"].as_array().map_or(1, Vec::len).clamp(1, 12);
    155. + (count - 1) as f32 * 68.
}
pub fn output_tile(w: f32, count: usize, i: usize) -> Rect {
    let cell = (w - 27.) / 2.;
    if count == 1 {
        Rect::from_min_size(egui::pos2(10., 55.), egui::vec2(w - 20., 144.))
    } else {
        Rect::from_min_size(
            egui::pos2(
                10. + (i % 2) as f32 * (cell + 7.),
                55. + (i / 2) as f32 * 147.5,
            ),
            egui::vec2(cell, 144.),
        )
    }
}
pub fn rect_of(v: &Value) -> Rect {
    let k = kind(v["type"].as_str().unwrap_or("output"));
    let d = &v["data"];
    let section = v["type"] == "section";
    let w = if section {
        d["width"].as_f64().unwrap_or(k.width as f64) as f32
    } else {
        k.width
    };
    let h = if section {
        d["height"].as_f64().unwrap_or(k.height as f64) as f32
    } else if v["type"] == "prompt-set" {
        let n = d["prompts"].as_array().map_or(0, Vec::len);
        160. + (n.max(1) as f32 * 40.).min(285.)
    } else if matches!(v["type"].as_str(), Some("generate" | "video-generate")) {
        generation_y(d) + 64.
    } else {
        k.height
    };
    let scale = if section { 1. } else { NODE_SCALE };
    Rect::from_min_size(
        egui::pos2(
            v["position"]["x"].as_f64().unwrap_or(0.) as f32,
            v["position"]["y"].as_f64().unwrap_or(0.) as f32,
        ),
        egui::vec2(w.max(20.), h.max(20.)) * scale,
    )
}
fn parents(graph: &Value) -> HashMap<&str, Vec<&str>> {
    let mut m = HashMap::<&str, Vec<&str>>::new();
    for e in graph["edges"].as_array().into_iter().flatten() {
        if let (Some(t), Some(s)) = (e["target"].as_str(), e["source"].as_str()) {
            m.entry(t).or_default().push(s);
        }
    }
    m
}
fn ancestry<'a>(id: &'a str, map: &HashMap<&'a str, Vec<&'a str>>) -> HashSet<&'a str> {
    let mut seen = HashSet::new();
    let mut stack = vec![id];
    while let Some(x) = stack.pop() {
        if seen.insert(x) {
            if let Some(inputs) = map.get(x) {
                stack.extend(inputs);
            }
        }
    }
    seen
}
pub fn upstream(id: &str, graph: &Value) -> HashSet<String> {
    ancestry(id, &parents(graph))
        .into_iter()
        .map(str::to_owned)
        .collect()
}
pub fn make_nodes(g: &Value, jobs: &Value) -> Vec<Node> {
    let map = parents(g);
    let by_id: HashMap<_, _> = g["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| Some((n["id"].as_str()?, n)))
        .collect();
    let mut by_node = HashMap::<&str, Vec<(usize, &Value)>>::new();
    for (i, j) in jobs.as_array().into_iter().flatten().enumerate() {
        if let Some(k) = j["nodeId"].as_str() {
            by_node.entry(k).or_default().push((i, j));
        }
    }
    let mut nodes = vec![];
    for n in g["nodes"].as_array().into_iter().flatten() {
        let id = n["id"].as_str().unwrap_or("");
        let ty = n["type"].as_str().unwrap_or("output");
        let d = &n["data"];
        let relevant: Vec<&Value> = match ty {
            "output" | "video-output" => {
                // Stop at the first producer on each path; earlier references are not takes.
                let mut sources = HashSet::new();
                let mut stack = vec![id];
                let mut visited = HashSet::new();
                while let Some(next) = stack.pop() {
                    if !visited.insert(next) {
                        continue;
                    }
                    if by_id.get(next).is_some_and(|v| {
                        matches!(v["type"].as_str(), Some("generate" | "video-generate"))
                    }) {
                        sources.insert(next);
                    } else if let Some(parents) = map.get(next) {
                        stack.extend(parents.iter().copied());
                    }
                }
                let mut ordered: Vec<_> = sources
                    .iter()
                    .flat_map(|k| by_node.get(k).into_iter().flatten())
                    .collect();
                ordered.sort_unstable_by_key(|x| x.0);
                ordered.into_iter().map(|x| x.1).collect()
            }
            "prompt-set" => jobs
                .as_array()
                .into_iter()
                .flatten()
                .filter(|j| j["nodeId"] == id || j["promptSet"]["nodeId"] == id)
                .collect(),
            _ => by_node.get(id).into_iter().flatten().map(|x| x.1).collect(),
        };
        let failed = relevant.iter().any(|j| j["status"] == "failed");
        let running = relevant.iter().any(|j| {
            matches!(
                j["status"].as_str(),
                Some("running" | "queued" | "retrying")
            )
        });
        let is_video = matches!(ty, "video-output" | "video-generate");
        let mut media: Vec<String> = relevant
            .iter()
            .filter(|j| {
                j["status"] == "completed"
                    && (j["kind"] == "video") == is_video
                    && j["kind"] != "text"
            })
            .filter_map(|j| j["output"].as_str().map(str::to_owned))
            .collect();
        if ty == "video" {
            media = d["videos"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect();
        }
        if ty == "image" {
            media = d["images"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect();
        }
        if media.is_empty() {
            if let Some(p) = d["preview"].as_str() {
                media.push(p.into());
            }
        }
        let media_count = media.len();
        if matches!(ty, "generate" | "video-generate") {
            media.clear();
        } else if matches!(ty, "output" | "video-output") && media.len() > 1 {
            media = media.split_off(media.len() - 1);
        }
        media.truncate(4);
        let mut scene_status = HashMap::new();
        if ty == "prompt-set" {
            for item in d["prompts"].as_array().into_iter().flatten() {
                let item_id = item["id"].as_str().unwrap_or("");
                let js: Vec<_> = relevant
                    .iter()
                    .filter(|j| j["promptSet"]["itemId"] == item_id)
                    .collect();
                let status = if item["enabled"] == false {
                    "Excluded"
                } else if js.is_empty() {
                    "Not run"
                } else if js.iter().any(|j| j["status"] == "running") {
                    "Generating"
                } else if js.iter().any(|j| j["status"] == "queued") {
                    "Queued"
                } else if js.iter().any(|j| j["status"] == "failed") {
                    "Failed"
                } else if js.iter().all(|j| j["status"] == "completed") {
                    "Complete"
                } else {
                    "Stopped"
                };
                scene_status.insert(item_id.to_owned(), status.to_owned());
            }
        }
        let result_text = if matches!(ty, "generate" | "video-generate") {
            let mut prompts: Vec<_> = map
                .get(id)
                .into_iter()
                .flatten()
                .filter_map(|k| {
                    by_id
                        .get(k)
                        .filter(|n| n["type"] == "prompt")
                        .and_then(|n| n["data"]["text"].as_str())
                })
                .collect();
            if let Some(t) = d["text"].as_str() {
                prompts.push(t);
            }
            prompts.join(" ")
        } else {
            relevant
                .iter()
                .rev()
                .find_map(|j| j["resultText"].as_str())
                .unwrap_or("")
                .to_owned()
        };
        let mut rect = rect_of(n);
        if matches!(ty, "output" | "video-output") && (1..=2).contains(&media_count) {
            rect.max.y -= 148. * NODE_SCALE;
        }
        nodes.push(Node {
            id: id.into(),
            ty: ty.into(),
            rect,
            title: d["label"].as_str().unwrap_or(kind(ty).name).into(),
            data: d.clone(),
            media,
            media_count,
            result_text,
            scene_status,
            running,
            failed,
        });
    }
    nodes
}
pub fn socket(n: &Node, p: Port) -> Pos2 {
    egui::pos2(
        if p.out { n.rect.right() } else { n.rect.left() },
        n.rect.top() + p.y * NODE_SCALE,
    )
}
pub fn edges(nodes: &[Node], g: &Value) -> Vec<Edge> {
    let map: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    g["edges"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let a = map.get(e["source"].as_str()?)?;
            let b = map.get(e["target"].as_str()?)?;
            let out = kind(&a.ty)
                .ports
                .iter()
                .copied()
                .find(|p| p.out && e["sourceHandle"].as_str().map_or(true, |s| s == p.ty))
                .or_else(|| kind(&a.ty).ports.iter().copied().find(|p| p.out))?;
            let handle = e["targetHandle"].as_str().unwrap_or(out.ty);
            let input = kind(&b.ty)
                .ports
                .iter()
                .copied()
                .find(|p| !p.out && p.ty == handle);
            // Lineage ("made from") edges have no socket: draw them into the card's left side.
            let (end, ty) = match input {
                Some(input) => (socket(b, input), out.ty),
                None if handle == "lineage" => (
                    egui::pos2(
                        b.rect.left(),
                        b.rect.top() + 156_f32.min(b.rect.height() / 2.),
                    ),
                    "lineage",
                ),
                None => return None,
            };
            Some(Edge {
                id: e["id"].as_str()?.into(),
                source: a.id.clone(),
                target: b.id.clone(),
                a: socket(a, out),
                b: end,
                ty: ty.into(),
                emphasis: 0,
            })
        })
        .collect()
}
pub fn geometry(nodes: &[Node], edges: &[Edge], selected: &HashSet<String>) -> Geometry {
    let mut g = Geometry::default();
    for n in nodes {
        let k = kind(&n.ty);
        let r = n.rect;
        let s = n.ty == "section";
        // Neutral borders like the web canvas (kind colour stays for the minimap/icons).
        let _ = k.color;
        let c = if n.failed {
            [238, 92, 92]
        } else if s {
            [120, 122, 126]
        } else {
            [74, 76, 76]
        };
        // Highlight mode (shader params.z): 1 selected (animated gradient, strongest glow),
        // 2 running (amber pulse), 3 picked (soft green). Running takes priority.
        let mode = if n.running {
            2.
        } else if selected.contains(&n.id) {
            1.
        } else if !s && n.data["picked"] == true {
            3.
        } else {
            0.
        };
        let x = Instance {
            rect: [r.left(), r.top(), r.width(), r.height()],
            color: [
                c[0] as f32 / 255.,
                c[1] as f32 / 255.,
                c[2] as f32 / 255.,
                1.,
            ],
            meta: [
                if s { 18. } else { 9. },
                match (s, mode > 0.) {
                    (true, true) => 8.,
                    (true, false) => 4.,
                    (false, true) => 2.,
                    (false, false) => 1.,
                },
                mode,
                if s { 1. } else { 0. },
            ],
        };
        if s {
            g.sections.push(x)
        } else {
            g.cards.push(x)
        }
    }
    for e in edges {
        let near = selected.contains(&e.source) || selected.contains(&e.target);
        g.edges.push(Instance {
            rect: [e.a.x, e.a.y, e.b.x, e.b.y],
            color: edge_color(e),
            meta: [
                if e.ty == "text" { 7. } else { 9. },
                e.emphasis as f32,
                // Stable per-edge phase seed (from the id) so dots don't jump while nodes are dragged.
                {
                    let h =
                        e.id.bytes()
                            .fold(2166136261_u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
                    0.001 + (h % 9973) as f32 / 9973.
                },
                // Wire touches a selected node: drawn a bit brighter (no gradient).
                if near { 1. } else { 0. },
            ],
        })
    }
    g
}
pub fn edge_color(e: &Edge) -> [f32; 4] {
    if e.emphasis > 0 {
        [1., 1., 1., 1.]
    } else if e.ty == "lineage" {
        [0.58, 0.6, 0.62, 1.]
    } else {
        [0.82, 0.83, 0.85, 1.]
    }
}
#[derive(Clone, Copy)]
pub struct Camera {
    pub offset: Vec2,
    pub zoom: f32,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            offset: Vec2::ZERO,
            zoom: 1.,
        }
    }
}
impl Camera {
    pub fn screen(&self, p: Pos2, origin: Pos2) -> Pos2 {
        origin + self.offset + p.to_vec2() * self.zoom
    }
    pub fn world(&self, p: Pos2, origin: Pos2) -> Pos2 {
        ((p - origin - self.offset) / self.zoom).to_pos2()
    }
    pub fn rect(&self, r: Rect, origin: Pos2) -> Rect {
        Rect::from_min_max(self.screen(r.min, origin), self.screen(r.max, origin))
    }
    pub fn zoom_at(&mut self, screen: Pos2, origin: Pos2, factor: f32) {
        let world = self.world(screen, origin);
        self.zoom = (self.zoom * factor).clamp(0.01, 5.);
        self.offset = screen - origin - world.to_vec2() * self.zoom;
    }
    pub fn fit(&mut self, nodes: &[Node], view: Rect) {
        let r = nodes.iter().map(|n| n.rect).reduce(|a, b| a.union(b));
        if let Some(r) = r {
            self.zoom = ((view.width() - 150.).max(20.) / r.width().max(1.))
                .min((view.height() - 130.).max(20.) / r.height().max(1.))
                .clamp(0.01, 1.);
            self.offset = view.size() * 0.5 - r.center().to_vec2() * self.zoom;
        }
    }
}
// Move cached scene instances without reparsing node data, jobs or topology.
pub fn move_cached(
    nodes: &mut [Node],
    edges: &mut [Edge],
    scene: &mut Geometry,
    initial: &[(String, Pos2)],
    delta: Vec2,
) -> bool {
    let targets: HashMap<&str, Pos2> = initial
        .iter()
        .map(|(id, p)| (id.as_str(), *p + delta))
        .collect();
    let mut moved = HashMap::new();
    let (mut ci, mut si) = (0, 0);
    for n in nodes {
        let instance = if n.ty == "section" {
            let i = si;
            si += 1;
            &mut scene.sections[i]
        } else {
            let i = ci;
            ci += 1;
            &mut scene.cards[i]
        };
        if let Some(p) = targets.get(n.id.as_str()) {
            let d = *p - n.rect.min;
            if d != Vec2::ZERO {
                n.rect = n.rect.translate(d);
                instance.rect[0] = p.x;
                instance.rect[1] = p.y;
                moved.insert(n.id.clone(), d);
            }
        }
    }
    if moved.is_empty() {
        return false;
    }
    for (e, instance) in edges.iter_mut().zip(scene.edges.iter_mut()) {
        if let Some(d) = moved.get(&e.source) {
            e.a += *d;
        }
        if let Some(d) = moved.get(&e.target) {
            e.b += *d;
        }
        instance.rect = [e.a.x, e.a.y, e.b.x, e.b.y];
    }
    true
}
pub fn bezier(a: Pos2, b: Pos2, t: f32) -> Pos2 {
    let dx = b.x - a.x;
    let h = (0.5 * dx.abs())
        .max((0.25 * (b.y - a.y).abs()).min(220.))
        .max(50.);
    let c = a + egui::vec2(h, 0.);
    let d = b - egui::vec2(h, 0.);
    let s = 1. - t;
    (a.to_vec2() * s * s * s
        + c.to_vec2() * 3. * s * s * t
        + d.to_vec2() * 3. * s * t * t
        + b.to_vec2() * t * t * t)
        .to_pos2()
}
pub fn edge_distance(e: &Edge, p: Pos2) -> f32 {
    let mut best = f32::INFINITY;
    let mut a = e.a;
    for i in 1..=32 {
        let b = bezier(e.a, e.b, i as f32 / 32.);
        let d = b - a;
        let t = ((p - a).dot(d) / d.length_sq().max(0.00001)).clamp(0., 1.);
        best = best.min(p.distance(a + d * t));
        a = b;
    }
    best
}
pub fn new_node(ty: &str, p: Pos2) -> Value {
    let k = kind(ty);
    let mut data = json!({"label":k.name});
    match ty {
        "image" => data["images"] = json!([]),
        "prompt" | "template" | "prompt-generate" => data["text"] = json!(""),
        "variations" => data["lines"] = json!(""),
        "prompt-set" => data["prompts"] = json!([]),
        "dataset" => data["records"] = json!([]),
        "section" => {
            data["width"] = json!(1200);
            data["height"] = json!(650);
        }
        "generate" | "video-generate" => {
            data["count"] = json!(1);
            data["ratio"] = json!("1:1");
        }
        _ => {}
    }
    json!({"id":uuid::Uuid::new_v4().to_string(),"type":ty,"position":{"x":p.x,"y":p.y},"data":data})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn anchored_zoom() {
        let mut c = Camera::default();
        let p = egui::pos2(300., 100.);
        let o = egui::pos2(40., 20.);
        let w = c.world(p, o);
        c.zoom_at(p, o, 1.2);
        assert!(c.world(p, o).distance(w) < 0.001);
    }
    #[test]
    fn graph_types() {
        assert_eq!(TYPES.len(), 14);
        assert_eq!(kind("generate").ports[2].y, 123.);
    }
}

pub fn benchmark(n: usize) -> Value {
    let mut g = json!({"id":"benchmark-local","revision":0,"name":format!("Canvas benchmark ({n} nodes)"),"nodes":[],"edges":[]});
    let mut nodes = vec![];
    let mut edges = vec![];
    for i in 0..n {
        let ty = ["prompt", "generate", "output"][i % 3];
        let x = (i % 12) as f32 * 380.;
        let y = (i / 12) as f32 * 510.;
        let mut v = new_node(ty, egui::pos2(x, y));
        v["id"] = json!(format!("bench-{i}"));
        if ty == "prompt" {
            v["data"]["text"]=json!("A tiny astronaut waves, then returns to its starting pose. Fixed camera, consistent character, seamless loop, no text.");
        }
        if i % 3 != 0 {
            let socket = if i % 3 == 1 { "text" } else { "image" };
            edges.push(json!({"id":format!("edge-{i}"),"source":format!("bench-{}",i-1),"target":format!("bench-{i}"),"sourceHandle":socket,"targetHandle":socket}));
        }
        nodes.push(v);
    }
    g["nodes"] = json!(nodes);
    g["edges"] = json!(edges);
    g
}

#[cfg(test)]
mod motion_tests {
    use super::*;
    #[test]
    fn move_only_connected_endpoints() {
        let g = benchmark(6);
        let mut n = make_nodes(&g, &json!([]));
        let mut e = edges(&n, &g);
        let mut scene = geometry(&n, &e, &HashSet::new());
        let old = e[0].a;
        let other = e[2].a;
        let start = n[0].rect.min;
        let initial = vec![(n[0].id.clone(), start)];
        assert!(move_cached(
            &mut n,
            &mut e,
            &mut scene,
            &initial,
            egui::vec2(20., 10.)
        ));
        assert_eq!(e[0].a, old + egui::vec2(20., 10.));
        assert_eq!(e[2].a, other);
        assert_eq!(scene.cards[0].rect[0], start.x + 20.);
        assert!(!move_cached(
            &mut n,
            &mut e,
            &mut scene,
            &initial,
            egui::vec2(20., 10.)
        ));
    }
    #[test]
    fn edge_hit_distance() {
        let e = Edge {
            id: "a".into(),
            source: "s".into(),
            target: "t".into(),
            a: egui::pos2(0., 0.),
            b: egui::pos2(100., 0.),
            ty: "text".into(),
            emphasis: 0,
        };
        assert!(edge_distance(&e, egui::pos2(50., 0.)) < 0.001);
        assert!((edge_distance(&e, egui::pos2(50., 20.)) - 20.).abs() < 0.001);
    }
}
#[cfg(test)]
mod production_tests {
    use super::*;
    #[test]
    fn output_shows_only_its_producer() {
        let mut g = benchmark(6);
        g["edges"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"ref","source":"bench-2","target":"bench-4","targetHandle":"image"}));
        let jobs = json!([{"nodeId":"bench-1","kind":"image","status":"completed","output":"a"},{"nodeId":"bench-4","kind":"image","status":"completed","output":"b"}]);
        let nodes = make_nodes(&g, &jobs);
        assert!(nodes[1].media.is_empty());
        assert!(nodes[4].media.is_empty());
        assert_eq!(nodes[2].media, ["a"]);
        assert_eq!(nodes[5].media, ["b"]);
        assert!(nodes[1].rect.height() < 260.);
    }
    #[test]
    fn running_and_selected() {
        let nodes = make_nodes(
            &benchmark(3),
            &json!([{"nodeId":"bench-1","status":"running"}]),
        );
        let scene = geometry(&nodes, &[], &HashSet::from(["bench-1".to_string()]));
        assert_eq!(scene.cards[1].meta[2], 2.);
    }
}
