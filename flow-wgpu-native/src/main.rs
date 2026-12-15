#![recursion_limit = "256"]
mod agent;
mod api;
mod backend;
mod cards;
mod desk;
mod editor;
mod gpu;
mod graph;
mod media;
mod model;
mod player;
mod spatial;
mod studio;
mod sync;
mod usage;
mod viewer;
use backend::{Cmd, Event};
use cards::gray;
use eframe::egui::{self, Align2, Color32, FontId, Id, PointerButton, Pos2, Rect, Stroke, Vec2};
use graph::{Camera, Node, Port};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};
#[derive(PartialEq, Eq, Clone, Copy)]
enum Panel {
    Files,
    Add,
    Properties,
    Agent,
    Runs,
    Gallery,
}
enum Gesture {
    Pan {
        last: Pos2,
    },
    Select {
        start: Pos2,
        end: Pos2,
    },
    Move {
        start: Pos2,
        initial: Vec<(String, Pos2)>,
        changed: bool,
    },
    Connect {
        node: String,
        port: Port,
        from: Pos2,
        to: Pos2,
    },
}
struct App {
    spatial: spatial::Index,
    studio: studio::Studio,
    project_filter: Option<String>,
    backend: backend::Backend,
    graph: Value,
    exists: bool,
    dirty: bool,
    busy: bool,
    conflict: Option<Value>,
    list: Vec<Value>,
    schema: Value,
    jobs: Value,
    nodes: Vec<Node>,
    edges: Vec<graph::Edge>,
    scene: Arc<gpu::Geometry>,
    revision: u64,
    selection: HashSet<String>,
    camera: Camera,
    view: Rect,
    fit_pending: bool,
    gesture: Option<Gesture>,
    panel: Option<Panel>,
    icons: cards::Icons,
    media: media::Cache,
    history: Vec<Value>,
    redo: Vec<Value>,
    status: String,
    plan: Option<Value>,
    run_confirm: bool,
    agent_idx: usize,
    agent_job: Option<agent::Job>,
    sessions: HashMap<(String, usize), String>,
    chat: Vec<(String, String)>,
    prompt: String,
    animations: bool,
    last_motion: Instant,
    origin: String,
    root: String,
    filter: String,
    edit_json: String,
    edit_target: Option<String>,
    bench: bool,
    frame_ms: f32,
    last_frame: Instant,
    demo: bool,
    preview: Option<String>,
    /// Preview viewer: None = fit to window, Some(scale) = screen px per image px.
    preview_zoom: Option<f32>,
    preview_pan: egui::Vec2,
    preview_last: String,
    player: Option<player::Player>,
    plan_options: Value,
    upload: Option<(String, String)>,
    motion_time: f32,
    pure_black: bool,
    frame_samples: std::collections::VecDeque<f32>,
    edge_hover: Option<String>,
    edge_selected: Option<String>,
    defer_results: bool,
    gallery_scope: Option<String>,
    editor: Option<editor::Draft>,
    providers: Value,
    run_history: Value,
    remaining: Value,
    run_action: Option<(String, String, Option<String>)>,
    history_poll: Instant,
    minimap_cache: Option<(u64, Rect)>,
    usage: usage::Usage,
    picker: bool,
    picker_filter: String,
    picker_switch: Option<String>,
    prompt_view: Option<String>,
    run_node: Option<String>,
    dirty_since: Option<Instant>,
    /// Node positions as last synced with the server: a local position that still equals its
    /// base was not moved by the user, so a remote relayout may replace it.
    base: Value,
    pending_remote: Option<Value>,
    next_file: Option<String>,
    saving: Option<Value>,
    planned: Option<Value>,
    desk: desk::Desk,
    viewer: viewer::Viewer,
    auto_opened: bool,
    hand_mode: bool,
    rail_collapsed: bool,

    harness_open: bool,
    harness_details: HashSet<String>,
}
impl App {
    fn new(cc: &eframe::CreationContext<'_>, origin: String, root: String, demo: bool) -> Self {
        gpu::init(cc);
        let ctx = &cc.egui_ctx;
        let mut fonts = egui::FontDefinitions::default();
        {
            let bytes = include_bytes!("../assets/Figtree.ttf").to_vec();
            fonts.font_data.insert(
                "Figtree".into(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "Figtree".into());
        }
        // Fallback with full Vietnamese coverage (Figtree lacks ầ, ữ, ộ…).
        for path in [
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/TTF/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        ] {
            if let Ok(bytes) = std::fs::read(path) {
                fonts.font_data.insert(
                    "NotoSans".into(),
                    Arc::new(egui::FontData::from_owned(bytes)),
                );
                for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                    fonts
                        .families
                        .entry(fam)
                        .or_default()
                        .push("NotoSans".into());
                }
                break;
            }
        }
        ctx.set_fonts(fonts);
        let mut v = egui::Visuals::dark();
        v.panel_fill = gray(10);
        v.window_fill = gray(17);
        v.extreme_bg_color = gray(13);
        v.widgets.inactive.bg_fill = gray(27);
        v.widgets.hovered.bg_fill = gray(42);
        v.widgets.active.bg_fill = gray(53);
        v.selection.bg_fill = gray(55);
        ctx.set_visuals(v);
        let api = api::Api::new(&origin).expect("Loopback HTTP origin required");
        let studio = studio::Studio::new(api.clone(), ctx.clone(), demo);
        let backend = if demo {
            backend::Backend::offline()
        } else {
            backend::Backend::new(api, ctx.clone())
        };
        let _ = backend.tx.send(Cmd::List);
        let mut app = Self {
            spatial: spatial::Index::default(),
            studio,
            project_filter: None,
            backend,
            graph: if demo {
                serde_json::from_str::<Value>(include_str!("../assets/demo.json")).unwrap()
                    ["workflow"]
                    .clone()
            } else {
                model::blank()
            },
            exists: false,
            dirty: false,
            busy: false,
            conflict: None,
            list: vec![],
            schema: Value::Null,
            jobs: json!([]),
            nodes: vec![],
            edges: vec![],
            scene: Arc::new(gpu::Geometry::default()),
            revision: 0,
            selection: HashSet::new(),
            camera: Camera::default(),
            view: Rect::NOTHING,
            fit_pending: true,
            gesture: None,
            panel: if demo { None } else { Some(Panel::Files) },
            icons: cards::Icons::new(ctx),
            media: media::Cache::new(ctx.clone(), origin.clone()),
            history: vec![],
            redo: vec![],
            status: if demo {
                "Local source demo (not saved)".into()
            } else {
                "Connecting to Flow…".into()
            },
            plan: None,
            run_confirm: false,
            agent_idx: 0,
            agent_job: None,
            sessions: HashMap::new(),
            chat: vec![],
            prompt: String::new(),
            animations: false,
            last_motion: Instant::now() - Duration::from_secs(5),
            origin,
            root,
            filter: String::new(),
            edit_json: String::new(),
            edit_target: None,
            bench: false,
            frame_ms: 0.,
            last_frame: Instant::now(),
            demo,
            preview: None,
            preview_zoom: None,
            preview_pan: egui::Vec2::ZERO,
            preview_last: String::new(),
            player: None,
            plan_options: json!({}),
            upload: None,
            motion_time: 0.,
            pure_black: false,
            frame_samples: std::collections::VecDeque::new(),
            edge_hover: None,
            edge_selected: None,
            defer_results: false,
            gallery_scope: None,
            editor: None,
            providers: json!([]),
            run_history: json!([]),
            remaining: Value::Null,
            run_action: None,
            history_poll: Instant::now() - Duration::from_secs(10),
            minimap_cache: None,
            usage: usage::Usage::new(ctx.clone(), demo),
            picker: false,
            picker_filter: String::new(),
            picker_switch: None,
            prompt_view: None,
            run_node: None,
            dirty_since: None,
            base: Value::Null,
            pending_remote: None,
            next_file: None,
            saving: None,
            planned: None,
            desk: Default::default(),
            viewer: Default::default(),
            auto_opened: false,
            hand_mode: false,
            rail_collapsed: false,

            harness_open: false,
            harness_details: HashSet::new(),
        };
        if let Some(n) = std::env::args()
            .skip_while(|a| a != "--bench")
            .nth(1)
            .and_then(|a| a.parse::<usize>().ok())
        {
            app.graph = graph::benchmark(n.clamp(3, 2000));
            app.bench = true;
        }
        app.rebuild();
        app
    }
    fn id(&self) -> &str {
        self.graph["id"].as_str().unwrap_or("")
    }
    fn rebuild(&mut self) {
        self.nodes = graph::make_nodes(&self.graph, &self.jobs);
        self.desk.load(
            self.graph["id"].as_str().unwrap_or("demo"),
            &self.nodes,
            self.demo,
        );
        self.desk.visibility(&self.nodes);
        self.edges = graph::edges(&self.nodes, &self.graph);
        self.spatial.rebuild(&self.nodes);
        self.refresh_scene();
    }
    fn refresh_scene(&mut self) {
        for e in &mut self.edges {
            e.emphasis = Self::wire(&self.selection, &self.edge_selected, e);
        }
        let mut scene = graph::geometry(&self.nodes, &self.edges, &self.selection);
        let (mut si, mut ci) = (0, 0);
        for n in &self.nodes {
            let inst = if n.ty == "section" {
                si += 1;
                &mut scene.sections[si - 1]
            } else {
                ci += 1;
                &mut scene.cards[ci - 1]
            };
            if self.desk.hidden.contains(&n.id) {
                inst.meta[2] = -1.;
            }
        }
        for (e, wire) in scene.edges.iter_mut().zip(&self.edges) {
            if self.desk.hidden.contains(&wire.source)
                || self.desk.hidden.contains(&wire.target)
                || self.desk.hide
                || (self.desk.only && e.meta[1] < 1.5)
            {
                e.meta[1] = -1.;
            }
        }
        self.scene = Arc::new(scene);
        self.revision = self.revision.wrapping_add(1);
    }
    fn wire(sel: &HashSet<String>, selected: &Option<String>, e: &graph::Edge) -> u8 {
        if selected.as_ref() == Some(&e.id) || sel.contains(&e.source) || sel.contains(&e.target) {
            2
        } else {
            0
        }
    }
    fn refresh_edge_styles(&mut self) {
        if self.desk.only || self.desk.hide || !self.desk.hidden.is_empty() {
            self.refresh_scene();
            return;
        }
        let scene = Arc::make_mut(&mut self.scene);
        let mut changed = false;
        for (e, i) in self.edges.iter_mut().zip(scene.edges.iter_mut()) {
            let level = Self::wire(&self.selection, &self.edge_selected, e);
            if e.emphasis != level {
                e.emphasis = level;
                i.color = graph::edge_color(e);
                i.meta[1] = level as f32;
                changed = true;
            }
        }
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
    }
    fn checkpoint(&mut self) {
        self.history.push(self.graph.clone());
        if self.history.len() > 40 {
            self.history.remove(0);
        }
        self.redo.clear();
    }
    fn changed(&mut self) {
        self.desk.after_save = None;
        self.dirty = true;
        self.dirty_since = Some(Instant::now());
        self.plan = None;
        self.rebuild();
    }
    fn open(&mut self, g: Value, exists: bool, fit: bool) {
        self.base = g.clone();
        self.pending_remote = None;
        self.preview = None;
        self.desk.reset();
        self.graph = g;
        self.chat.clear();
        self.prompt.clear();
        self.demo = false;
        self.exists = exists;
        self.dirty = false;
        self.conflict = None;
        self.plan = None;
        self.planned = None;
        self.run_confirm = false;
        self.jobs = json!([]);
        self.selection.clear();
        self.edge_hover = None;
        self.edge_selected = None;
        self.gallery_scope = None;
        self.history.clear();
        self.redo.clear();
        self.edit_target = None;
        self.rebuild();
        self.fit_pending = fit;
    }
    fn switch(&mut self, p: Panel) {
        self.panel = if self.panel == Some(p) { None } else { Some(p) };
        self.filter.clear();
        if self.panel == Some(Panel::Runs) {
            self.history_poll = Instant::now() - Duration::from_secs(10);
        }
    }
    fn save(&mut self) {
        if self.demo {
            self.status = "Demo/benchmark is read-only to the backend".into();
            return;
        }
        if self.busy
            || self.conflict.is_some()
            || matches!(self.gesture, Some(Gesture::Move { .. }))
        {
            return;
        }
        self.busy = true;
        if self.graph["nodes"]
            .as_array()
            .is_none_or(|v| v.len() > 1000)
        {
            self.busy = false;
            self.status = "Maximum 1000 nodes".into();
            return;
        }
        self.backup_draft();
        self.saving = Some(self.graph.clone());
        self.status = "Saving…".into();
        let _ = self
            .backend
            .tx
            .send(Cmd::Save(self.graph.clone(), self.exists));
    }
    fn review_remaining(&self, ui: &mut egui::Ui, id: &str) -> bool {
        if self.remaining["id"] != id {
            ui.label("Đang tải dự toán. Nếu không tải được, hãy kiểm tra backend.");
            return false;
        }
        if self.remaining["total"] == 0 {
            ui.label("Không có job chờ chạy lại.");
            return true;
        }
        match self.plan_price(&self.remaining) {
            Some(Some(c)) => {
                ui.label(format!(
                    "{} job còn lại • ~{} credit",
                    self.remaining["total"],
                    fmt_credits(c)
                ));
                c.is_finite()
                    && c >= 0.
                    && self
                        .usage
                        .snapshot()
                        .and_then(|v| v["higgsfield"]["credits"].as_f64())
                        .is_none_or(|b| c <= b)
            }
            Some(None) => {
                ui.label("Không xác định được giá.");
                false
            }
            None => {
                ui.spinner();
                false
            }
        }
    }
    fn plan_price(&self, plan: &Value) -> Option<Option<f64>> {
        let Some(modes) = plan["pricing"].as_array() else {
            return Some(None);
        };
        let mut sum = 0.;
        let mut total = 0;
        for m in modes {
            let Some(id) = m["nodeId"].as_str() else {
                return Some(None);
            };
            let count = m["count"].as_u64().unwrap_or(0);
            total += count;
            let mut data = m.clone();
            data["count"] = json!(1);
            match m["providerId"].as_str() {
                Some("codex") if m["kind"] == "image" => {}
                Some("claude-code") if m["kind"] == "text" => {}
                Some("higgsfield-image" | "higgsfield-video") => {
                    let Some(price) = self.usage.estimate(id, &data)? else {
                        return Some(None);
                    };
                    sum += price * count as f64;
                }
                _ => return Some(None),
            }
        }
        if total == 0 || Some(total) != plan["total"].as_u64() {
            return Some(None);
        }
        Some(Some(sum))
    }
    fn plan_node(&mut self, options: Value) {
        if self.dirty {
            self.desk.after_save = Some(options);
            self.save();
            return;
        }
        if self.demo || self.busy || matches!(self.gesture, Some(Gesture::Move { .. })) {
            return;
        }
        self.busy = true;
        self.plan = None;
        self.usage.refresh();
        self.planned = Some(self.graph.clone());
        self.plan_options = options.clone();
        self.status = "Planning…".into();
        let _ = self.backend.tx.send(Cmd::Plan(self.graph.clone(), options));
    }
    fn undo(&mut self) {
        if !self.busy {
            if let Some(g) = self.history.pop() {
                self.redo.push(self.graph.clone());
                let rev = self.graph["revision"].clone();
                self.graph = g;
                self.graph["revision"] = rev;
                self.selection.clear();
                self.changed();
            }
        }
    }
    fn redo(&mut self) {
        if !self.busy {
            if let Some(g) = self.redo.pop() {
                self.history.push(self.graph.clone());
                let rev = self.graph["revision"].clone();
                self.graph = g;
                self.graph["revision"] = rev;
                self.selection.clear();
                self.changed();
            }
        }
    }
    fn delete_selected(&mut self) {
        if self.busy {
            return;
        }
        if let Some(id) = self.edge_selected.take() {
            self.checkpoint();
            if let Some(es) = self.graph["edges"].as_array_mut() {
                es.retain(|e| e["id"] != id.as_str());
            }
            self.edge_hover = None;
            self.changed();
            return;
        }
        if self
            .selection
            .iter()
            .any(|id| self.desk.locked.contains(id))
        {
            self.status = "Unlock selection first".into();
            return;
        }
        if self.selection.is_empty() {
            return;
        }
        self.checkpoint();
        let s = &self.selection;
        if let Some(n) = self.graph["nodes"].as_array_mut() {
            n.retain(|n| !s.contains(n["id"].as_str().unwrap_or("")));
        }
        if let Some(e) = self.graph["edges"].as_array_mut() {
            e.retain(|e| {
                !s.contains(e["source"].as_str().unwrap_or(""))
                    && !s.contains(e["target"].as_str().unwrap_or(""))
            });
        }
        self.selection.clear();
        self.changed();
    }
    fn add(&mut self, ty: &str) {
        let pair = matches!(ty, "generate" | "video-generate");
        if self.nodes.len() + 1 + usize::from(pair) > 1000 {
            self.status = "Đã đạt 1.000 node".into();
            return;
        }
        if self.busy {
            return;
        }
        self.checkpoint();
        let p = self.camera.world(self.view.center(), self.view.min);
        let mut n = graph::new_node(ty, p);
        if ty == "generate" {
            n["data"]["providerId"] = json!("codex");
        } else if ty == "prompt-generate" {
            n["data"]["providerId"] = json!("claude-code");
        }
        if pair {
            let video = ty == "video-generate";
            let output = graph::new_node(
                if video { "video-output" } else { "output" },
                p + egui::vec2(435., 0.),
            );
            let handle = if video { "video" } else { "image" };
            let edge = json!({"id":uuid::Uuid::new_v4().to_string(),"source":n["id"],"target":output["id"],"sourceHandle":handle,"targetHandle":handle});
            self.graph["edges"].as_array_mut().unwrap().push(edge);
            self.graph["nodes"].as_array_mut().unwrap().push(output);
        }
        self.selection = HashSet::from([n["id"].as_str().unwrap_or("").to_owned()]);
        if let Some(a) = self.graph["nodes"].as_array_mut() {
            a.push(n);
        }
        self.changed();
    }
    fn receive(&mut self) {
        if !self.busy && self.gesture.is_none() && self.conflict.is_none() {
            if let Some(v) = self.pending_remote.take() {
                self.remote(v);
            }
        }
        while let Ok(e) = self.backend.rx.try_recv() {
            match e {
                Event::List(v) => {
                    self.list = model::rows(&v);
                    if !self.exists && !self.demo && !self.busy && !self.auto_opened {
                        self.auto_opened = true;
                        let last =
                            std::fs::read_to_string(last_workflow_file()).unwrap_or_default();
                        let last = last.trim();
                        if !last.is_empty() && self.list.iter().any(|w| w["id"] == last) {
                            self.switch_workflow(last.to_owned(), false);
                        } else {
                            self.picker = true;
                        }
                    }
                    if self.status.starts_with("Connecting") {
                        self.status = "Connected".into();
                    }
                }
                Event::Schema(v) => self.schema = v,
                Event::Providers(v) => self.providers = v,
                Event::Remaining(v) => self.remaining = v,
                Event::RunHistory(v) => self.run_history = v,
                Event::ActionDone => {
                    self.busy = false;
                    self.status = "Run updated".into();
                    let _ = self.backend.tx.send(Cmd::RunHistory);
                }
                Event::Graph(v) => {
                    self.busy = false;
                    if let Some(id) = v["id"].as_str() {
                        let f = last_workflow_file();
                        if let Some(dir) = f.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        let _ = std::fs::write(f, id);
                    }
                    self.open(v, true, true);
                    self.panel = None;
                    self.status = "Workflow loaded".into();
                }
                Event::Saved(v) => {
                    self.busy = false;
                    self.exists = true;
                    self.plan = None;
                    if let Some(sent) = self.saving.take() {
                        if self.graph != sent {
                            self.base = sent;
                            self.remote(v);
                            self.next_file = None;
                            continue;
                        }
                    }
                    self.base = v.clone();
                    self.graph = v;
                    self.clear_draft();
                    self.dirty = false;
                    self.dirty_since = None;
                    self.rebuild();
                    self.status = "Saved".into();
                    if let Some(id) = self.next_file.take() {
                        self.switch_workflow(id, false);
                    } else if let Some(o) = self.desk.after_save.take() {
                        self.plan_node(o);
                    }
                }
                Event::Remote(v) => self.remote(v),
                Event::Layout(v) => {
                    self.busy = false;
                    let g = &v["workflow"];
                    if g["id"] == self.graph["id"]
                        && g["revision"] == self.graph["revision"]
                        && !self.dirty
                        && self.pending_remote.is_none()
                        && g["nodes"].is_array()
                    {
                        self.checkpoint();
                        self.graph = g.clone();
                        self.changed();
                        self.fit_pending = true;
                        self.dirty_since = None;
                        self.status = "Preview layout • Ctrl+S lưu, Ctrl+Z hoàn tác".into();
                    } else {
                        self.status = "Workflow đã đổi, hãy thử lại".into();
                    }
                }
                Event::Results(id, v) => {
                    if id == self.id() {
                        self.jobs = v;
                        if matches!(self.gesture, Some(Gesture::Move { .. })) {
                            self.defer_results = true;
                        } else {
                            self.rebuild();
                        }
                    }
                }
                Event::Plan(v) => {
                    self.busy = false;
                    if self.planned.as_ref() != Some(&self.graph) {
                        self.status = "Workflow changed. Plan again.".into();
                        continue;
                    }
                    if v["revision"] != self.graph["revision"]
                        || v["workflowId"] != self.graph["id"]
                    {
                        self.status = "Plan no longer current".into();
                        continue;
                    }
                    self.plan = Some(v);
                    self.status = "Plan ready. Review before Run.".into();
                    if let Some(id) = self.plan_options["nodeId"].as_str() {
                        self.run_node = Some(id.to_owned());
                        self.run_confirm = true;
                    } else if self.plan_options["promptSet"].is_object() {
                        self.run_node = self.plan_options["promptSet"]["nodeId"]
                            .as_str()
                            .map(str::to_owned);
                        self.run_confirm = true;
                    }
                }
                Event::Run(v) => {
                    self.busy = false;
                    self.usage.refresh();
                    self.plan = None;
                    self.status = format!("Run submitted: {}", v["id"].as_str().unwrap_or(""));
                    self.panel = Some(Panel::Runs);
                }
                Event::Uploaded(id, assets) => {
                    self.busy = false;
                    let i = self.graph["nodes"]
                        .as_array()
                        .and_then(|ns| ns.iter().position(|n| n["id"] == id));
                    if let Some(i) = i {
                        let urls: Vec<Value> = assets
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|a| a.get("url").cloned())
                            .collect();
                        if !urls.is_empty() {
                            self.checkpoint();
                            let key = if self.graph["nodes"][i]["type"] == "video" {
                                "videos"
                            } else {
                                "images"
                            };
                            self.graph["nodes"][i]["data"][key] = json!(urls);
                            self.changed();
                            self.status = "Image uploaded; save workflow".into();
                        }
                    }
                }
                Event::Error(s) => {
                    self.next_file = None;
                    self.saving = None;
                    self.desk.after_save = None;
                    self.busy = false;
                    self.desk.error = Some(s.clone());
                    self.status = s;
                }
            }
        }
    }
    fn agent_send(&mut self, ctx: &egui::Context) {
        if self.agent_job.is_some() || self.prompt.trim().is_empty() || self.dirty || !self.exists {
            self.status = "Save the workflow before starting an agent.".into();
            return;
        }
        let user = std::mem::take(&mut self.prompt);
        let key = (self.id().to_owned(), self.agent_idx);
        let user = format!(
            "Project {}. Selected nodes {:?}. {}",
            self.graph["projectId"], self.selection, user
        );
        let prompt=format!("Control local Flow workflow {}, server {}. One project = one video = one workflow. Use Codex only for image generation. Use installed Flow CLI/MCP and skills. Inspect revision first. Do not edit application source or credentials. Do not execute paid generation unless explicitly requested.\nUser request:\n{}",key.0,self.origin,user);
        match agent::start(
            agent::AGENTS[self.agent_idx],
            self.sessions.get(&key).map(String::as_str),
            &prompt,
            &self.root,
            self.id(),
            self.graph["projectId"].as_str().unwrap_or(""),
            &self.origin,
        ) {
            Ok(job) => {
                self.chat.push(("You".into(), user));
                self.agent_job = Some(job);
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            Err(e) => self.status = e.to_string(),
        }
    }
    fn agent_drain(&mut self, ctx: &egui::Context) {
        let mut done = false;
        let key = (self.id().to_owned(), self.agent_idx);
        if let Some(j) = &self.agent_job {
            while let Ok(v) = j.events.try_recv() {
                let ty = v["type"].as_str().unwrap_or("");
                let text = v["text"].as_str().unwrap_or("").to_owned();
                match ty {
                    "session" => {
                        self.sessions.insert(key.clone(), text);
                    }
                    "done" => {
                        done = true;
                        self.chat.push((
                            "Status".into(),
                            if v["ok"] == true {
                                "Completed"
                            } else {
                                "Stopped / failed"
                            }
                            .into(),
                        ));
                    }
                    "delta" => {
                        if let Some(last) = self.chat.last_mut() {
                            if last.0 == "Agent" {
                                last.1.push_str(&text);
                            } else {
                                self.chat.push(("Agent".into(), text));
                            }
                        } else {
                            self.chat.push(("Agent".into(), text));
                        }
                    }
                    "answer" => self.chat.push(("Agent".into(), text)),
                    "error" | "stderr" | "progress" => self.chat.push((ty.into(), text)),
                    _ => {}
                }
            }
            if !done {
                ctx.request_repaint_after(Duration::from_millis(150));
            }
        }
        if done {
            self.agent_job = None;
            let _ = self.backend.tx.send(Cmd::Refresh);
        }
    }
    fn edit_node(&mut self, id: &str, scene: Option<usize>) {
        if let Some(n) = self.nodes.iter().find(|n| n.id == id) {
            self.editor = Some(editor::Draft::new(self.id().to_owned(), n, scene));
        }
    }
    fn hit_node(&self, p: Pos2) -> Option<String> {
        let w = self.camera.world(p, self.view.min);
        let hits = self.spatial.candidates(Rect::from_min_max(w, w));
        hits.iter()
            .rev()
            .filter_map(|&i| {
                self.nodes
                    .get(i)
                    .filter(|n| !self.desk.hidden.contains(&n.id))
            })
            .find(|n| n.ty != "section" && n.rect.contains(w))
            .or_else(|| {
                hits.iter()
                    .rev()
                    .filter_map(|&i| {
                        self.nodes
                            .get(i)
                            .filter(|n| !self.desk.hidden.contains(&n.id))
                    })
                    .find(|n| {
                        // Title band or frame border grabs the group (sized for low zoom too).
                        let band = (70_f32).max(30. / self.camera.zoom);
                        let edge = (16_f32).max(9. / self.camera.zoom);
                        n.ty == "section"
                            && n.rect.expand(edge * 0.5).contains(w)
                            && (w.y < n.rect.top() + band || !n.rect.shrink(edge).contains(w))
                    })
            })
            .map(|n| n.id.clone())
    }
    /// Selection plus everything inside selected sections (listed members or cards lying in the frame).
    fn group_members(&self, sel: &HashSet<String>) -> HashSet<String> {
        let mut out = sel.clone();
        for s in self
            .nodes
            .iter()
            .filter(|n| n.ty == "section" && sel.contains(&n.id))
        {
            let listed: HashSet<&str> = s.data["members"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str())
                .collect();
            for n in &self.nodes {
                if n.id != s.id
                    && (listed.contains(n.id.as_str())
                        || (n.ty != "section" && s.rect.contains_rect(n.rect)))
                {
                    out.insert(n.id.clone());
                }
            }
        }
        out
    }
    fn hit_port(&self, p: Pos2, out: bool) -> Option<(String, Port, Pos2)> {
        for n in self.nodes.iter().rev() {
            if self.desk.hidden.contains(&n.id) {
                continue;
            }
            for port in graph::kind(&n.ty).ports {
                let a = self.camera.screen(graph::socket(n, *port), self.view.min);
                if port.out == out && a.distance(p) < (7. * self.camera.zoom).max(6.) {
                    return Some((n.id.clone(), *port, a));
                }
            }
        }
        None
    }
    fn hit_edge(&self, p: Pos2) -> Option<String> {
        let w = self.camera.world(p, self.view.min);
        if self.desk.hide {
            return None;
        }
        let limit = 10. / self.camera.zoom;
        self.edges
            .iter()
            .filter(|e| {
                (!self.desk.only || e.emphasis > 1)
                    && !self.desk.hidden.contains(&e.source)
                    && !self.desk.hidden.contains(&e.target)
            })
            .filter_map(|e| {
                let dx = e.b.x - e.a.x;
                let h = if dx < 0. {
                    12.5 * dx.abs().sqrt()
                } else {
                    dx * 0.5
                };
                let bounds = Rect::from_min_max(
                    egui::pos2(e.a.x.min(e.b.x - h), e.a.y.min(e.b.y)),
                    egui::pos2((e.a.x + h).max(e.b.x), e.a.y.max(e.b.y)),
                )
                .expand(limit);
                if !bounds.contains(w) {
                    return None;
                }
                let d = graph::edge_distance(e, w);
                (d <= limit).then_some((e, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(e, _)| e.id.clone())
    }
    fn input(&mut self, ctx: &egui::Context, response: &egui::Response) {
        let (pos, mid, pri, mid_press, pri_press, scroll, shift) = ctx.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.button_down(PointerButton::Middle),
                i.pointer.button_down(PointerButton::Primary),
                i.pointer.button_pressed(PointerButton::Middle),
                i.pointer.button_pressed(PointerButton::Primary),
                i.raw_scroll_delta.y,
                i.modifiers.shift,
            )
        });
        let Some(pos) = pos else { return };
        let over = response.hovered()
            && self.editor.is_none()
            && self.run_action.is_none()
            && !self.run_confirm
            && self.upload.is_none()
            && self.studio.page.is_none();
        if over && scroll != 0. && self.gesture.is_none() {
            self.camera.zoom_at(
                pos,
                self.view.min,
                (scroll.clamp(-240., 240.) * 0.0018).exp(),
            );
            self.last_motion = Instant::now();
        }
        if self.gesture.is_none() {
            let hover = if pri_press && over && self.hit_node(pos).is_none() {
                self.hit_edge(pos)
            } else {
                None
            };
            if hover != self.edge_hover {
                self.edge_hover = hover;
                self.refresh_edge_styles();
            }
        }
        if self.gesture.is_none() && over {
            if mid_press || (pri_press && self.hand_mode) {
                self.gesture = Some(Gesture::Pan { last: pos });
            } else if pri_press && !self.busy {
                self.edge_selected = None;
                if let Some((node, port, from)) = self
                    .hit_port(pos, true)
                    .filter(|_| self.camera.zoom >= 0.65)
                {
                    self.gesture = Some(Gesture::Connect {
                        node,
                        port,
                        from,
                        to: pos,
                    });
                } else if let Some(id) = self.hit_node(pos) {
                    if shift {
                        if !self.selection.insert(id.clone()) {
                            self.selection.remove(&id);
                        }
                    } else if !self.selection.contains(&id) {
                        self.selection = HashSet::from([id]);
                    }
                    self.refresh_scene();
                    let moving = self.group_members(&self.selection);
                    let initial = self
                        .nodes
                        .iter()
                        .filter(|n| moving.contains(&n.id) && !self.desk.locked.contains(&n.id))
                        .map(|n| (n.id.clone(), n.rect.min))
                        .collect();
                    self.gesture = Some(Gesture::Move {
                        start: pos,
                        initial,
                        changed: false,
                    });
                } else if let Some(id) = self.edge_hover.clone() {
                    self.selection.clear();
                    self.edge_selected = Some(id);
                    self.refresh_scene();
                } else {
                    if !shift {
                        self.selection.clear();
                        self.refresh_scene();
                    }
                    self.gesture = Some(Gesture::Select {
                        start: pos,
                        end: pos,
                    });
                }
            }
        }
        if let Some(g) = self.gesture.take() {
            match g {
                Gesture::Pan { last } => {
                    if mid {
                        self.camera.offset += pos - last;
                        self.gesture = Some(Gesture::Pan { last: pos });
                        self.last_motion = Instant::now();
                    }
                }
                Gesture::Select { start, end: _ } => {
                    let r = Rect::from_two_pos(start, pos);
                    if pri {
                        self.gesture = Some(Gesture::Select { start, end: pos });
                    } else {
                        for n in &self.nodes {
                            if n.ty != "section"
                                && !self.desk.hidden.contains(&n.id)
                                && r.intersects(self.camera.rect(n.rect, self.view.min))
                            {
                                self.selection.insert(n.id.clone());
                            }
                        }
                        self.refresh_scene();
                    }
                }
                Gesture::Move {
                    start,
                    initial,
                    mut changed,
                } => {
                    if pri {
                        let mut delta = (pos - start) / self.camera.zoom;
                        if self.desk.snap {
                            if let Some((_, p)) = initial.first() {
                                let q = *p + delta;
                                delta = egui::pos2(
                                    (q.x / 20.).round() * 20.,
                                    (q.y / 20.).round() * 20.,
                                ) - *p;
                            }
                        }
                        if changed || pos.distance(start) > 3. {
                            if !changed {
                                self.checkpoint();
                                changed = true;
                            }
                            if graph::move_cached(
                                &mut self.nodes,
                                &mut self.edges,
                                Arc::make_mut(&mut self.scene),
                                &initial,
                                delta,
                            ) {
                                self.spatial.update_moved(&self.nodes, &initial);
                                self.revision = self.revision.wrapping_add(1);
                                self.dirty = true;
                                self.plan = None;
                                self.last_motion = Instant::now();
                            }
                        }
                        self.gesture = Some(Gesture::Move {
                            start,
                            initial,
                            changed,
                        });
                    } else {
                        if changed {
                            if let Some(nodes) = self.graph["nodes"].as_array_mut() {
                                for n in nodes {
                                    if let Some(p) = self
                                        .nodes
                                        .iter()
                                        .find(|x| x.id == n["id"].as_str().unwrap_or(""))
                                    {
                                        if initial.iter().any(|(id, _)| id == &p.id) {
                                            n["position"] =
                                                json!({"x":p.rect.min.x,"y":p.rect.min.y});
                                        }
                                    }
                                }
                            }
                        }
                        if self.defer_results {
                            self.defer_results = false;
                            self.rebuild();
                        }
                    }
                }
                Gesture::Connect {
                    node,
                    port,
                    from,
                    to: _,
                } => {
                    if pri {
                        self.gesture = Some(Gesture::Connect {
                            node,
                            port,
                            from,
                            to: pos,
                        });
                    } else if let Some((target, input, _)) = self.hit_port(pos, false) {
                        if target != node
                            && input.ty == port.ty
                            && !graph::upstream(&node, &self.graph).contains(&target)
                        {
                            let duplicate = self.graph["edges"].as_array().is_some_and(|es| {
                                es.iter().any(|e| {
                                    e["source"] == node
                                        && e["target"] == target
                                        && e["targetHandle"] == input.ty
                                })
                            });
                            if !duplicate {
                                self.checkpoint();
                                if let Some(es) = self.graph["edges"].as_array_mut() {
                                    es.push(json!({"id":uuid::Uuid::new_v4().to_string(),"source":node,"target":target,"sourceHandle":port.ty,"targetHandle":input.ty}));
                                }
                                self.changed();
                            }
                        } else {
                            self.status = "Incompatible socket or cycle".into();
                        }
                    }
                }
            }
        }
        if response.clicked() && !self.busy && self.gesture.is_none() && self.camera.zoom >= 0.65 {
            if let Some(id) = self.hit_node(pos) {
                if let Some(n) = self.nodes.iter().find(|n| n.id == id).cloned() {
                    let scale = if n.ty == "section" {
                        1.
                    } else {
                        graph::NODE_SCALE
                    };
                    let local = (self.camera.world(pos, self.view.min) - n.rect.min) / scale;
                    let w = n.rect.width() / scale;
                    let h = n.rect.height() / scale;
                    if n.ty == "section" && local.y < 65. && local.x > w - 155. {
                        let members = n.data["members"].as_array();
                        let chosen: Vec<_> = self
                            .nodes
                            .iter()
                            .filter(|x| {
                                x.id == id
                                    || members.is_some_and(|m| m.iter().any(|v| v == x.id.as_str()))
                            })
                            .cloned()
                            .collect();
                        self.camera.fit(&chosen, self.view);
                    } else if n.ty != "section" && local.y < 45. && local.x > w - 38. {
                        self.panel = Some(Panel::Properties);
                    } else if matches!(n.ty.as_str(), "image" | "output" | "video-output")
                        && !n.media.is_empty()
                        && (18. ..96.).contains(&local.x)
                        && (63. ..93.).contains(&local.y)
                    {
                        self.pick(&id);
                    } else if n.ty == "image" && local.y > h - 42. {
                        if !self.demo {
                            self.upload = Some((id, String::new()));
                        }
                    } else if n.ty == "video" && local.y > 45. {
                        if let Some(path) = n.media.first() {
                            self.preview = Some(path.clone());
                        }
                    } else if n.ty == "image" && local.y > 55. && local.y < 275. {
                        if let Some(path) = n.media.first() {
                            self.preview = Some(path.clone());
                        } else {
                            if !self.demo {
                                self.upload = Some((id, String::new()));
                            }
                        }
                    } else if matches!(
                        n.ty.as_str(),
                        "generate" | "video-generate" | "prompt-generate"
                    ) && local.y > h - 45.
                    {
                        self.plan_node(json!({"nodeId":id}));
                        self.panel = Some(Panel::Runs);
                    } else if matches!(n.ty.as_str(), "output" | "video-output")
                        && local.y > h - 39.
                    {
                        self.gallery_scope = Some(id.clone());
                        self.panel = Some(Panel::Gallery);
                    } else if matches!(n.ty.as_str(), "output" | "video-output")
                        && local.y >= 55.
                        && local.y < h - 97.
                    {
                        if let Some((_, path)) = n.media.iter().enumerate().find(|(i, _)| {
                            graph::output_tile(w, n.media.len(), *i).contains(local.to_pos2())
                        }) {
                            self.preview = Some(path.clone());
                        }
                    } else if matches!(n.ty.as_str(), "output" | "video-output")
                        && local.y > h - 76.
                    {
                        if let Some(path) = n.media.first() {
                            self.preview = Some(path.clone());
                        }
                    } else if n.ty == "prompt-set" && local.y > h - 72. && local.y < h - 40. {
                        if local.x < w / 2. {
                            self.edit_node(&id, None);
                        } else {
                            let items: Vec<Value> = n.data["prompts"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter(|p| p["enabled"] != false)
                                .filter_map(|p| p.get("id").cloned())
                                .collect();
                            if !items.is_empty() {
                                self.plan_node(json!({"promptSet":{"nodeId":id,"itemIds":items}}));
                                self.panel = Some(Panel::Runs);
                            }
                        }
                    } else if n.ty == "prompt-set" && local.y >= 86. && local.y < h - 72. {
                        self.edit_node(&id, Some(((local.y - 86.) / 40.) as usize));
                    } else if matches!(
                        n.ty.as_str(),
                        "generate" | "video-generate" | "prompt-generate"
                    ) && local.y >= 45.
                        && local.y
                            < (if n.ty == "prompt-generate" {
                                90.
                            } else {
                                h - 45.
                            })
                    {
                        self.edit_node(&id, None);
                    } else if n.ty == "prompt" && local.y > 45. {
                        self.prompt_view = Some(id.clone());
                    } else if matches!(
                        n.ty.as_str(),
                        "prompt"
                            | "template"
                            | "variations"
                            | "filter"
                            | "dataset"
                            | "prompt-generate"
                    ) && local.y > 45.
                    {
                        self.edit_node(&id, None);
                    }
                }
            }
        }
        if response.clicked() && !self.busy && self.gesture.is_none() && self.camera.zoom < 0.65 {
            if let Some(id) = self.hit_node(pos) {
                if let Some(n) = self.nodes.iter().find(|n| n.id == id) {
                    if n.ty == "prompt" {
                        self.prompt_view = Some(id.clone());
                    } else if n.ty != "section" {
                        if let Some(path) = n.media.first() {
                            self.preview = Some(path.clone());
                        }
                    }
                }
            }
        }
        if response.double_clicked() {
            if let Some(id) = self.hit_node(pos) {
                if self.nodes.iter().any(|n| n.id == id && n.ty == "section") {
                    self.fold(&id);
                    return;
                }
                self.selection = HashSet::from([id]);
                self.refresh_scene();
                if let Some(path) = self
                    .nodes
                    .iter()
                    .find(|n| self.selection.contains(&n.id))
                    .and_then(|n| n.media.first())
                {
                    self.preview = Some(path.clone());
                } else {
                    self.panel = Some(Panel::Properties);
                }
            }
        }
        if !ctx.wants_keyboard_input()
            && !self.busy
            && self.gesture.is_none()
            && self.editor.is_none()
            && self.run_action.is_none()
            && !self.run_confirm
            && self.studio.page.is_none()
        {
            if ctx.input(|i| i.key_pressed(egui::Key::Delete)) {
                self.delete_selected();
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) {
                self.undo();
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Y)) {
                self.redo();
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
                self.save();
            }
        }
    }
    fn canvas(&mut self, ui: &mut egui::Ui) {
        let (r, response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        self.view = r;
        if self.fit_pending {
            self.camera.fit(&self.nodes, r);
            self.fit_pending = false;
            // Debug/screenshot aid: FLOW_DEBUG_VIEW="zoom,worldX,worldY" centres the camera there.
            if let Ok(v) = std::env::var("FLOW_DEBUG_VIEW") {
                let f: Vec<f32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
                if f.len() == 3 {
                    self.camera.zoom = f[0];
                    self.camera.offset = r.size() * 0.5 - egui::vec2(f[1], f[2]) * f[0];
                }
            }
        }
        self.shortcuts(ui.ctx());
        self.input(ui.ctx(), &response);
        let p = ui.painter_at(r);
        let moving =
            self.last_motion.elapsed() < Duration::from_millis(100) || self.gesture.is_some();
        if moving
            || self.animations
            || !self.selection.is_empty()
            || self.nodes.iter().any(|n| n.running)
        {
            self.motion_time += (self.frame_ms / 1000.).min(0.05);
        }
        let motion = self.motion_time;
        let cb = gpu::Callback {
            camera: [
                r.width(),
                r.height(),
                self.camera.offset.x,
                self.camera.offset.y,
                self.camera.zoom,
                motion,
                if self.pure_black { 1. } else { 0. },
                0.,
            ],
            geometry: self.scene.clone(),
            revision: self.revision,
            dots: true,
        };
        p.add(eframe::egui_wgpu::Callback::new_paint_callback(r, cb));
        let visible = self.spatial.candidates(
            Rect::from_min_max(
                self.camera.world(r.min, r.min),
                self.camera.world(r.max, r.min),
            )
            .expand(24. / self.camera.zoom),
        );
        for n in visible
            .iter()
            .filter_map(|&i| {
                self.nodes
                    .get(i)
                    .filter(|n| !self.desk.hidden.contains(&n.id))
            })
            .filter(|n| n.ty == "section")
            .chain(
                visible
                    .iter()
                    .filter_map(|&i| {
                        self.nodes
                            .get(i)
                            .filter(|n| !self.desk.hidden.contains(&n.id))
                    })
                    .filter(|n| n.ty != "section"),
            )
        {
            cards::paint(
                &p,
                n,
                self.camera,
                r.min,
                &self.icons,
                &mut self.media,
                &self.usage,
                self.selection.contains(&n.id),
                !moving || self.camera.zoom > 0.3,
            );
        }
        self.badges(&p);
        if let Some(Gesture::Select { start, end }) = &self.gesture {
            let b = Rect::from_two_pos(*start, *end);
            p.rect_filled(b, 0., Color32::from_white_alpha(12));
            p.rect_stroke(
                b,
                0.,
                Stroke::new(1_f32, gray(190)),
                egui::StrokeKind::Inside,
            );
        }
        if let Some(Gesture::Connect { from, to, .. }) = &self.gesture {
            p.line_segment([*from, *to], Stroke::new(1.5_f32, gray(210)));
        }
        let animation = (self.animations && !self.edges.is_empty())
            || !self.selection.is_empty()
            || self.nodes.iter().any(|n| n.running);
        if moving && self.frame_ms < 100. {
            self.frame_samples.push_back(self.frame_ms);
            if self.frame_samples.len() > 240 {
                self.frame_samples.pop_front();
            }
        }
        if moving || animation {
            let interval = if moving {
                Duration::from_millis(5)
            } else {
                Duration::from_millis(33)
            };
            ui.ctx().request_repaint_after(interval);
        }
    }
    fn frame() -> egui::Frame {
        egui::Frame::new()
            .fill(Color32::from_rgb(17, 17, 18))
            .stroke(Stroke::new(1_f32, gray(48)))
            .corner_radius(14.)
            .inner_margin(6.)
            .shadow(egui::epaint::Shadow {
                offset: [0, 6],
                blur: 24,
                spread: 0,
                color: Color32::from_black_alpha(120),
            })
    }
    fn rail(&mut self, ctx: &egui::Context) {
        let h = ctx.screen_rect().height();
        if self.rail_collapsed {
            egui::Area::new(Id::new("rail"))
                .fixed_pos(egui::pos2(8., 8.))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    Self::frame().show(ui, |ui| {
                        if self.icons.tool(ui, "panel", "Mở menu", false) {
                            self.rail_collapsed = false;
                        }
                    });
                });
            return;
        }
        let page = self.studio.page;
        let panel = self.panel;
        egui::Area::new(Id::new("rail"))
            .fixed_pos(egui::pos2(6., 8.))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgb(15, 15, 16))
                    .stroke(Stroke::new(1_f32, gray(44)))
                    .corner_radius(18.)
                    .inner_margin(egui::Margin::symmetric(5, 8))
                    .show(ui, |ui| {
                        ui.set_width(40.);
                        ui.set_min_height((h - 34.).max(300.));
                        ui.spacing_mut().item_spacing.y = 8.;
                        ui.vertical_centered(|ui| {
                            let (r, resp) =
                                ui.allocate_exact_size(Vec2::splat(40.), egui::Sense::click());
                            self.icons.draw(ui.painter(), r.shrink(3.), "logo");
                            if resp.on_hover_text("Flow home").clicked() {
                                self.studio.show(studio::Page::Projects);
                                self.panel = None;
                            }
                            ui.add_space(10.);
                            if self.icons.tool(
                                ui,
                                "files",
                                "Dự án",
                                page == Some(studio::Page::Projects),
                            ) {
                                self.studio.show(studio::Page::Projects);
                                self.panel = None;
                            }
                            if self
                                .icons
                                .tool(ui, "add", "Thêm node", panel == Some(Panel::Add))
                            {
                                self.switch(Panel::Add);
                            }
                            if self.icons.tool(ui, "prompt", "Thêm prompt", false) {
                                self.switch(Panel::Add);
                                self.filter = "prompt".into();
                            }
                            if self.icons.tool(ui, "section", "Workflow", self.picker) {
                                self.picker = !self.picker;
                                if self.picker {
                                    let _ = self.backend.tx.send(Cmd::List);
                                }
                            }
                            if self.icons.tool(
                                ui,
                                "output",
                                "Gallery",
                                panel == Some(Panel::Gallery),
                            ) {
                                self.gallery_scope = None;
                                self.switch(Panel::Gallery);
                            }
                            if self.icons.tool(
                                ui,
                                "palette",
                                "Styles",
                                page == Some(studio::Page::Styles),
                            ) {
                                self.studio.show(studio::Page::Styles);
                                self.panel = None;
                            }
                            let (sep, _) =
                                ui.allocate_exact_size(egui::vec2(28., 9.), egui::Sense::hover());
                            ui.painter().hline(
                                sep.x_range(),
                                sep.center().y,
                                Stroke::new(1_f32, gray(48)),
                            );
                            if self.icons.tool(
                                ui,
                                "terminal",
                                "Job history",
                                panel == Some(Panel::Runs),
                            ) {
                                self.switch(Panel::Runs);
                            }
                            if self.icons.tool(
                                ui,
                                "import",
                                "Workflows / import",
                                panel == Some(Panel::Files),
                            ) {
                                self.switch(Panel::Files);
                            }
                            ui.add_space((ui.available_height() - 5. * 48. - 4.).max(8.));
                            if self.icons.tool(ui, "panel", "Thu gọn menu", false) {
                                self.rail_collapsed = true;
                            }
                            if self
                                .icons
                                .tool(ui, "cpu", "Harnesses · hạn mức", self.harness_open)
                            {
                                self.harness_open = !self.harness_open;
                                if self.harness_open {
                                    self.usage.refresh();
                                }
                            }
                            if self.icons.tool(
                                ui,
                                "inspect",
                                "Properties",
                                panel == Some(Panel::Properties),
                            ) {
                                self.switch(Panel::Properties);
                            }
                            if self.icons.tool(
                                ui,
                                "tools",
                                "Settings",
                                page == Some(studio::Page::Settings),
                            ) {
                                self.studio.show(studio::Page::Settings);
                                self.panel = None;
                            }
                            let (r, _) =
                                ui.allocate_exact_size(Vec2::splat(40.), egui::Sense::hover());
                            ui.painter().circle_filled(r.center(), 15., gray(58));
                            ui.painter().text(
                                r.center(),
                                Align2::CENTER_CENTER,
                                "L",
                                FontId::proportional(12.),
                                gray(220),
                            );
                        });
                    });
            });
    }
    fn toolbar(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let left = 58.;
        egui::Area::new(Id::new("toolbar"))
            .anchor(Align2::CENTER_BOTTOM, egui::vec2(left / 2., -26.))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Self::frame()
                    .inner_margin(8.)
                    .corner_radius(18.)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.;
                            self.desk_menu(ui, screen.width());
                            let vsep = |ui: &mut egui::Ui| {
                                let (r, _) = ui
                                    .allocate_exact_size(egui::vec2(9., 26.), egui::Sense::hover());
                                ui.painter().vline(
                                    r.center().x,
                                    r.y_range(),
                                    Stroke::new(1_f32, gray(56)),
                                );
                            };
                            if self.icons.tool(ui, "pointer", "Chọn (V)", !self.hand_mode) {
                                self.hand_mode = false;
                            }
                            if self
                                .icons
                                .tool(ui, "hand", "Kéo canvas (H)", self.hand_mode)
                            {
                                self.hand_mode = true;
                            }
                            vsep(ui);
                            if self.icons.tool(ui, "undo", "Undo", false) {
                                self.undo();
                            }
                            if self.icons.tool(ui, "redo", "Redo", false) {
                                self.redo();
                            }
                            vsep(ui);
                            if self.icons.tool(ui, "minus", "Zoom out", false) {
                                self.camera
                                    .zoom_at(self.view.center(), self.view.min, 1. / 1.1);
                            }
                            ui.add_sized(
                                [44., 40.],
                                egui::Label::new(
                                    egui::RichText::new(format!(
                                        "{:0.0}%",
                                        self.camera.zoom * 100.
                                    ))
                                    .size(13.)
                                    .color(gray(215)),
                                ),
                            );
                            if self.icons.tool(ui, "plus", "Zoom in", false) {
                                self.camera.zoom_at(self.view.center(), self.view.min, 1.1);
                            }
                            vsep(ui);
                            if self.icons.tool(ui, "fit", "Fit graph", false) {
                                self.fit_pending = true;
                            }
                            vsep(ui);
                            let (r, resp) =
                                ui.allocate_exact_size(egui::vec2(92., 40.), egui::Sense::click());
                            if resp.hovered() || self.panel == Some(Panel::Agent) {
                                ui.painter().rect_filled(r, 8., gray(30));
                            }
                            self.icons.draw(
                                ui.painter(),
                                Rect::from_center_size(
                                    r.left_center() + egui::vec2(18., 0.),
                                    Vec2::splat(20.),
                                ),
                                "agent",
                            );
                            ui.painter().text(
                                r.left_center() + egui::vec2(36., 0.),
                                Align2::LEFT_CENTER,
                                "Agent",
                                FontId::proportional(14.),
                                gray(222),
                            );
                            if resp.clicked() {
                                self.switch(Panel::Agent);
                            }
                            let cr = self
                                .usage
                                .snapshot()
                                .and_then(|u| u["higgsfield"]["credits"].as_f64())
                                .map(fmt_credits)
                                .unwrap_or_else(|| "—".into());
                            if ui
                                .button(format!("{cr} cr"))
                                .on_hover_text("Hạn mức")
                                .clicked()
                            {
                                self.harness_open = !self.harness_open;
                                self.usage.refresh();
                            }
                            ui.menu_button("...", |ui| {
                                if ui
                                    .add_enabled(
                                        self.dirty && !self.busy,
                                        egui::Button::new("Save   Ctrl+S"),
                                    )
                                    .clicked()
                                {
                                    self.save();
                                }
                                ui.label(&self.status);
                                ui.label(format!("{}/1000 nodes", self.nodes.len()));
                                ui.checkbox(&mut self.animations, "Motion while idle");
                                ui.checkbox(&mut self.pure_black, "Pure black");
                                ui.checkbox(&mut self.bench, "Performance stats");
                            });
                        });
                    });
            });
        if self.bench {
            egui::Area::new(Id::new("metrics"))
                .anchor(Align2::RIGHT_TOP, egui::vec2(-12., 12.))
                .show(ctx, |ui| {
                    Self::frame().show(ui, |ui| {
                        ui.label(format!(
                            "Frame interval {:0.2} ms | {} nodes",
                            self.frame_ms,
                            self.nodes.len()
                        ));
                        let mut samples: Vec<_> = self.frame_samples.iter().copied().collect();
                        samples.sort_by(f32::total_cmp);
                        if !samples.is_empty() {
                            let n = samples.len();
                            let mean = samples.iter().sum::<f32>() / n as f32;
                            let p95 = samples[((n - 1) as f32 * 0.95) as usize];
                            let p99 = samples[((n - 1) as f32 * 0.99) as usize];
                            ui.label(format!(
                                "Active avg {:.0} FPS · P95 {:.2} ms · P99 {:.2} ms",
                                1000. / mean.max(0.001),
                                p95,
                                p99
                            ));
                        }
                        ui.label("UI frame intervals, not GPU timestamps / present FPS");
                    });
                });
        }
    }
    fn harness_popover(&mut self, ctx: &egui::Context) {
        if !self.harness_open {
            return;
        }
        let u = self.usage.snapshot();
        let screen = ctx.screen_rect();
        let mut close = false;
        let mut refresh = false;
        egui::Area::new(Id::new("harnesses"))
            .fixed_pos(egui::pos2(68., (screen.bottom() - 640.).max(60.)))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Self::frame()
                    .inner_margin(0.)
                    .corner_radius(16.)
                    .show(ui, |ui| {
                        ui.set_width(344.);
                        egui::Frame::new()
                            .inner_margin(egui::Margin::symmetric(14, 9))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Usage")
                                            .size(15.)
                                            .strong()
                                            .color(gray(235)),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if self.icons.tool(ui, "close", "Đóng", false) {
                                                close = true;
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        egui::RichText::new("⟳").size(15.),
                                                    )
                                                    .frame(false),
                                                )
                                                .on_hover_text("Làm mới")
                                                .clicked()
                                            {
                                                refresh = true;
                                            }
                                        },
                                    );
                                });
                            });
                        let line = |ui: &mut egui::Ui| {
                            let (r, _) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 1.),
                                egui::Sense::hover(),
                            );
                            ui.painter().hline(
                                r.x_range(),
                                r.center().y,
                                Stroke::new(1_f32, gray(44)),
                            );
                        };
                        line(ui);
                        egui::ScrollArea::vertical()
                            .max_height((screen.height() - 220.).clamp(200., 470.))
                            .show(ui, |ui| {
                                let Some(u) = &u else {
                                    ui.add_space(12.);
                                    ui.horizontal(|ui| {
                                        ui.add_space(18.);
                                        ui.spinner();
                                    });
                                    ui.add_space(12.);
                                    return;
                                };
                                // Higgsfield credits (our paid provider)
                                let hf = &u["higgsfield"];
                                let project = self.graph["projectId"].as_str().unwrap_or("");
                                let spend = &u["spend"]["projects"][project];
                                egui::Frame::new()
                                    .inner_margin(egui::Margin::symmetric(14, 9))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let (r, _) = ui.allocate_exact_size(
                                                Vec2::splat(40.),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                r,
                                                9.,
                                                Color32::from_rgb(40, 34, 20),
                                            );
                                            ui.painter().text(
                                                r.center(),
                                                Align2::CENTER_CENTER,
                                                "HF",
                                                FontId::proportional(14.),
                                                Color32::from_rgb(255, 210, 130),
                                            );
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    egui::RichText::new("Higgsfield")
                                                        .size(14.)
                                                        .strong()
                                                        .color(gray(235)),
                                                );
                                                ui.label(
                                                    egui::RichText::new(
                                                        hf["plan"].as_str().unwrap_or("credits"),
                                                    )
                                                    .size(11.)
                                                    .color(gray(150)),
                                                );
                                            });
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        egui::RichText::new("credit")
                                                            .size(11.)
                                                            .color(gray(150)),
                                                    );
                                                    ui.label(
                                                        egui::RichText::new(
                                                            hf["credits"]
                                                                .as_f64()
                                                                .map(fmt_credits)
                                                                .unwrap_or("?".into()),
                                                        )
                                                        .size(22.)
                                                        .color(gray(240)),
                                                    );
                                                },
                                            );
                                        });
                                        ui.add_space(6.);
                                        for (label, v) in [
                                            ("Đã tiêu cho dự án này", spend["credits"].as_f64()),
                                            (
                                                "Đã tiêu hôm nay",
                                                u["spend"]["todayCredits"].as_f64(),
                                            ),
                                        ] {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new(label)
                                                        .size(11.5)
                                                        .color(gray(170)),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.label(
                                                            egui::RichText::new(
                                                                v.map(|c| {
                                                                    format!("{} cr", fmt_credits(c))
                                                                })
                                                                .unwrap_or("–".into()),
                                                            )
                                                            .size(11.5)
                                                            .color(gray(210)),
                                                        );
                                                    },
                                                );
                                            });
                                        }
                                    });
                                for acc in u["accounts"].as_array().into_iter().flatten() {
                                    line(ui);
                                    let id = acc["id"].as_str().unwrap_or("").to_owned();
                                    let color = match id.as_str() {
                                        "codex" => Color32::from_rgb(122, 157, 255),
                                        "claude-code" => Color32::from_rgb(217, 119, 87),
                                        _ => gray(180),
                                    };
                                    let windows =
                                        acc["windows"].as_array().cloned().unwrap_or_default();
                                    let available = acc["status"] == "available";
                                    egui::Frame::new()
                                        .inner_margin(egui::Margin::symmetric(14, 9))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let (r, _) = ui.allocate_exact_size(
                                                    Vec2::splat(40.),
                                                    egui::Sense::hover(),
                                                );
                                                ui.painter().rect(
                                                    r,
                                                    9.,
                                                    gray(30),
                                                    Stroke::new(1_f32, gray(60)),
                                                    egui::StrokeKind::Inside,
                                                );
                                                self.icons.draw(
                                                    ui.painter(),
                                                    r.shrink(7.),
                                                    &format!("brand-{id}"),
                                                );
                                                ui.vertical(|ui| {
                                                    ui.label(
                                                        egui::RichText::new(
                                                            acc["name"].as_str().unwrap_or(&id),
                                                        )
                                                        .size(14.)
                                                        .strong()
                                                        .color(gray(235)),
                                                    );
                                                    let plan = acc["plan"].as_str().map(|p| {
                                                        let mut c = p.chars();
                                                        c.next()
                                                            .map(|f| {
                                                                f.to_uppercase().collect::<String>()
                                                                    + c.as_str()
                                                            })
                                                            .unwrap_or_default()
                                                    });
                                                    ui.label(
                                                        egui::RichText::new(plan.unwrap_or_else(
                                                            || match acc["billing"].as_str() {
                                                                Some("provider") => {
                                                                    "Provider Account".into()
                                                                }
                                                                _ => "Subscription".into(),
                                                            },
                                                        ))
                                                        .size(11.)
                                                        .color(gray(150)),
                                                    );
                                                });
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if available {
                                                            let top = windows
                                                                .first()
                                                                .and_then(|w| {
                                                                    w["usedPercent"].as_f64()
                                                                })
                                                                .unwrap_or(0.);
                                                            ui.label(
                                                                egui::RichText::new("% used")
                                                                    .size(11.)
                                                                    .color(gray(150)),
                                                            );
                                                            ui.label(
                                                                egui::RichText::new(format!(
                                                                    "{top:.0}"
                                                                ))
                                                                .size(22.)
                                                                .color(gray(240)),
                                                            );
                                                        } else {
                                                            ui.label(
                                                                egui::RichText::new("Unavailable")
                                                                    .size(11.5)
                                                                    .color(gray(150)),
                                                            );
                                                        }
                                                    },
                                                );
                                            });
                                            for w in &windows {
                                                let pct = w["usedPercent"].as_f64().unwrap_or(0.);
                                                ui.add_space(6.);
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        egui::RichText::new(
                                                            w["label"].as_str().unwrap_or(""),
                                                        )
                                                        .size(11.)
                                                        .color(gray(175)),
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            ui.label(
                                                                egui::RichText::new(format!(
                                                                    "{pct:.0}% used"
                                                                ))
                                                                .size(11.)
                                                                .color(gray(175)),
                                                            );
                                                        },
                                                    );
                                                });
                                                let (r, _) = ui.allocate_exact_size(
                                                    egui::vec2(ui.available_width(), 4.),
                                                    egui::Sense::hover(),
                                                );
                                                ui.painter().rect_filled(r, 2., gray(44));
                                                let mut f = r;
                                                f.set_width(
                                                    r.width() * (pct / 100.).clamp(0., 1.) as f32,
                                                );
                                                ui.painter().rect_filled(f, 2., color);
                                            }
                                            ui.add_space(6.);
                                            let open = self.harness_details.contains(&id);
                                            let label = if available {
                                                "Limits & reset times"
                                            } else {
                                                "Why unavailable"
                                            };
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        egui::RichText::new(format!(
                                                            "{}  {label}",
                                                            if open { "▾" } else { "▸" }
                                                        ))
                                                        .size(11.)
                                                        .color(gray(160)),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked()
                                            {
                                                if open {
                                                    self.harness_details.remove(&id);
                                                } else {
                                                    self.harness_details.insert(id.clone());
                                                }
                                            }
                                            if open {
                                                if available {
                                                    for w in &windows {
                                                        let at = w["resetAt"]
                                                            .as_str()
                                                            .and_then(|t| chrono_like_unix(t))
                                                            .map(|t| usage::until(Some(t)))
                                                            .unwrap_or_default();
                                                        ui.label(
                                                            egui::RichText::new(format!(
                                                                "{} · reset sau {at}",
                                                                w["label"].as_str().unwrap_or("")
                                                            ))
                                                            .size(10.5)
                                                            .color(gray(140)),
                                                        );
                                                    }
                                                    ui.label(
                                                        egui::RichText::new(
                                                            acc["source"].as_str().unwrap_or(""),
                                                        )
                                                        .size(10.)
                                                        .color(gray(110)),
                                                    );
                                                } else {
                                                    ui.label(
                                                        egui::RichText::new(
                                                            acc["message"].as_str().unwrap_or(""),
                                                        )
                                                        .size(10.5)
                                                        .color(gray(140)),
                                                    );
                                                }
                                            }
                                        });
                                }
                            });
                        line(ui);
                        egui::Frame::new()
                            .inner_margin(egui::Margin::symmetric(18, 12))
                            .show(ui, |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("Manage providers")
                                                .size(12.5)
                                                .color(gray(215)),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    self.studio.show(studio::Page::Settings);
                                    self.panel = None;
                                    close = true;
                                }
                            });
                    });
            });
        if refresh {
            self.usage.refresh();
        }
        if close {
            self.harness_open = false;
        }
    }
    fn workflow_picker(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut chosen: Option<String> = None;
        let current = self.graph["id"].as_str().unwrap_or("").to_owned();
        if self.picker {
            egui::Window::new("Chọn workflow")
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size(egui::vec2(640., 560.))
                .anchor(Align2::CENTER_TOP, egui::vec2(0., 56.))
                .show(ctx, |ui| {
                    let search = ui.add(
                        egui::TextEdit::singleline(&mut self.picker_filter)
                            .hint_text("Tìm theo tên…")
                            .desired_width(f32::INFINITY)
                            .font(FontId::proportional(15.)),
                    );
                    if search.gained_focus() || ui.memory(|m| m.focused().is_none()) {
                        search.request_focus();
                    }
                    ui.add_space(6.);
                    let needle = self.picker_filter.to_lowercase();
                    let mut projects: Vec<String> = self
                        .list
                        .iter()
                        .filter_map(|w| w["projectId"].as_str().map(str::to_owned))
                        .collect();
                    projects.sort();
                    projects.dedup();
                    let here = self.graph["projectId"].as_str().unwrap_or("").to_owned();
                    projects.sort_by_key(|p| *p != here);
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for p in &projects {
                            let rows: Vec<&Value> = self
                                .list
                                .iter()
                                .filter(|w| w["projectId"] == p.as_str())
                                .filter(|w| w["archived"] != true && w["archivedAt"].is_null())
                                .filter(|w| {
                                    w["name"]
                                        .as_str()
                                        .unwrap_or("")
                                        .to_lowercase()
                                        .contains(&needle)
                                })
                                .collect();
                            if rows.is_empty() {
                                continue;
                            }
                            ui.add_space(4.);
                            ui.label(egui::RichText::new(p).size(12.).color(gray(140)));
                            for w in rows {
                                let id = w["id"].as_str().unwrap_or("");
                                let name = w["name"].as_str().unwrap_or(id);
                                let nodes = w["nodes"].as_array().map_or(0, Vec::len);
                                let is_current = id == current;
                                let text = egui::RichText::new(format!(
                                    "{}{name}      ·  {nodes} node",
                                    if is_current { "•  " } else { "" }
                                ))
                                .size(15.);
                                let resp = ui.add_sized(
                                    [ui.available_width(), 38.],
                                    egui::Button::new(text).selected(is_current),
                                );
                                if resp.clicked() && !is_current {
                                    chosen = Some(id.to_owned());
                                }
                            }
                        }
                    });
                });
        }
        if let Some(id) = chosen {
            if self.dirty {
                self.picker_switch = Some(id);
            } else {
                self.switch_workflow(id, false);
            }
        }
        if !open {
            self.picker = false;
        }
        if let Some(id) = self.picker_switch.clone() {
            let mut close = false;
            egui::Window::new("Workflow hiện tại chưa lưu")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("Lưu rồi chuyển").clicked() {
                            self.switch_workflow(id.clone(), true);
                            close = true;
                        }
                        if ui.button("Bỏ thay đổi & chuyển").clicked() {
                            self.switch_workflow(id.clone(), false);
                            close = true;
                        }
                        if ui.button("Ở lại").clicked() {
                            close = true;
                        }
                    });
                });
            if close {
                self.picker_switch = None;
            }
        }
    }
    fn prompt_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.prompt_view.clone() else {
            return;
        };
        let Some(n) = self.nodes.iter().find(|n| n.id == id).cloned() else {
            self.prompt_view = None;
            return;
        };
        let mut open = true;
        let mut edit = false;
        let mut text = n.data["text"].as_str().unwrap_or("").to_owned();
        egui::Window::new(format!("Prompt · {}", n.title))
            .id(Id::new("prompt-view"))
            .open(&mut open)
            .collapsible(false)
            .default_size(egui::vec2(620., 520.))
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(format!("{} ký tự", text.chars().count()))
                        .size(11.)
                        .color(gray(140)),
                );
                egui::ScrollArea::vertical()
                    .max_height(ui.available_height() - 40.)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut text)
                                .interactive(false)
                                .desired_width(f32::INFINITY)
                                .font(FontId::proportional(14.)),
                        );
                    });
                ui.horizontal(|ui| {
                    if ui.button("Sửa prompt").clicked() {
                        edit = true;
                    }
                    if ui.button("Copy").clicked() {
                        ui.ctx().copy_text(text.clone());
                    }
                });
            });
        if edit {
            self.prompt_view = None;
            self.edit_node(&id, None);
        } else if !open {
            self.prompt_view = None;
        }
    }
    /// Files dragged in from outside become image/video input nodes at the drop point and upload
    /// straight into the project (one node per file, never bundled).
    fn handle_drops(&mut self, ctx: &egui::Context) {
        let (files, hovering) =
            ctx.input(|i| (i.raw.dropped_files.clone(), !i.raw.hovered_files.is_empty()));
        if hovering {
            let r = self.view;
            egui::Area::new(Id::new("drop-hint"))
                .fixed_pos(r.min)
                .order(egui::Order::Foreground)
                .interactable(false)
                .show(ctx, |ui| {
                    ui.painter().rect(
                        r.shrink(10.),
                        16.,
                        Color32::from_white_alpha(10),
                        Stroke::new(2_f32, gray(150)),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        "Thả ảnh / video vào để làm input",
                        FontId::proportional(20.),
                        gray(230),
                    );
                });
        }
        if files.is_empty() || self.demo || !self.exists {
            if !files.is_empty() {
                self.status = "Mở một workflow trước khi thả file".into();
            }
            return;
        }
        let pointer = ctx
            .input(|i| i.pointer.latest_pos())
            .unwrap_or(self.view.center());
        let base = self.camera.world(pointer, self.view.min);
        let project = self.graph["projectId"].as_str().map(str::to_owned);
        self.checkpoint();
        let mut added = 0;
        for f in files {
            if self.nodes.len() + added >= 1000 {
                self.status = "Đã đạt giới hạn 1.000 node".into();
                break;
            }
            let Some(path) = f.path.as_ref().and_then(|p| p.to_str()).map(str::to_owned) else {
                continue;
            };
            let lower = path.to_ascii_lowercase();
            let video = api::is_video_path(&path);
            let image = [".png", ".jpg", ".jpeg", ".webp", ".gif"]
                .iter()
                .any(|e| lower.ends_with(e));
            if !video && !image {
                self.status = format!("Bỏ qua file không phải ảnh/video: {path}");
                continue;
            }
            let ty = if video { "video" } else { "image" };
            let at = base + egui::vec2(added as f32 * 420., 0.);
            let mut node = graph::new_node("image", at);
            node["type"] = json!(ty);
            let name = std::path::Path::new(&path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_owned();
            node["data"] = json!({"label": name, "subtitle": path, (if video { "videos" } else { "images" }): []});
            let id = node["id"].as_str().unwrap_or("").to_owned();
            if let Some(ns) = self.graph["nodes"].as_array_mut() {
                ns.push(node);
            }
            let _ = self.backend.tx.send(Cmd::Upload(id, path, project.clone()));
            added += 1;
        }
        if added > 0 {
            self.busy = true;
            self.changed();
            self.status = format!("Đang upload {added} file…");
        }
    }
    fn switch_workflow(&mut self, id: String, save_first: bool) {
        if self.demo {
            return;
        }
        if save_first && self.dirty {
            if !self.busy && self.conflict.is_none() {
                self.next_file = Some(id);
                self.save();
            }
            return;
        }
        self.dirty = false;
        self.dirty_since = None;
        self.conflict = None;
        self.busy = true;
        self.picker = false;
        self.studio.page = None;
        let _ = self.backend.tx.send(Cmd::Load(id));
    }
    fn minimap(&mut self, ctx: &egui::Context) {
        if self
            .minimap_cache
            .is_none_or(|(rev, _)| rev != self.revision)
        {
            self.minimap_cache = self
                .nodes
                .iter()
                .map(|n| n.rect)
                .reduce(|a, b| a.union(b))
                .map(|bounds| (self.revision, bounds));
        }
        let Some((_, bounds)) = self.minimap_cache else {
            return;
        };
        egui::Area::new(Id::new("minimap"))
            .anchor(Align2::RIGHT_BOTTOM, egui::vec2(-20., -20.))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (r, response) =
                    ui.allocate_exact_size(egui::vec2(142., 88.), egui::Sense::click_and_drag());
                let p = ui.painter_at(r);
                p.rect_filled(r, 7., gray(42));
                p.rect_stroke(
                    r,
                    7.,
                    Stroke::new(1_f32, gray(74)),
                    egui::StrokeKind::Inside,
                );
                let scale = ((r.width() - 12.) / bounds.width().max(1.))
                    .min((r.height() - 12.) / bounds.height().max(1.));
                let origin = r.center() - bounds.size() * scale * 0.5;
                let conv = |point: Pos2| origin + (point - bounds.min) * scale;
                for n in &self.nodes {
                    let a = Rect::from_min_max(conv(n.rect.min), conv(n.rect.max));
                    if n.ty == "section" {
                        p.rect_stroke(
                            a,
                            1.,
                            Stroke::new(1_f32, gray(85)),
                            egui::StrokeKind::Inside,
                        );
                    } else {
                        p.rect_filled(a, 1., gray(105));
                    }
                }
                let a = self.camera.world(self.view.min, self.view.min);
                let b = self.camera.world(self.view.max, self.view.min);
                p.rect_stroke(
                    Rect::from_min_max(conv(a), conv(b)),
                    0.,
                    Stroke::new(1.5_f32, gray(173)),
                    egui::StrokeKind::Inside,
                );
                if response.clicked() || response.dragged() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let world = bounds.min + (pos - origin) / scale;
                        self.camera.offset =
                            self.view.size() * 0.5 - world.to_vec2() * self.camera.zoom;
                        ctx.request_repaint();
                    }
                }
            });
    }
    fn panels(&mut self, ctx: &egui::Context) {
        let Some(panel) = self.panel else { return };
        let left = matches!(panel, Panel::Files | Panel::Add);
        let pos = if left {
            egui::pos2(66., 62.)
        } else {
            egui::pos2((ctx.screen_rect().right() - 352.).max(66.), 62.)
        };
        egui::Area::new(Id::new("side-panel"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Self::frame().show(ui, |ui| {
                    ui.set_width(if left { 270. } else { 330. });
                    ui.horizontal(|ui| {
                        ui.heading(match panel {
                            Panel::Files => "Workflows",
                            Panel::Add => "Node library",
                            Panel::Properties => "Properties",
                            Panel::Agent => "Agent",
                            Panel::Runs => "Runs",
                            Panel::Gallery => "Gallery",
                        });
                        if ui.small_button("×").clicked() {
                            self.panel = None;
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .max_height((ctx.screen_rect().height() - 200.).max(150.))
                        .show(ui, |ui| match panel {
                            Panel::Files => {
                                if let Some(p) = self.project_filter.clone() {
                                    ui.horizontal(|ui| {
                                        ui.weak(format!("Project: {p}"));
                                        if ui.small_button("All").clicked() {
                                            self.project_filter = None;
                                        }
                                    });
                                }
                                ui.text_edit_singleline(&mut self.filter);
                                if ui
                                    .add_enabled(
                                        !self.demo
                                            && !self.dirty
                                            && !self.busy
                                            && self.agent_job.is_none(),
                                        egui::Button::new("Open / create video workflow"),
                                    )
                                    .clicked()
                                {
                                    if let Some(pid) = &self.project_filter {
                                        if let Some(w) = self
                                            .list
                                            .iter()
                                            .find(|w| w["projectId"] == pid.as_str())
                                        {
                                            if let Some(id) = w["id"].as_str() {
                                                self.switch_workflow(id.to_string(), false);
                                            }
                                            return;
                                        }
                                    } else {
                                        self.status = "Chọn project trước".into();
                                        self.studio.show(studio::Page::Projects);
                                        return;
                                    }
                                    let mut blank = model::blank();
                                    blank["name"] =
                                        json!(self.project_filter.as_deref().unwrap_or("Video"));
                                    if let Some(p) = &self.project_filter {
                                        blank["projectId"] = json!(p);
                                    }
                                    self.open(blank, false, true);
                                    self.dirty = true;
                                    self.save();
                                }
                                if ui.button("Refresh").clicked() {
                                    let _ = self.backend.tx.send(Cmd::List);
                                }
                                let mut chosen = None;
                                for w in &self.list {
                                    if self
                                        .project_filter
                                        .as_ref()
                                        .is_some_and(|p| w["projectId"] != p.as_str())
                                    {
                                        continue;
                                    }
                                    let name = w["name"].as_str().unwrap_or("Workflow");
                                    if name.to_lowercase().contains(&self.filter.to_lowercase())
                                        && ui
                                            .add_enabled(
                                                !self.busy && self.agent_job.is_none(),
                                                egui::Button::new(name),
                                            )
                                            .clicked()
                                    {
                                        chosen = w["id"].as_str().map(str::to_owned);
                                    }
                                }
                                if let Some(id) = chosen {
                                    if self.dirty {
                                        self.picker_switch = Some(id);
                                    } else {
                                        self.switch_workflow(id, false);
                                    }
                                }
                            }
                            Panel::Add => {
                                ui.text_edit_singleline(&mut self.filter);
                                for ty in graph::TYPES {
                                    let k = graph::kind(ty);
                                    if k.name.to_lowercase().contains(&self.filter.to_lowercase()) {
                                        ui.horizontal(|ui| {
                                            let (r, _) = ui.allocate_exact_size(
                                                Vec2::splat(20.),
                                                egui::Sense::hover(),
                                            );
                                            self.icons.draw(ui.painter(), r, k.icon);
                                            if ui.button(k.name).clicked() {
                                                self.add(ty);
                                            }
                                        });
                                    }
                                }
                            }
                            Panel::Properties => self.properties(ui),
                            Panel::Agent => {
                                if ui.button("Open Flow Agent (persistent sessions)").clicked() {
                                    self.studio.show(studio::Page::Agent);
                                }
                                ui.weak("Direct local CLI bridge");
                                ui.add_enabled_ui(self.agent_job.is_none(), |ui| {
                                    egui::ComboBox::from_id_salt("agent-choice")
                                        .selected_text(agent::AGENTS[self.agent_idx])
                                        .show_ui(ui, |ui| {
                                            for (i, a) in agent::AGENTS.iter().enumerate() {
                                                ui.selectable_value(&mut self.agent_idx, i, *a);
                                            }
                                        });
                                    if ui.button("New chat").clicked() {
                                        let key = (self.id().to_owned(), self.agent_idx);
                                        self.sessions.remove(&key);
                                        self.chat.clear();
                                    }
                                });
                                for (role, text) in self
                                    .chat
                                    .iter()
                                    .rev()
                                    .take(60)
                                    .collect::<Vec<_>>()
                                    .into_iter()
                                    .rev()
                                {
                                    ui.label(egui::RichText::new(role).strong().color(gray(160)));
                                    ui.label(text);
                                    ui.separator();
                                }
                                ui.add(
                                    egui::TextEdit::multiline(&mut self.prompt)
                                        .hint_text("Ask anything…")
                                        .desired_rows(3),
                                );
                                ui.horizontal(|ui| {
                                    if ui
                                        .add_enabled(
                                            self.agent_job.is_none() && !self.dirty && self.exists,
                                            egui::Button::new("Send"),
                                        )
                                        .clicked()
                                    {
                                        self.agent_send(ctx);
                                    }
                                    if let Some(j) = &self.agent_job {
                                        if ui.button("Stop").clicked() {
                                            j.cancel();
                                        }
                                    }
                                });
                            }
                            Panel::Runs => {
                                if !self.demo
                                    && self.history_poll.elapsed() > Duration::from_secs(3)
                                {
                                    self.history_poll = Instant::now();
                                    let _ = self.backend.tx.send(Cmd::RunHistory);
                                }
                                if !self.demo {
                                    ui.ctx().request_repaint_after(Duration::from_secs(3));
                                }
                                if ui.button("Refresh job history").clicked() {
                                    let _ = self.backend.tx.send(Cmd::RunHistory);
                                }
                                if let Some(plan) = &self.plan {
                                    ui.collapsing("Plan", |ui| {
                                        ui.monospace(plan.to_string());
                                    });
                                }
                                let mut action = None;
                                for run in self
                                    .run_history
                                    .as_array()
                                    .into_iter()
                                    .flatten()
                                    .filter(|r| r["workflowId"].as_str() == Some(self.id()))
                                {
                                    ui.group(|ui| {
                                        ui.label(run["name"].as_str().unwrap_or("Run"));
                                        let status = run["status"].as_str().unwrap_or("");
                                        let total = run["total"].as_u64().unwrap_or(0);
                                        let done = run["counts"]["completed"].as_u64().unwrap_or(0);
                                        ui.add(
                                            egui::ProgressBar::new(
                                                done as f32 / total.max(1) as f32,
                                            )
                                            .text(format!("{done}/{total} · {status}")),
                                        );
                                        ui.horizontal(|ui| {
                                            let primary = match status {
                                                "running" => Some(("Pause", "pause")),
                                                "paused" => Some(("Resume", "resume")),
                                                "failed" | "interrupted" | "cancelled" => {
                                                    Some(("Retry unfinished", "retry"))
                                                }
                                                _ => None,
                                            };
                                            let mut choice = None;
                                            if let Some((label, a)) = primary {
                                                if ui
                                                    .add_enabled(
                                                        !self.busy,
                                                        egui::Button::new(label),
                                                    )
                                                    .clicked()
                                                {
                                                    choice = Some(a);
                                                }
                                            }
                                            if matches!(status, "running" | "paused")
                                                && ui
                                                    .add_enabled(
                                                        !self.busy,
                                                        egui::Button::new("Cancel"),
                                                    )
                                                    .clicked()
                                            {
                                                choice = Some("cancel");
                                            }
                                            if let (Some(a), Some(id)) =
                                                (choice, run["id"].as_str())
                                            {
                                                action = Some((
                                                    id.to_owned(),
                                                    a.to_owned(),
                                                    run["projectId"].as_str().map(str::to_owned),
                                                ));
                                            }
                                        });
                                    });
                                }
                                if let Some(a) = action {
                                    self.remaining = Value::Null;
                                    if matches!(a.1.as_str(), "retry" | "resume") {
                                        self.usage.refresh();
                                        let _ = self.backend.tx.send(Cmd::Remaining(a.0.clone()));
                                    }
                                    self.run_action = Some(a);
                                }
                                ui.separator();
                                for j in self.jobs.as_array().into_iter().flatten() {
                                    ui.group(|ui| {
                                        ui.label(
                                            j["label"]
                                                .as_str()
                                                .or(j["nodeId"].as_str())
                                                .unwrap_or("Job"),
                                        );
                                        ui.label(j["status"].as_str().unwrap_or(""));
                                        if let Some(e) = j["message"].as_str() {
                                            ui.label(e);
                                        }
                                    });
                                }
                            }
                            Panel::Gallery => {
                                if self.gallery_scope.is_some()
                                    && ui.button("Show all results").clicked()
                                {
                                    self.gallery_scope = None;
                                }
                                let sources = self
                                    .gallery_scope
                                    .as_ref()
                                    .map(|id| graph::upstream(id, &self.graph));
                                let mut paths = HashSet::new();
                                for j in self.jobs.as_array().into_iter().flatten() {
                                    if sources.as_ref().is_some_and(|s| {
                                        !s.contains(j["nodeId"].as_str().unwrap_or(""))
                                    }) {
                                        continue;
                                    }
                                    if j["status"] != "completed" {
                                        continue;
                                    }
                                    if let Some(path) = j["output"].as_str() {
                                        if paths.insert(path.to_owned()) {
                                            if let Some((id, size)) = self.media.get(path) {
                                                let ratio = size[0] as f32 / size[1].max(1) as f32;
                                                let r = ui.add(
                                                    egui::Image::new((
                                                        id,
                                                        egui::vec2(240., (240. / ratio).min(240.)),
                                                    ))
                                                    .sense(egui::Sense::click()),
                                                );
                                                if r.clicked() {
                                                    self.preview = Some(path.to_owned());
                                                }
                                            } else {
                                                ui.label(path.rsplit('/').next().unwrap_or(path));
                                            }
                                        }
                                    }
                                }
                            }
                        });
                });
            });
    }
    fn properties(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.selection.iter().next().cloned() else {
            ui.label("Select a node");
            return;
        };
        let Some(index) = self.graph["nodes"]
            .as_array()
            .and_then(|ns| ns.iter().position(|n| n["id"] == id))
        else {
            return;
        };
        let n = self.graph["nodes"][index].clone();
        ui.label(model::title(&n));
        if ui.button("Edit node controls").clicked() {
            self.edit_node(&id, None);
        }
        let mut data = n["data"].clone();
        let mut changed = false;
        let props = model::properties(&self.schema);
        if let Some(obj) = data.as_object_mut() {
            for (k, v) in obj.iter_mut() {
                if k == "preview" {
                    continue;
                }
                match v {
                    Value::String(s) => {
                        ui.label(k);
                        let before = s.clone();
                        if let Some(options) = props.get(k).and_then(|p| p["enum"].as_array()) {
                            egui::ComboBox::from_id_salt((&id, k))
                                .selected_text(s.as_str())
                                .show_ui(ui, |ui| {
                                    for val in options {
                                        if let Some(t) = val.as_str() {
                                            ui.selectable_value(s, t.to_owned(), t);
                                        }
                                    }
                                });
                        } else if k == "text" || k == "lines" {
                            ui.add(egui::TextEdit::multiline(s).desired_rows(5));
                        } else {
                            ui.text_edit_singleline(s);
                        }
                        changed |= *s != before;
                    }
                    Value::Bool(b) => {
                        changed |= ui.checkbox(b, k).changed();
                    }
                    Value::Number(num) => {
                        let mut x = num.as_f64().unwrap_or(0.);
                        ui.label(k);
                        if ui.add(egui::DragValue::new(&mut x)).changed() {
                            *v = if num.is_i64() || num.is_u64() {
                                json!(x.round() as i64)
                            } else {
                                json!(x)
                            };
                            changed = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        if changed && !self.busy {
            self.checkpoint();
            self.graph["nodes"][index]["data"] = data;
            self.changed();
            self.edit_target = None;
        }
        if self.edit_target.as_deref() != Some(id.as_str()) {
            self.edit_json = serde_json::to_string_pretty(&self.graph["nodes"][index]["data"])
                .unwrap_or_default();
            self.edit_target = Some(id.clone());
        }
        ui.collapsing("Advanced node data (JSON)", |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut self.edit_json)
                    .code_editor()
                    .desired_rows(12),
            );
            if ui
                .add_enabled(!self.busy, egui::Button::new("Apply data"))
                .clicked()
            {
                match serde_json::from_str::<Value>(&self.edit_json) {
                    Ok(v) if v.is_object() => {
                        self.checkpoint();
                        self.graph["nodes"][index]["data"] = v;
                        self.changed();
                    }
                    _ => self.status = "Invalid node object".into(),
                }
            }
        });
        if ui
            .add_enabled(!self.busy, egui::Button::new("Delete selected"))
            .clicked()
        {
            self.delete_selected();
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        // Hard cap: 200 FPS (5 ms min frame interval).
        const MIN_FRAME: Duration = Duration::from_micros(5000);
        let since = self.last_frame.elapsed();
        if since < MIN_FRAME {
            std::thread::sleep(MIN_FRAME - since);
        }
        let now = Instant::now();
        self.frame_ms = now.duration_since(self.last_frame).as_secs_f32() * 1000.;
        self.last_frame = now;
        self.receive();
        if self.dirty
            && self.exists
            && !self.busy
            && self.conflict.is_none()
            && self.gesture.is_none()
            && self.editor.is_none()
            && self.edit_target.is_none()
            && self
                .dirty_since
                .is_some_and(|t| t.elapsed() > Duration::from_millis(1500))
        {
            self.dirty_since = None;
            self.save();
        }
        if self.dirty && self.dirty_since.is_some() {
            ctx.request_repaint_after(Duration::from_millis(400));
        }
        self.agent_drain(ctx);
        self.media.drain(ctx);
        self.handle_drops(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(gray(10)))
            .show(ctx, |ui| self.canvas(ui));
        self.desk_windows(ctx);
        self.export_status(ctx);
        if let Some(msg) = self.desk.error.clone() {
            egui::Window::new("Flow")
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.set_max_width(430.);
                    ui.label(model::short(&msg, 500));
                    if ui.button("Đóng").clicked() {
                        self.desk.error = None;
                    }
                });
        }
        if !self.desk.focus {
            self.rail(ctx);
            self.toolbar(ctx);
            if self.preview.is_none() {
                self.minimap(ctx);
            }
        }
        self.panels(ctx);
        self.workflow_picker(ctx);
        self.prompt_window(ctx);
        self.harness_popover(ctx);
        let blocked = self.busy || self.agent_job.is_some() || self.demo;
        let action = self.studio.tick(
            ctx,
            &self.graph,
            &self.providers,
            &self.list,
            &self.selection,
            blocked,
            self.exists,
            &mut self.media,
        );
        if let Some(action) = action {
            match action {
                studio::Action::OpenWorkflow(id) => {
                    if !self.busy && !self.demo && self.agent_job.is_none() {
                        if self.dirty {
                            self.picker_switch = Some(id);
                        } else {
                            self.switch_workflow(id, false);
                        }
                    }
                }
                studio::Action::ProjectFilter(id) => {
                    self.project_filter = Some(id);
                    self.panel = Some(Panel::Files);
                    self.studio.page = None;
                }
                studio::Action::Focus(id) => {
                    if let Some(n) = self.nodes.iter().find(|n| n.id == id) {
                        self.camera.offset =
                            self.view.size() * 0.5 - n.rect.center().to_vec2() * self.camera.zoom;
                        self.selection = HashSet::from([id]);
                        self.refresh_scene();
                        ctx.request_repaint();
                    }
                }
                studio::Action::RefreshGraph => {
                    let _ = self.backend.tx.send(Cmd::Refresh);
                }
            }
        }
        if let Some(mut draft) = self.editor.take() {
            let mut open = true;
            let mut apply = false;
            let mut cancel = false;
            egui::Window::new("Edit node")
                .id(Id::new("node-editor"))
                .open(&mut open)
                .default_width(460.)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height((ctx.screen_rect().height() - 180.).max(160.))
                        .show(ui, |ui| editor::show(ui, &mut draft, &self.providers));
                    ui.separator();
                    ui.horizontal(|ui| {
                        apply = ui
                            .add_enabled(
                                !self.busy && self.conflict.is_none(),
                                egui::Button::new("Apply changes"),
                            )
                            .clicked();
                        cancel = ui.button("Cancel").clicked();
                    });
                });
            if apply {
                let index = self.graph["nodes"]
                    .as_array()
                    .and_then(|ns| ns.iter().position(|n| n["id"] == draft.node.as_str()));
                if let Some(i) = index {
                    if self.id() == draft.workflow
                        && self.graph["nodes"][i]["data"] == draft.original
                    {
                        if draft.data != draft.original {
                            self.checkpoint();
                            self.graph["nodes"][i]["data"] = draft.data.clone();
                            self.changed();
                            self.edit_target = None;
                        }
                    } else {
                        self.status="Node changed remotely; draft retained. Copy values or cancel and reopen.".into();
                        self.editor = Some(draft);
                    }
                } else {
                    self.status = "Node no longer exists; draft retained.".into();
                    self.editor = Some(draft);
                }
            } else if open && !cancel {
                self.editor = Some(draft);
            }
        }
        if let Some((id, action, project)) = self.run_action.take() {
            let mut close = false;
            egui::Window::new("Confirm run action")
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(format!("{action} run {id}?"));
                    let ready = if matches!(action.as_str(), "retry" | "resume") {
                        self.review_remaining(ui, &id)
                    } else {
                        true
                    };
                    if ui
                        .add_enabled(
                            ready && !self.busy && !self.demo,
                            egui::Button::new("Confirm"),
                        )
                        .clicked()
                    {
                        self.busy = true;
                        let _ = self.backend.tx.send(Cmd::RunAction(
                            id.clone(),
                            action.clone(),
                            project.clone(),
                        ));
                        close = true;
                    }
                    if ui.button("Back").clicked() {
                        close = true;
                    }
                });
            if !close {
                self.run_action = Some((id, action, project));
            }
        }
        if self.run_confirm {
            let mut close = false;
            let node = self
                .run_node
                .as_ref()
                .and_then(|id| self.nodes.iter().find(|n| &n.id == id))
                .cloned();
            let plan = self.plan.clone().unwrap_or(Value::Null);
            let jobs = plan["total"].as_u64().unwrap_or(0);
            let est = node.as_ref().map(|_| self.plan_price(&plan));
            let balance = self
                .usage
                .snapshot()
                .and_then(|u| u["higgsfield"]["credits"].as_f64());
            egui::Window::new("Chạy node này?")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(380.);
                    if let Some(n) = &node {
                        ui.heading(&n.title);
                        ui.label(format!(
                            "{} · {}",
                            n.data["providerId"].as_str().unwrap_or("?"),
                            n.data["model"].as_str().unwrap_or("default")
                        ));
                    }
                    ui.label(format!(
                        "{} job  ·  ảnh {}  ·  video {}  ·  text {}",
                        jobs,
                        plan["imageJobs"].as_u64().unwrap_or(0),
                        plan["videoJobs"].as_u64().unwrap_or(0),
                        plan["textJobs"].as_u64().unwrap_or(0)
                    ));
                    ui.separator();
                    let cost = match est {
                        Some(Some(Some(c))) => Some(c),
                        _ => None,
                    };
                    match est {
                        Some(Some(Some(0.))) => {
                            ui.label(
                                egui::RichText::new("0 credit Higgsfield")
                                    .size(16.)
                                    .color(Color32::from_rgb(150, 220, 160)),
                            );
                        }
                        Some(Some(Some(_))) => {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Ước tính: {} credit Higgsfield",
                                    fmt_credits(cost.unwrap_or(0.))
                                ))
                                .size(18.)
                                .strong()
                                .color(Color32::from_rgb(255, 200, 110)),
                            );
                            if let (Some(b), Some(c)) = (balance, cost) {
                                ui.label(format!(
                                    "Số dư {} → còn {}",
                                    fmt_credits(b),
                                    fmt_credits(b - c)
                                ));
                            }
                        }
                        Some(Some(None)) => {
                            ui.colored_label(
                                Color32::from_rgb(255, 140, 120),
                                "Không ước tính được giá: kiểm tra lại trước khi chạy.",
                            );
                        }
                        _ => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Đang tính giá…");
                            });
                        }
                    }
                    ui.collapsing("Chi tiết plan", |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(180.)
                            .show(ui, |ui| {
                                ui.monospace(
                                    serde_json::to_string_pretty(&plan).unwrap_or_default(),
                                );
                            });
                    });
                    ui.add_space(6.);
                    ui.horizontal(|ui| {
                        let ready = self.plan.is_some()
                            && !self.busy
                            && self.exists
                            && !self.dirty
                            && self.conflict.is_none()
                            && jobs > 0
                            && self.planned.as_ref() == Some(&self.graph)
                            && matches!(est,Some(Some(Some(c))) if c.is_finite() && c>=0.)
                            && cost.zip(balance).is_none_or(|(c, b)| c <= b);
                        if plan["pricing"].is_null() {
                            ui.label("Cần Flow backend 0.4 để kiểm tra giá.");
                        }
                        if self.dirty {
                            ui.label("Lưu rồi lập lại kế hoạch để chạy.");
                        }
                        if ui
                            .add_enabled(
                                ready,
                                egui::Button::new(
                                    egui::RichText::new("▶  Chạy").size(15.).strong(),
                                )
                                .min_size(egui::vec2(120., 32.)),
                            )
                            .clicked()
                        {
                            self.busy = true;
                            let _ = self
                                .backend
                                .tx
                                .send(Cmd::Run(self.graph.clone(), self.plan_options.clone()));
                            close = true;
                        }
                        if ui
                            .add(egui::Button::new("Huỷ").min_size(egui::vec2(80., 32.)))
                            .clicked()
                        {
                            close = true;
                        }
                    });
                });
            if close {
                self.run_confirm = false;
                self.run_node = None;
            }
        }
        if self.conflict.is_some() {
            egui::Window::new("Workflow changed elsewhere")
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label("Your local changes have not been overwritten.");
                    if ui.button("Discard local draft and load remote").clicked() {
                        if let Some(g) = self.conflict.take() {
                            self.base = g.clone();
                            self.pending_remote = None;
                            self.preview = None;
                            self.desk.reset();
                            self.graph = g;
                            self.dirty = false;
                            self.plan = None;
                            self.history.clear();
                            self.redo.clear();
                            self.rebuild();
                        }
                    }
                    if ui
                        .button("Merge and keep local conflicting fields")
                        .clicked()
                    {
                        if let Some(v) = self.conflict.take() {
                            self.graph = sync::merge(&self.base, &self.graph, &v).0;
                            self.base = v;
                            self.changed();
                        }
                    }
                });
        }
        if let Some((node, mut path)) = self.upload.take() {
            let mut open = true;
            let mut submitted = false;
            egui::Window::new("Upload reference")
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label("Absolute path to PNG, JPG or WebP (max 32 MB)");
                    ui.text_edit_singleline(&mut path);
                    if ui
                        .add_enabled(
                            !self.busy && !path.trim().is_empty(),
                            egui::Button::new("Upload"),
                        )
                        .clicked()
                    {
                        self.busy = true;
                        submitted = true;
                        let project = self.graph["projectId"].as_str().map(str::to_owned);
                        let _ = self.backend.tx.send(Cmd::Upload(
                            node.clone(),
                            path.trim().to_owned(),
                            project,
                        ));
                    }
                });
            if open && !submitted {
                self.upload = Some((node, path));
            }
        }
        self.preview_window(ctx);
    }
}
fn main() -> eframe::Result<()> {
    let demo = std::env::args().any(|a| a == "--demo" || a == "--bench");
    let origin = std::env::var("FLOW_ORIGIN").unwrap_or_else(|_| "http://127.0.0.1:4310".into());
    let root = std::env::var("FLOW_ROOT")
        .unwrap_or_else(|_| std::env::var("HOME").unwrap_or_default() + "/flow");
    let options = eframe::NativeOptions {
        wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
            present_mode: eframe::egui_wgpu::wgpu::PresentMode::AutoNoVsync,
            desired_maximum_frame_latency: Some(1),
            ..Default::default()
        },
        renderer: eframe::Renderer::Wgpu,
        vsync: false,
        viewport: egui::ViewportBuilder::default()
            .with_drag_and_drop(true)
            .with_inner_size([1440., 900.])
            .with_min_inner_size([800., 520.]),
        ..Default::default()
    };
    eframe::run_native(
        "Flow Native WGPU",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, origin, root, demo)))),
    )
}

fn fmt_credits(c: f64) -> String {
    if (c - c.round()).abs() < 0.01 {
        format!("{c:.0}")
    } else {
        format!("{c:.1}")
    }
}

fn last_workflow_file() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
        .join(".local/state/flow-wgpu-native/last-workflow")
}

/// Parse an RFC 3339 UTC timestamp ("2026-12-14T17:39:57.000Z") into unix seconds.
fn chrono_like_unix(t: &str) -> Option<i64> {
    let (date, time) = t.split_once('T')?;
    let mut d = date.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let time = time.trim_end_matches('Z');
    let mut tt = time.split(':');
    let (hh, mm) = (
        tt.next()?.parse::<i64>().ok()?,
        tt.next()?.parse::<i64>().ok()?,
    );
    let ss = tt
        .next()
        .and_then(|x| x.split('.').next()?.parse::<i64>().ok())
        .unwrap_or(0);
    // days from civil (Howard Hinnant)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = if y2 >= 0 { y2 } else { y2 - 399 } / 400;
    let yoe = y2 - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + hh * 3600 + mm * 60 + ss)
}
