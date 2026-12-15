//! Native supplementary screens backed by the original Flow API. No network on the UI thread.
use crate::{api::Api, media::Cache};
use eframe::egui::{self, Color32, Id, Rect, Vec2};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::mpsc,
    time::{Duration, Instant},
};

fn strv<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn path_id(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 128
        && v.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}
fn query(path: &str, pairs: &[(&str, &str)]) -> String {
    let mut u = reqwest::Url::parse(&format!("http://localhost{path}")).expect("static API path");
    if !pairs.is_empty() {
        u.query_pairs_mut().extend_pairs(pairs.iter().copied());
    }
    match u.query() {
        Some(q) => format!("{}?{q}", u.path()),
        None => u.path().into(),
    }
}
fn scope(path: &str, project: &str) -> String {
    if project.is_empty() {
        path.into()
    } else {
        query(path, &[("projectId", project)])
    }
}
fn is_media(path: &str) -> bool {
    (path.starts_with("/files/") || path.starts_with("/assets/"))
        && !path.contains("..")
        && !path.contains('\\')
        && !path.contains('?')
        && !path.contains('#')
}
fn video(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    [".mp4", ".webm", ".mov", ".mkv"]
        .iter()
        .any(|e| p.ends_with(e))
}
fn pic(ui: &mut egui::Ui, cache: &mut Cache, path: &str, width: f32) -> Option<egui::Response> {
    if let Some((id, s)) = cache.get(path) {
        Some(
            ui.add(
                egui::Image::new((
                    id,
                    Vec2::new(width, width * s[1] as f32 / s[0].max(1) as f32),
                ))
                .sense(egui::Sense::click()),
            ),
        )
    } else {
        ui.weak("Loading preview / unavailable");
        None
    }
}
struct Request {
    key: String,
    method: reqwest::Method,
    path: String,
    body: Option<Value>,
}
struct Reply {
    key: String,
    value: Result<Value, String>,
}
struct Client {
    tx: mpsc::Sender<Request>,
    rx: mpsc::Receiver<Reply>,
    pending: HashSet<String>,
    data: HashMap<String, Value>,
    errors: HashMap<String, String>,
    polled: HashMap<String, std::time::Instant>,
}
impl Client {
    fn new(api: Api, ctx: egui::Context) -> Self {
        let (tx, requests) = mpsc::channel::<Request>();
        let (out, rx) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(r) = requests.recv() {
                let value = api
                    .request(r.method, &r.path, r.body)
                    .map_err(|e| e.to_string());
                if out.send(Reply { key: r.key, value }).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            tx,
            rx,
            pending: HashSet::new(),
            data: HashMap::new(),
            errors: HashMap::new(),
            polled: HashMap::new(),
        }
    }
    /// Re-fetch `key` every `secs` while the caller keeps drawing it (live lists).
    fn poll(&mut self, key: &str, path: String, secs: u64) {
        let due = self
            .polled
            .get(key)
            .map_or(true, |t| t.elapsed().as_secs() >= secs);
        if due && !self.pending.contains(key) {
            self.polled.insert(key.into(), std::time::Instant::now());
            self.get(key, path);
        }
    }
    fn send(
        &mut self,
        key: &str,
        method: reqwest::Method,
        path: String,
        body: Option<Value>,
    ) -> bool {
        if self.pending.contains(key) {
            return false;
        }
        if self
            .tx
            .send(Request {
                key: key.into(),
                method,
                path,
                body,
            })
            .is_ok()
        {
            self.pending.insert(key.into());
            self.errors.remove(key);
            true
        } else {
            false
        }
    }
    fn get(&mut self, key: &str, path: String) {
        self.send(key, reqwest::Method::GET, path, None);
    }
    fn post(&mut self, key: &str, path: String, body: Value) -> bool {
        self.send(key, reqwest::Method::POST, path, Some(body))
    }
    fn val(&self, key: &str) -> Value {
        self.data.get(key).cloned().unwrap_or(Value::Null)
    }
    fn drain(&mut self) {
        while let Ok(r) = self.rx.try_recv() {
            self.pending.remove(&r.key);
            match r.value {
                Ok(v) => {
                    self.errors.remove(&r.key);
                    self.data.insert(r.key, v);
                }
                Err(e) => {
                    self.errors.insert(r.key, e);
                }
            }
        }
    }
    fn loading(&self, ui: &mut egui::Ui, key: &str) {
        if self.pending.contains(key) {
            ui.spinner();
        }
        if let Some(e) = self.errors.get(key) {
            ui.colored_label(Color32::LIGHT_RED, e);
        }
    }
    fn initial(&mut self, key: &str, path: String) {
        if !self.data.contains_key(key) && !self.errors.contains_key(key) {
            self.get(key, path);
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Projects,
    Styles,
    Settings,
    Image,
    Lineage,
    Agent,
}
pub enum Action {
    OpenWorkflow(String),
    ProjectFilter(String),
    Focus(String),
    RefreshGraph,
}
pub struct Studio {
    client: Client,
    open_project: Option<String>,
    sort_recent: bool,
    show_archived: bool,
    new_project: bool,
    pub page: Option<Page>,
    project: String,
    search: String,
    style_filter: String,
    style_name: String,
    style_prompt: String,
    style_subject: String,
    style_selected: String,
    style_create: bool,
    project_name: String,
    project_root: String,
    asset_path: String,
    asset_scope: String,
    asset_run: String,
    asset_job: String,
    lineage_id: String,
    trail: Vec<String>,
    doc_key: String,
    selected: HashSet<String>,
    comment: String,
    layer_names: HashMap<String, String>,
    edit_prompt: String,
    edit_mode: String,
    edit_color: String,
    edit_strength: f32,
    edit_provider: String,
    edit_model: String,
    prepared: String,
    point_mode: bool,
    show_masks: bool,
    last_editor_poll: Instant,
    agent_scope: String,
    agent_key: String,
    agent_provider: String,
    agent_model: String,
    thinking: String,
    agent_prompt: String,
    last_agent_poll: Instant,
    confirm_agent: Option<(String, String)>,
    confirm_edit: bool,
    confirm_setup: bool,
    origin: String,
    offline: bool,
}
impl Studio {
    pub fn new(api: Api, ctx: egui::Context, offline: bool) -> Self {
        let origin = api.origin().to_owned();
        Self {
            client: Client::new(api, ctx),
            open_project: None,
            sort_recent: true,
            show_archived: false,
            new_project: false,
            page: None,
            project: String::new(),
            search: String::new(),
            style_filter: String::new(),
            style_name: String::new(),
            style_prompt: String::new(),
            style_subject: String::new(),
            style_selected: String::new(),
            style_create: false,
            project_name: String::new(),
            project_root: String::new(),
            asset_path: String::new(),
            asset_scope: String::new(),
            asset_run: String::new(),
            asset_job: String::new(),
            lineage_id: String::new(),
            trail: vec![],
            doc_key: String::new(),
            selected: HashSet::new(),
            comment: String::new(),
            layer_names: HashMap::new(),
            edit_prompt: String::new(),
            edit_mode: "whole".into(),
            edit_color: "#8C735B".into(),
            edit_strength: 1.,
            edit_provider: "codex".into(),
            edit_model: String::new(),
            prepared: String::new(),
            point_mode: false,
            show_masks: true,
            last_editor_poll: Instant::now(),
            agent_scope: String::new(),
            agent_key: String::new(),
            agent_provider: "claude-code".into(),
            agent_model: "default".into(),
            thinking: "inherit".into(),
            agent_prompt: String::new(),
            last_agent_poll: Instant::now(),
            confirm_agent: None,
            confirm_edit: false,
            confirm_setup: false,
            origin,
            offline,
        }
    }
    pub fn show(&mut self, page: Page) {
        self.page = if self.page == Some(page) {
            None
        } else {
            Some(page)
        };
    }
    pub fn open_media(&mut self, page: Page, path: &str, graph: &Value, jobs: &Value) {
        if self.offline || !is_media(path) || video(path) {
            return;
        }
        self.asset_path = path.into();
        self.asset_scope = strv(graph, "projectId").into();
        let job = rows(jobs).find(|j| j["output"] == path);
        self.asset_run = job.map(|j| strv(j, "runId")).unwrap_or("").into();
        self.asset_job = job.map(|j| strv(j, "id")).unwrap_or("").into();
        self.selected.clear();
        self.layer_names.clear();
        self.lineage_id.clear();
        self.trail.clear();
        self.prepared.clear();
        self.confirm_edit = false;
        self.doc_key = format!("doc:{}", uuid::Uuid::new_v4());
        self.page = Some(page);
        if page == Page::Image {
            let mut body = json!({"source":path});
            if !self.asset_scope.is_empty() {
                body["projectId"] = json!(self.asset_scope);
            }
            if !self.asset_run.is_empty() {
                body["runId"] = json!(self.asset_run);
                if !self.asset_job.is_empty() {
                    body["jobId"] = json!(self.asset_job);
                }
            }
            self.client
                .post(&self.doc_key, "/api/image-editors".into(), body);
            self.client.get("sam", "/api/image-editors/status".into());
        } else {
            self.find_asset();
        }
    }
    fn find_asset(&mut self) {
        let s = if self.asset_scope.is_empty() {
            "unassigned"
        } else {
            &self.asset_scope
        };
        let mut q = vec![("projectId", s), ("url", self.asset_path.as_str())];
        if !self.asset_run.is_empty() {
            q.push(("runId", &self.asset_run));
            if !self.asset_job.is_empty() {
                q.push(("jobId", &self.asset_job));
            }
        }
        self.client.get(
            &format!("{}:asset-lookup", self.doc_key),
            query("/api/assets", &q),
        );
    }
    pub fn play(&self, path: &str) -> Result<(), String> {
        if !is_media(path) {
            return Err("Unsupported local media URL".into());
        }
        std::process::Command::new("mpv")
            .args([
                "--no-terminal",
                "--force-window=yes",
                "--hwdec=auto-safe",
                "--",
                &format!("{}{}", self.origin, path),
            ])
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("mpv: {e}; install mpv if missing"))
    }
    pub fn tick(
        &mut self,
        ctx: &egui::Context,
        graph: &Value,
        providers: &Value,
        list: &[Value],
        selection: &HashSet<String>,
        blocked: bool,
        saved: bool,
        media: &mut Cache,
    ) -> Option<Action> {
        self.client.drain();
        let doc_key = &self.doc_key;
        let agent_key = &self.agent_key;
        self.client.data.retain(|k, _| {
            (!k.starts_with("doc:") || k.starts_with(doc_key.as_str()))
                && (!k.starts_with("agent:") || k == agent_key)
        });
        self.client.errors.retain(|k, _| {
            (!k.starts_with("doc:") || k.starts_with(doc_key.as_str()))
                && (!k.starts_with("agent:") || k == agent_key)
        });
        self.project = strv(graph, "projectId").to_owned();
        let page = self.page?;
        if page == Page::Projects && !self.offline {
            return self.projects_page(ctx, list, blocked, media);
        }
        let mut open = true;
        let mut action = None;
        let title = match page {
            Page::Projects => "Projects",
            Page::Styles => "Style gallery",
            Page::Settings => "Settings / providers",
            Page::Image => "Image editor",
            Page::Lineage => "Asset lineage",
            Page::Agent => "Flow Agent",
        };
        egui::Window::new(title)
            .id(Id::new(("studio", title)))
            .open(&mut open)
            .default_width(if page == Page::Agent { 430. } else { 740. })
            .show(ctx, |ui| {
                if self.offline {
                    ui.label("Unavailable in offline benchmark/demo");
                    return;
                }
                egui::ScrollArea::vertical()
                    .max_height((ctx.screen_rect().height() - 150.).max(200.))
                    .show(ui, |ui| {
                        action = match page {
                            Page::Projects => self.projects(ui, list, blocked),
                            Page::Styles => self.styles(ui, media, blocked),
                            Page::Settings => {
                                self.settings(ui, providers);
                                None
                            }
                            Page::Image => {
                                self.image(ui, media, providers);
                                None
                            }
                            Page::Lineage => {
                                self.lineage(ui, media);
                                None
                            }
                            Page::Agent => {
                                self.agent(ui, graph, providers, selection, blocked || !saved)
                            }
                        };
                    });
            });
        if !open {
            self.page = None;
        }
        action
    }
    /// Full-canvas Projects page modelled on the web app: search, sort, archived, card grid with
    /// cover, counts and folder; a project opens its workflow grid.
    fn projects_page(
        &mut self,
        ctx: &egui::Context,
        list: &[Value],
        blocked: bool,
        media: &mut Cache,
    ) -> Option<Action> {
        self.client
            .poll("projects", "/api/projects?archived=all".into(), 3);
        ctx.request_repaint_after(std::time::Duration::from_secs(3));
        let screen = ctx.screen_rect();
        let area = Rect::from_min_max(egui::pos2(62., 0.), screen.max);
        let mut action = None;
        let gray = |v: u8| Color32::from_gray(v);
        egui::Area::new(Id::new("projects-page"))
            .fixed_pos(area.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                ui.set_min_size(area.size());
                ui.painter().rect_filled(area, 0., gray(10));
                let pad = ((area.width() - 1180.) / 2.).max(36.);
                let inner = Rect::from_min_max(
                    area.min + egui::vec2(pad, 70.),
                    egui::pos2(area.max.x - pad, area.max.y - 110.),
                );
                let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));
                let ui = &mut ui;
                let projects = self.client.val("projects");
                let opened = self
                    .open_project
                    .clone()
                    .and_then(|id| rows(&projects).find(|p| strv(p, "id") == id).cloned());
                // Header
                ui.horizontal(|ui| {
                    if let Some(p) = &opened {
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("←  Projects").size(15.))
                                    .frame(false),
                            )
                            .clicked()
                        {
                            self.open_project = None;
                        }
                        ui.label(
                            egui::RichText::new(strv(p, "name"))
                                .size(30.)
                                .color(gray(240)),
                        );
                    } else {
                        ui.label(egui::RichText::new("Projects").size(34.).color(gray(240)));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if opened.is_none()
                            && ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("＋  New project")
                                            .size(13.)
                                            .color(gray(20)),
                                    )
                                    .fill(gray(236))
                                    .corner_radius(8.)
                                    .min_size(egui::vec2(120., 38.)),
                                )
                                .clicked()
                        {
                            self.new_project = !self.new_project;
                        }
                        if ui
                            .add(egui::Button::new(egui::RichText::new("⟳").size(16.)).frame(false))
                            .on_hover_text("Refresh")
                            .clicked()
                        {
                            self.client
                                .get("projects", "/api/projects?archived=all".into());
                        }
                    });
                });
                ui.add_space(26.);
                // Search + sort + archived
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 330.).max(200.);
                    egui::Frame::new()
                        .fill(gray(17))
                        .stroke(egui::Stroke::new(1_f32, gray(56)))
                        .corner_radius(8.)
                        .inner_margin(egui::Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.search)
                                    .hint_text("Search projects, workflows, or folders…")
                                    .frame(false)
                                    .desired_width(w - 26.)
                                    .font(egui::FontId::proportional(13.)),
                            );
                        });
                    ui.add_space(6.);
                    let label = if self.sort_recent {
                        "Recent activity"
                    } else {
                        "Name"
                    };
                    egui::Frame::new()
                        .fill(gray(17))
                        .stroke(egui::Stroke::new(1_f32, gray(56)))
                        .corner_radius(8.)
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.set_min_width(160.);
                            ui.menu_button(
                                egui::RichText::new(format!("{label}   ⏷")).size(12.5),
                                |ui| {
                                    if ui
                                        .selectable_label(self.sort_recent, "Recent activity")
                                        .clicked()
                                    {
                                        self.sort_recent = true;
                                        ui.close_menu();
                                    }
                                    if ui.selectable_label(!self.sort_recent, "Name").clicked() {
                                        self.sort_recent = false;
                                        ui.close_menu();
                                    }
                                },
                            );
                        });
                    ui.add_space(6.);
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("Archived").size(12.5))
                                .selected(self.show_archived)
                                .corner_radius(8.)
                                .min_size(egui::vec2(92., 40.)),
                        )
                        .clicked()
                    {
                        self.show_archived = !self.show_archived;
                    }
                });
                ui.add_space(26.);
                self.client.loading(ui, "projects");
                let needle = self.search.to_lowercase();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let avail = ui.available_width();
                        let cols = ((avail + 24.) / (300. + 24.)).floor().max(1.) as usize;
                        let card_w = (avail - 24. * (cols as f32 - 1.)) / cols as f32;
                        if let Some(p) = &opened {
                            // Workflow grid of one project
                            let pid = strv(p, "id");
                            let wfs: Vec<&Value> = list
                                .iter()
                                .filter(|w| w["projectId"] == pid)
                                .filter(|w| strv(w, "name").to_lowercase().contains(&needle))
                                .collect();
                            for chunk in wfs.chunks(cols) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 24.;
                                    for w in chunk {
                                        let (r, resp) = ui.allocate_exact_size(
                                            egui::vec2(card_w, 120.),
                                            egui::Sense::click(),
                                        );
                                        let p = ui.painter();
                                        p.rect(
                                            r,
                                            12.,
                                            gray(if resp.hovered() { 22 } else { 16 }),
                                            egui::Stroke::new(
                                                1_f32,
                                                gray(if resp.hovered() { 90 } else { 52 }),
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                        p.text(
                                            r.min + egui::vec2(22., 24.),
                                            egui::Align2::LEFT_TOP,
                                            strv(w, "name"),
                                            egui::FontId::proportional(16.),
                                            gray(235),
                                        );
                                        p.text(
                                            r.min + egui::vec2(22., 56.),
                                            egui::Align2::LEFT_TOP,
                                            format!(
                                                "{} nodes",
                                                w["nodeCount"].as_u64().unwrap_or(0)
                                            ),
                                            egui::FontId::proportional(11.),
                                            gray(150),
                                        );
                                        p.text(
                                            r.min + egui::vec2(22., 84.),
                                            egui::Align2::LEFT_TOP,
                                            strv(w, "id"),
                                            egui::FontId::monospace(10.5),
                                            gray(120),
                                        );
                                        p.text(
                                            r.right_top() + egui::vec2(-22., 24.),
                                            egui::Align2::RIGHT_TOP,
                                            "↗",
                                            egui::FontId::proportional(15.),
                                            gray(200),
                                        );
                                        if resp.clicked() && !blocked {
                                            action =
                                                Some(Action::OpenWorkflow(strv(w, "id").into()));
                                        }
                                    }
                                });
                                ui.add_space(24.);
                            }
                            return;
                        }
                        let mut ps: Vec<&Value> = rows(&projects)
                            .filter(|p| (p["archived"] == true) == self.show_archived)
                            .filter(|p| {
                                needle.is_empty()
                                    || strv(p, "name").to_lowercase().contains(&needle)
                                    || strv(p, "root").to_lowercase().contains(&needle)
                                    || p["workflowNames"].as_array().is_some_and(|ns| {
                                        ns.iter().any(|n| {
                                            n.as_str()
                                                .unwrap_or("")
                                                .to_lowercase()
                                                .contains(&needle)
                                        })
                                    })
                            })
                            .collect();
                        if self.sort_recent {
                            ps.sort_by(|a, b| {
                                strv(b, "lastActivityAt").cmp(strv(a, "lastActivityAt"))
                            });
                        } else {
                            ps.sort_by_key(|p| strv(p, "name").to_lowercase());
                        }
                        if ps.is_empty() {
                            ui.label(egui::RichText::new("No projects").color(gray(140)));
                        }
                        for chunk in ps.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 24.;
                                for p in chunk {
                                    let (r, resp) = ui.allocate_exact_size(
                                        egui::vec2(card_w, 330.),
                                        egui::Sense::click(),
                                    );
                                    let painter = ui.painter();
                                    painter.rect(
                                        r,
                                        12.,
                                        gray(if resp.hovered() { 20 } else { 15 }),
                                        egui::Stroke::new(
                                            1_f32,
                                            gray(if resp.hovered() { 96 } else { 56 }),
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    let cover = Rect::from_min_size(
                                        r.min + egui::vec2(6., 6.),
                                        egui::vec2(r.width() - 12., 152.),
                                    );
                                    painter.rect_filled(cover, 8., gray(26));
                                    if let Some((tex, size)) =
                                        p["cover"].as_str().and_then(|c| media.get_preview(c))
                                    {
                                        let a = size[0] as f32 / size[1].max(1) as f32;
                                        let t = cover.width() / cover.height();
                                        let uv = if a > t {
                                            let w = t / a;
                                            Rect::from_min_max(
                                                egui::pos2((1. - w) / 2., 0.),
                                                egui::pos2((1. + w) / 2., 1.),
                                            )
                                        } else {
                                            let h = a / t;
                                            Rect::from_min_max(
                                                egui::pos2(0., (1. - h) / 2.),
                                                egui::pos2(1., (1. + h) / 2.),
                                            )
                                        };
                                        painter.image(tex, cover, uv, Color32::WHITE);
                                    } else {
                                        painter.text(
                                            cover.center(),
                                            egui::Align2::CENTER_CENTER,
                                            "▭",
                                            egui::FontId::proportional(30.),
                                            gray(100),
                                        );
                                    }
                                    let x = r.left() + 26.;
                                    painter.text(
                                        egui::pos2(x, cover.bottom() + 22.),
                                        egui::Align2::LEFT_TOP,
                                        strv(p, "name"),
                                        egui::FontId::proportional(17.),
                                        gray(238),
                                    );
                                    painter.text(
                                        egui::pos2(r.right() - 26., cover.bottom() + 24.),
                                        egui::Align2::RIGHT_TOP,
                                        "↗",
                                        egui::FontId::proportional(15.),
                                        gray(200),
                                    );
                                    let mut counts = format!(
                                        "{} workflows     {} images",
                                        p["workflowCount"].as_u64().unwrap_or(0),
                                        p["imageCount"].as_u64().unwrap_or(0)
                                    );
                                    if let Some(v) = p["videoCount"].as_u64().filter(|v| *v > 0) {
                                        counts += &format!("     {v} videos");
                                    }
                                    painter.text(
                                        egui::pos2(x, cover.bottom() + 56.),
                                        egui::Align2::LEFT_TOP,
                                        counts,
                                        egui::FontId::proportional(11.),
                                        gray(160),
                                    );
                                    painter.text(
                                        egui::pos2(x - 6., cover.bottom() + 102.),
                                        egui::Align2::LEFT_TOP,
                                        "Local folder",
                                        egui::FontId::proportional(10.5),
                                        gray(130),
                                    );
                                    let copy = Rect::from_min_size(
                                        egui::pos2(r.right() - 76., cover.bottom() + 96.),
                                        egui::vec2(56., 24.),
                                    );
                                    let copy_resp = ui.interact(
                                        copy,
                                        Id::new(("copy", strv(p, "id"))),
                                        egui::Sense::click(),
                                    );
                                    painter.text(
                                        copy.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "Copy",
                                        egui::FontId::proportional(10.5),
                                        gray(if copy_resp.hovered() { 235 } else { 160 }),
                                    );
                                    if copy_resp.clicked() {
                                        ui.ctx().copy_text(strv(p, "root").to_owned());
                                    }
                                    let path_r = Rect::from_min_max(
                                        egui::pos2(x - 6., cover.bottom() + 126.),
                                        egui::pos2(r.right() - 20., r.bottom() - 10.),
                                    );
                                    let galley = painter.layout(
                                        strv(p, "root").to_owned(),
                                        egui::FontId::monospace(10.5),
                                        gray(190),
                                        path_r.width(),
                                    );
                                    painter.with_clip_rect(path_r).galley(
                                        path_r.min,
                                        galley,
                                        gray(190),
                                    );
                                    if resp.clicked() && !copy_resp.clicked() {
                                        self.open_project = Some(strv(p, "id").to_owned());
                                        self.search.clear();
                                    }
                                }
                            });
                            ui.add_space(24.);
                        }
                    });
            });
        if self.new_project {
            let mut open = true;
            egui::Window::new("New project")
                .open(&mut open)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("Project name");
                    ui.text_edit_singleline(&mut self.project_name);
                    ui.label("Existing project directory (absolute path)");
                    ui.text_edit_singleline(&mut self.project_root);
                    if ui
                        .add_enabled(
                            !self.project_name.trim().is_empty() && self.project_root.starts_with('/'),
                            egui::Button::new("Create project"),
                        )
                        .clicked()
                    {
                        self.client.post(
                            "project-created",
                            "/api/projects".into(),
                            json!({"name":self.project_name,"root":self.project_root,"kind":"project"}),
                        );
                    }
                    self.client.loading(ui, "project-created");
                });
            if !open {
                self.new_project = false;
            }
        }
        if self.client.data.remove("project-created").is_some() {
            self.new_project = false;
            self.client
                .get("projects", "/api/projects?archived=all".into());
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.open_project.is_some() {
                self.open_project = None;
            } else {
                self.page = None;
            }
        }
        if action.is_some() {
            self.page = None;
            self.open_project = None;
        }
        action
    }
    fn projects(&mut self, ui: &mut egui::Ui, list: &[Value], blocked: bool) -> Option<Action> {
        self.client.initial("projects", "/api/projects".into());
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.search);
            if ui.button("Refresh").clicked() {
                self.client.get("projects", "/api/projects".into());
            }
        });
        self.client.loading(ui, "projects");
        let mut action = None;
        let projects = self.client.val("projects");
        for p in rows(&projects) {
            let name = strv(p, "name");
            let id = strv(p, "id");
            if !name.to_lowercase().contains(&self.search.to_lowercase()) {
                continue;
            }
            ui.group(|ui| {
                ui.heading(name);
                ui.weak(strv(p, "root"));
                ui.label(format!(
                    "{} workflows · {} images",
                    p["workflowCount"], p["imageCount"]
                ));
                if ui
                    .add_enabled(!blocked, egui::Button::new("Filter workflow list"))
                    .clicked()
                {
                    action = Some(Action::ProjectFilter(id.into()));
                }
                for w in list.iter().filter(|w| w["projectId"] == id) {
                    if ui
                        .add_enabled(!blocked, egui::Button::new(strv(w, "name")))
                        .clicked()
                    {
                        action = Some(Action::OpenWorkflow(strv(w, "id").into()));
                    }
                }
            });
        }
        ui.separator();
        ui.collapsing("Create project", |ui| {
            ui.label("Project name");
            ui.text_edit_singleline(&mut self.project_name);
            ui.label("Existing project directory (absolute path)");
            ui.text_edit_singleline(&mut self.project_root);
            if ui
                .add_enabled(
                    !self.project_name.trim().is_empty() && self.project_root.starts_with('/'),
                    egui::Button::new("Create project"),
                )
                .clicked()
            {
                self.client.post(
                    "project-created",
                    "/api/projects".into(),
                    json!({"name":self.project_name,"root":self.project_root,"kind":"project"}),
                );
            }
            self.client.loading(ui, "project-created");
        });
        if self.client.data.remove("project-created").is_some() {
            self.client.get("projects", "/api/projects".into());
        }
        action
    }
    fn styles(&mut self, ui: &mut egui::Ui, media: &mut Cache, blocked: bool) -> Option<Action> {
        self.client.initial("styles", "/api/styles".into());
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.style_filter);
            if ui.button("Search / refresh").clicked() {
                // Keyword filtering is local; do not invoke embedding search just for browsing.
                self.client.get("styles", "/api/styles".into());
            }
            if ui.button("New style").clicked() {
                self.style_create = !self.style_create;
            }
        });
        self.client.loading(ui, "styles");
        let all = self.client.val("styles");
        for s in rows(&all["styles"]) {
            let name = strv(s, "name");
            let id = strv(s, "id");
            if !format!(
                "{} {} {}",
                name,
                strv(s, "category"),
                strv(s, "description")
            )
            .to_lowercase()
            .contains(&self.style_filter.to_lowercase())
            {
                continue;
            }
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.heading(name);
                    ui.weak(strv(s, "category"));
                    if ui
                        .button(if s["favorite"] == true { "★" } else { "☆" })
                        .clicked()
                        && path_id(id)
                    {
                        self.client.send(
                            "style-favorite",
                            reqwest::Method::PUT,
                            format!("/api/styles/{id}/favorite"),
                            Some(json!({"favorite":s["favorite"]!=true})),
                        );
                    }
                });
                ui.label(strv(s, "description"));
                ui.horizontal_wrapped(|ui| {
                    for r in rows(&s["references"]).take(4) {
                        let _ = pic(ui, media, strv(r, "url"), 90.);
                    }
                });
                if ui.button("Details / use style").clicked() {
                    self.style_selected = id.into();
                }
                if self.style_selected == id {
                    ui.label(strv(s, "prompt"));
                    ui.label("Subject for new workflow");
                    ui.text_edit_multiline(&mut self.style_subject);
                    if ui
                        .add_enabled(
                            !blocked && path_id(id),
                            egui::Button::new("Create workflow from style (does not run)"),
                        )
                        .clicked()
                    {
                        let mut v = json!({"subject":self.style_subject});
                        if !self.project.is_empty() {
                            v["projectId"] = json!(self.project);
                        }
                        self.client.post(
                            "style-workflow",
                            format!("/api/styles/{id}/workflows"),
                            v,
                        );
                    }
                }
            });
        }
        if self.style_create {
            ui.separator();
            ui.label("Name");
            ui.text_edit_singleline(&mut self.style_name);
            ui.label("Style prompt");
            ui.text_edit_multiline(&mut self.style_prompt);
            if ui
                .add_enabled(
                    !self.style_name.trim().is_empty() && !self.style_prompt.trim().is_empty(),
                    egui::Button::new("Save style"),
                )
                .clicked()
            {
                self.client.post(
                    "style-created",
                    "/api/styles".into(),
                    json!({"name":self.style_name,"prompt":self.style_prompt}),
                );
            }
        }
        for key in ["style-created", "style-favorite", "style-workflow"] {
            self.client.loading(ui, key);
        }
        let created = self.client.data.remove("style-created").is_some();
        let favorited = self.client.data.remove("style-favorite").is_some();
        if created || favorited {
            self.client.get("styles", "/api/styles".into());
        }
        if let Some(v) = self.client.data.remove("style-workflow") {
            let id = strv(&v, "id");
            if path_id(id) {
                return Some(Action::OpenWorkflow(id.into()));
            }
        }
        None
    }
    fn settings(&mut self, ui: &mut egui::Ui, providers: &Value) {
        ui.label("Existing Flow providers · authentication stays in Flow / CLI");
        if ui.button("Refresh provider catalog").clicked() {
            self.client.get("provider-list", "/api/providers".into());
        }
        self.client.loading(ui, "provider-list");
        let fresh = self.client.val("provider-list");
        let list = if fresh.is_array() { &fresh } else { providers };
        for p in rows(list) {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.strong(strv(p, "name"));
                    ui.colored_label(
                        if p["ready"] == true {
                            Color32::LIGHT_GREEN
                        } else {
                            Color32::GRAY
                        },
                        if p["ready"] == true {
                            "Ready"
                        } else {
                            "Unavailable"
                        },
                    );
                });
                ui.weak(strv(p, "id"));
                ui.label(strv(p, "message"));
                ui.collapsing("Models", |ui| {
                    for m in rows(&p["modelDetails"]) {
                        ui.label(strv(m, "id"));
                    }
                    for m in rows(&p["models"]) {
                        if let Some(m) = m.as_str() {
                            ui.label(m);
                        }
                    }
                });
            });
        }
        ui.separator();
        ui.label("SAM model");
        if ui.button("Check SAM status").clicked() {
            self.client.get("sam", "/api/image-editors/status".into());
        }
        self.client.loading(ui, "sam");
        let s = self.client.val("sam");
        ui.label(strv(&s, "status"));
        ui.label(strv(&s, "message"));
        ui.weak("Provider credential editing is not ported; use the existing Flow settings for authentication.");
    }
    fn lineage(&mut self, ui: &mut egui::Ui, media: &mut Cache) {
        if self.lineage_id.is_empty() {
            let lookup_key = format!("{}:asset-lookup", self.doc_key);
            let result = self.client.val(&lookup_key);
            let arr = result.as_array().or_else(|| result["assets"].as_array());
            if let Some(a) = arr {
                let exact = a
                    .iter()
                    .find(|v| {
                        v["url"] == self.asset_path.as_str()
                            && (!self.asset_run.is_empty()
                                && v["origin"]["runId"] == self.asset_run.as_str()
                                && (self.asset_job.is_empty()
                                    || v["origin"]["jobId"] == self.asset_job.as_str()))
                    })
                    .or_else(|| {
                        a.iter().find(|v| {
                            v["url"] == self.asset_path.as_str() && v["origin"]["role"] == "final"
                        })
                    })
                    .or_else(|| a.iter().find(|v| v["url"] == self.asset_path.as_str()));
                if let Some(v) = exact {
                    self.lineage_id = strv(v, "id").into();
                } else {
                    ui.label("No saved asset matches this media.");
                }
            }
            self.client.loading(ui, &lookup_key);
        }
        if !path_id(&self.lineage_id) {
            return;
        }
        let key = format!("lineage:{}", self.lineage_id);
        let project = if self.asset_scope.is_empty() {
            "unassigned"
        } else {
            &self.asset_scope
        };
        let url = scope(&format!("/api/assets/{}/lineage", self.lineage_id), project);
        self.client.initial(&key, url.clone());
        if ui.button("Refresh").clicked() {
            self.client.get(&key, url);
        }
        if !self.trail.is_empty() && ui.button("Back").clicked() {
            if let Some(id) = self.trail.pop() {
                self.lineage_id = id;
            }
        }
        self.client.loading(ui, &key);
        let v = self.client.val(&key);
        let mut next = None;
        for a in std::iter::once(&v["asset"]).chain(rows(&v["ancestors"])) {
            if a.is_null() {
                continue;
            }
            ui.group(|ui| {
                let _ = pic(ui, media, strv(a, "url"), 170.);
                ui.strong(
                    a["generation"]["nodeLabel"]
                        .as_str()
                        .or(a["displayName"].as_str())
                        .unwrap_or("Asset"),
                );
                ui.label(format!(
                    "{} · {}",
                    strv(&a["generation"], "providerId"),
                    strv(&a["generation"], "model")
                ));
                ui.collapsing("Instructions / provenance", |ui| {
                    ui.label(strv(&a["generation"], "instructions"));
                    ui.label(strv(&a["annotations"], "caption"));
                });
                if a["id"] != self.lineage_id.as_str() && ui.button("Inspect source").clicked() {
                    next = Some(strv(a, "id").to_owned());
                }
            });
        }
        if let Some(id) = next {
            if path_id(&id) {
                self.trail.push(self.lineage_id.clone());
                self.lineage_id = id;
            }
        }
        for m in rows(&v["missing"]) {
            ui.weak(strv(m, "reason"));
        }
    }
    fn image(&mut self, ui: &mut egui::Ui, media: &mut Cache, providers: &Value) {
        let key = self.doc_key.clone();
        self.client.loading(ui, &key);
        let mut doc = self.client.val(&key);
        let prep_key = format!("{key}:prepare");
        let send_key = format!("{key}:send");
        for result_key in [&prep_key, &send_key] {
            if let Some(v) = self.client.data.remove(result_key) {
                if v["editor"].is_object() {
                    doc = v["editor"].clone();
                    self.client.data.insert(key.clone(), doc.clone());
                }
                if result_key == &prep_key {
                    self.prepared = strv(&v["request"], "id").into();
                } else {
                    self.prepared.clear();
                }
            }
            self.client.loading(ui, result_key);
        }
        let id = strv(&doc, "id");
        if !path_id(id) {
            return;
        }
        let base = format!("/api/image-editors/{id}");
        let project = self.asset_scope.clone();
        let sam = self.client.val("sam");
        let status = strv(&doc["segmentation"], "status");
        ui.horizontal(|ui| {
            ui.label(format!(
                "{} × {} · revision {}",
                doc["width"], doc["height"], doc["revision"]
            ));
            if ui.button("Refresh").clicked() {
                self.client.get(&key, scope(&base, &project));
                self.client.get("sam", "/api/image-editors/status".into());
            }
        });
        let pending = self.client.pending.contains(&key)
            || self.client.pending.contains(&prep_key)
            || self.client.pending.contains(&send_key);
        let busy = pending
            || matches!(
                status,
                "queued" | "running" | "analyzing" | "segmenting" | "pending"
            );
        if busy
            || matches!(
                strv(&sam, "status"),
                "installing" | "downloading" | "running"
            )
        {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
            if self.last_editor_poll.elapsed() > Duration::from_secs(1) && !pending {
                self.last_editor_poll = Instant::now();
                self.client.get(&key, scope(&base, &project));
                self.client.get("sam", "/api/image-editors/status".into());
            }
        }
        ui.horizontal(|ui| {
            ui.label(format!("SAM: {} · {}", strv(&sam, "status"), status));
            if ui.button("Check SAM").clicked() {
                self.client.get("sam", "/api/image-editors/status".into());
            }
            if sam["ready"] != true && ui.button("Install SAM model…").clicked() {
                self.confirm_setup = true;
            }
            if ui
                .add_enabled(
                    !busy && sam["ready"] == true,
                    egui::Button::new("Detect regions"),
                )
                .clicked()
            {
                self.client.post(
                    &key,
                    scope(&format!("{base}/segments"), &project),
                    json!({"names":false}),
                );
            }
        });
        if self.confirm_setup {
            ui.group(|ui|{ui.label("Download and install the SAM model using the existing Flow backend? This can use disk space and network bandwidth.");if ui.button("Install").clicked(){self.client.post("sam","/api/image-editors/setup".into(),json!({}));self.confirm_setup=false;}if ui.button("Back").clicked(){self.confirm_setup=false;}});
        }
        ui.checkbox(&mut self.point_mode, "Click image to detect an object");
        ui.checkbox(
            &mut self.show_masks,
            "Show regions (up to 16 masks at once)",
        );
        ui.label(strv(&doc["segmentation"], "error"));
        let source = strv(&doc["source"], "url");
        let image_width = ui.available_width().min(680.).max(100.);
        if let Some(response) = media.get_preview(source).map(|(tex, sz)| {
            ui.add(
                egui::Image::new((
                    tex,
                    Vec2::new(
                        image_width,
                        image_width * sz[1] as f32 / sz[0].max(1) as f32,
                    ),
                ))
                .sense(egui::Sense::click()),
            )
        }) {
            let rect = response.rect;
            let size = Vec2::new(
                doc["width"].as_f64().unwrap_or(1.).max(1.) as f32,
                doc["height"].as_f64().unwrap_or(1.).max(1.) as f32,
            );
            let pointer = response.interact_pointer_pos();
            if response.clicked() && self.point_mode && !busy && sam["ready"] == true {
                if let Some(p) = pointer {
                    let delta = p - rect.min;
                    let d = Vec2::new(
                        delta.x / rect.width().max(1.),
                        delta.y / rect.height().max(1.),
                    );
                    self.client.post(
                        &key,
                        scope(&format!("{base}/segments"), &project),
                        json!({"point":{"x":d.x.clamp(0.,1.),"y":d.y.clamp(0.,1.)},"names":false}),
                    );
                }
            }
            let mut hit = None;
            let mut drawn_masks = 0;
            for region in rows(&doc["regions"]) {
                let rid = strv(region, "id");
                if region["visible"] == false {
                    continue;
                }
                let chosen = self.selected.contains(rid);
                if (chosen || self.show_masks) && drawn_masks < 16 {
                    drawn_masks += 1;
                    let mask = strv(region, "mask");
                    if let Some((tex, _)) = media.get_mask(mask) {
                        ui.painter().image(
                            tex,
                            rect,
                            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                            Color32::from_white_alpha(if chosen { 180 } else { 75 }),
                        );
                    }
                }
                if let Some(b) = region["bbox"].as_array().filter(|b| b.len() == 4) {
                    let n = |i: usize| b[i].as_f64().unwrap_or(0.) as f32;
                    let r = Rect::from_min_size(
                        rect.min
                            + Vec2::new(
                                n(0) / size.x * rect.width(),
                                n(1) / size.y * rect.height(),
                            ),
                        Vec2::new(n(2) / size.x * rect.width(), n(3) / size.y * rect.height()),
                    );
                    if chosen {
                        ui.painter().rect_stroke(
                            r,
                            0.,
                            egui::Stroke::new(1_f32, Color32::LIGHT_BLUE),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if !self.point_mode
                        && region["locked"] != true
                        && response.clicked()
                        && pointer.is_some_and(|p| r.contains(p))
                    {
                        hit = Some(rid.to_owned());
                    }
                }
            }
            if let Some(id) = hit {
                let additive = ui.input(|i| i.modifiers.shift);
                if !additive {
                    let was = self.selected.contains(&id) && self.selected.len() == 1;
                    self.selected.clear();
                    if !was {
                        self.selected.insert(id);
                    }
                } else if !self.selected.remove(&id) {
                    self.selected.insert(id);
                }
            }
        }
        ui.separator();
        ui.label("Layers · click region or select from list");
        for r in rows(&doc["regions"]) {
            let rid = strv(r, "id");
            let mut checked = self.selected.contains(rid);
            ui.horizontal(|ui|{if ui.add_enabled(r["locked"]!=true,egui::Checkbox::new(&mut checked,strv(r,"label"))).changed(){if checked{self.selected.insert(rid.into());}else{self.selected.remove(rid);}}if ui.add_enabled(!busy,egui::Button::new(if r["visible"]==false{"Show"}else{"Hide"})).clicked(){self.client.send(&key,reqwest::Method::PATCH,scope(&base,&project),Some(json!({"revision":doc["revision"],"layer":{"id":rid,"visible":r["visible"]==false}})));}if ui.add_enabled(!busy,egui::Button::new(if r["locked"]==true{"Unlock"}else{"Lock"})).clicked(){self.client.send(&key,reqwest::Method::PATCH,scope(&base,&project),Some(json!({"revision":doc["revision"],"layer":{"id":rid,"locked":r["locked"]!=true}})));}});
        }
        ui.collapsing("Rename / reorder layers",|ui|{let order:Vec<String>=rows(&doc["regions"]).map(|r|strv(r,"id").to_owned()).collect();for (i,r) in rows(&doc["regions"]).enumerate(){let rid=strv(r,"id");ui.push_id(rid,|ui|{ui.horizontal(|ui|{let draft=self.layer_names.entry(rid.into()).or_insert_with(||strv(r,"label").into());ui.text_edit_singleline(draft);if ui.add_enabled(!busy&&!draft.trim().is_empty(),egui::Button::new("Rename")).clicked(){self.client.send(&key,reqwest::Method::PATCH,scope(&base,&project),Some(json!({"revision":doc["revision"],"layer":{"id":rid,"label":draft.trim()}})));}let up=ui.add_enabled(!busy&&i>0,egui::Button::new("↑")).clicked();let down=ui.add_enabled(!busy&&i+1<order.len(),egui::Button::new("↓")).clicked();if up||down{let mut next=order.clone();next.swap(i,if up{i-1}else{i+1});self.client.send(&key,reqwest::Method::PATCH,scope(&base,&project),Some(json!({"revision":doc["revision"],"order":next})));}});});}});
        self.selected.retain(|id| {
            rows(&doc["regions"]).any(|r| r["id"] == id.as_str() && r["locked"] != true)
        });
        ui.text_edit_multiline(&mut self.comment);
        if ui
            .add_enabled(
                !busy && !self.selected.is_empty() && !self.comment.trim().is_empty(),
                egui::Button::new("Add region comment"),
            )
            .clicked()
        {
            if self.client.send(&key,reqwest::Method::PATCH,scope(&base,&project),Some(json!({"revision":doc["revision"],"comment":{"regionIds":self.selected,"text":self.comment}}))){self.comment.clear();}
        }
        for c in rows(&doc["comments"]) {
            ui.horizontal(|ui|{ui.label(strv(c,"text"));if ui.add_enabled(!busy,egui::Button::new(if c["resolved"]==true{"Reopen"}else{"Resolve"})).clicked(){self.client.send(&key,reqwest::Method::PATCH,scope(&base,&project),Some(json!({"revision":doc["revision"],"resolve":{"id":c["id"],"resolved":c["resolved"]!=true}})));}});
        }
        ui.separator();
        ui.heading("Prepare edit");
        egui::ComboBox::from_id_salt("image-edit-mode")
            .selected_text(&self.edit_mode)
            .show_ui(ui, |ui| {
                for m in ["whole", "region", "recolor"] {
                    ui.selectable_value(&mut self.edit_mode, m.into(), m);
                }
            });
        ui.text_edit_multiline(&mut self.edit_prompt);
        if self.edit_mode == "recolor" {
            ui.horizontal(|ui| {
                ui.label("Color #RRGGBB");
                ui.text_edit_singleline(&mut self.edit_color);
            });
            ui.add(egui::Slider::new(&mut self.edit_strength, 0.0..=1.0).text("Strength"));
        } else {
            provider_picker(
                ui,
                providers,
                "image",
                &mut self.edit_provider,
                &mut self.edit_model,
                "edit-provider",
            );
        }
        let can_prepare = !busy
            && self.prepared.is_empty()
            && (self.edit_mode == "whole" || !self.selected.is_empty());
        if ui
            .add_enabled(
                can_prepare,
                egui::Button::new("Prepare request (no generation)"),
            )
            .clicked()
        {
            let mut v = json!({"revision":doc["revision"],"mode":self.edit_mode,"instructions":self.edit_prompt,"regionIds":self.selected,"count":1,"providerId":self.edit_provider});
            if !self.edit_model.is_empty() && self.edit_model != "default" {
                v["model"] = json!(self.edit_model);
            }
            if self.edit_mode == "recolor" {
                v["color"] = json!(self.edit_color);
                v["strength"] = json!(self.edit_strength);
            }
            self.client
                .post(&prep_key, scope(&format!("{base}/requests"), &project), v);
        }
        if !self.prepared.is_empty() {
            ui.label(format!("Prepared request: {}", self.prepared));
            if ui
                .add_enabled(!busy, egui::Button::new("Send prepared request…"))
                .clicked()
            {
                self.confirm_edit = true;
            }
            if ui.button("Clear selection of request").clicked() {
                self.prepared.clear();
                self.confirm_edit = false;
            }
        }
        if self.confirm_edit && path_id(&self.prepared) {
            ui.group(|ui|{ui.colored_label(Color32::YELLOW,"Run this prepared edit? AI generation may use credits. Recolor uses the existing local backend operation.");if ui.add_enabled(!busy,egui::Button::new("Confirm send")).clicked(){self.client.post(&send_key,scope(&format!("{base}/requests/{}/send",self.prepared),&project),json!({}));self.confirm_edit=false;}if ui.button("Cancel").clicked(){self.confirm_edit=false;}});
        }
        ui.collapsing("Previous requests", |ui| {
            for r in rows(&doc["requests"]) {
                ui.horizontal(|ui| {
                    ui.label(strv(r, "mode"));
                    ui.label(strv(r, "id"));
                    if r["runId"].is_null() && ui.button("Select prepared").clicked() {
                        self.prepared = strv(r, "id").into();
                    }
                });
            }
        });
        let variants_key = format!("{key}:variations");
        let mut next_image = None;
        ui.collapsing("Variations / edit history", |ui| {
            self.client.initial(
                &variants_key,
                scope(&format!("{base}/variations"), &project),
            );
            if ui.button("Refresh variations").clicked() {
                self.client.get(
                    &variants_key,
                    scope(&format!("{base}/variations"), &project),
                );
            }
            self.client.loading(ui, &variants_key);
            let vv = self.client.val(&variants_key);
            for v in rows(&vv) {
                ui.label(format!("{} · {}", strv(v, "mode"), strv(v, "status")));
                ui.label(strv(v, "instructions"));
                ui.horizontal_wrapped(|ui| {
                    for j in rows(&v["jobs"]) {
                        let path = strv(j, "output");
                        if is_media(path) && !video(path) {
                            let _ = pic(ui, media, path, 100.);
                            if ui.button("Edit result").clicked() {
                                next_image = Some((
                                    path.to_owned(),
                                    strv(v, "runId").to_owned(),
                                    strv(j, "id").to_owned(),
                                ));
                            }
                        } else {
                            ui.weak(strv(j, "status"));
                        }
                    }
                });
            }
        });
        if let Some((path, run, job)) = next_image {
            let mut g = json!({});
            if !project.is_empty() {
                g["projectId"] = json!(project);
            }
            self.open_media(
                Page::Image,
                &path,
                &g,
                &json!([{"id":job,"runId":run,"output":path}]),
            );
        }
        ui.weak("Mask overlay uses the actual SAM raster. Canvas clicks use bounding rectangles; select layers for exact region IDs. Full SVG path hit testing is not ported.");
    }
    fn agent(
        &mut self,
        ui: &mut egui::Ui,
        graph: &Value,
        providers: &Value,
        selection: &HashSet<String>,
        blocked: bool,
    ) -> Option<Action> {
        let project = strv(graph, "projectId");
        if self.agent_key.is_empty() || self.agent_scope != project {
            self.confirm_agent = None;
            self.agent_scope = project.into();
            self.agent_key = format!("agent:{}", uuid::Uuid::new_v4());
            let mut v = json!({});
            if !project.is_empty() {
                v["projectId"] = json!(project);
            }
            self.client
                .post(&self.agent_key, scope("/api/agent/sessions", project), v);
        }
        let key = self.agent_key.clone();
        let raw = self.client.val(&key);
        let session = if raw["session"].is_object() {
            raw["session"].clone()
        } else {
            raw
        };
        let id = strv(&session, "id");
        let active =
            rows(&session["turns"]).any(|t| matches!(strv(t, "status"), "queued" | "thinking"));
        let pending = self.client.pending.contains(&key);
        self.client.loading(ui, &key);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!active && !pending, egui::Button::new("New conversation"))
                .clicked()
            {
                self.agent_key = format!("agent:{}", uuid::Uuid::new_v4());
                let mut body = json!({"fresh":true});
                if !project.is_empty() {
                    body["projectId"] = json!(project);
                }
                self.client
                    .post(&self.agent_key, scope("/api/agent/sessions", project), body);
            }
            if path_id(id) && ui.button("Refresh").clicked() {
                self.client
                    .get(&key, scope(&format!("/api/agent/sessions/{id}"), project));
            }
            if !path_id(id) && !pending && ui.button("Reconnect").clicked() {
                let mut body = json!({});
                if !project.is_empty() {
                    body["projectId"] = json!(project);
                }
                self.client
                    .post(&key, scope("/api/agent/sessions", project), body);
            }
        });
        provider_picker(
            ui,
            providers,
            "text",
            &mut self.agent_provider,
            &mut self.agent_model,
            "agent-provider",
        );
        if self.agent_provider != "claude-code" {
            self.agent_provider = "claude-code".into();
            self.agent_model.clear();
        }
        let p = rows(providers).find(|p| p["id"] == self.agent_provider.as_str());
        let levels = p
            .and_then(|p| rows(&p["modelDetails"]).find(|m| m["id"] == self.agent_model.as_str()))
            .and_then(|m| m["reasoning"]["levels"].as_array())
            .map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>())
            .unwrap_or_else(|| match self.agent_provider.as_str() {
                "codex-text" => vec!["low", "medium", "high", "xhigh"],
                "claude-code" => vec!["low", "medium", "high"],
                "pi" => vec!["off", "minimal", "low", "medium", "high", "xhigh", "max"],
                _ => vec![],
            });
        if !levels.contains(&self.thinking.as_str()) && self.thinking != "inherit" {
            self.thinking = "inherit".into();
        }
        egui::ComboBox::from_id_salt("agent-thinking")
            .selected_text(&self.thinking)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.thinking, "inherit".into(), "Auto thinking");
                for l in levels {
                    ui.selectable_value(&mut self.thinking, l.into(), l);
                }
            });
        let mut action = None;
        for t in rows(&session["turns"]) {
            ui.group(|ui| {
                ui.strong(strv(t, "message"));
                ui.weak(format!("{} · {}", strv(t, "providerId"), strv(t, "status")));
                ui.label(
                    t["answer"]["message"]
                        .as_str()
                        .or(t["preview"]["text"].as_str())
                        .unwrap_or(""),
                );
                ui.label(strv(t, "error"));
                for a in rows(&t["activity"]) {
                    ui.collapsing(
                        format!("{} · {}", strv(a, "name"), strv(a, "status")),
                        |ui| {
                            ui.label(strv(a, "message"));
                        },
                    );
                }
                if let Some(timing) = t.get("timing") {
                    ui.collapsing("Timing", |ui| {
                        ui.monospace(timing["milestones"].to_string());
                    });
                }
                let turn = strv(t, "id");
                if !path_id(turn) || !path_id(id) {
                    return;
                }
                if matches!(strv(t, "status"), "queued" | "thinking") {
                    if ui.button("Cancel turn").clicked() {
                        self.client.post(
                            &key,
                            scope(
                                &format!("/api/agent/sessions/{id}/turns/{turn}/cancel"),
                                project,
                            ),
                            json!({}),
                        );
                    }
                }
                let same = t["context"]["workflowId"] == graph["id"];
                let edits = t["answer"]["edits"].as_array().map(Vec::len).unwrap_or(0);
                if t["status"] == "ready"
                    && edits > 0
                    && ui
                        .add_enabled(
                            !blocked && same,
                            egui::Button::new(format!("Review / apply {edits} changes")),
                        )
                        .clicked()
                {
                    self.confirm_agent = Some((turn.into(), "apply".into()));
                }
                if t["receipt"].is_object()
                    && t["receipt"]["undoneAt"].is_null()
                    && ui
                        .add_enabled(!blocked && same, egui::Button::new("Undo applied change…"))
                        .clicked()
                {
                    self.confirm_agent = Some((turn.into(), "undo".into()));
                }
                if same {
                    if let Some(n) = rows(&t["answer"]["focusNodeIds"])
                        .next()
                        .and_then(Value::as_str)
                    {
                        if ui.button("Focus node").clicked() {
                            action = Some(Action::Focus(n.into()));
                        }
                    }
                }
            });
        }
        if let Some((turn, verb)) = self.confirm_agent.clone() {
            ui.group(|ui| {
                ui.label(format!("{verb} changes to the saved workflow?"));
                if let Some(t) = rows(&session["turns"]).find(|t| t["id"] == turn.as_str()) {
                    ui.collapsing("Proposed edits", |ui| {
                        ui.monospace(t["answer"]["edits"].to_string());
                    });
                }
                if ui
                    .add_enabled(
                        !blocked
                            && !pending
                            && path_id(id)
                            && path_id(&turn)
                            && rows(&session["turns"]).any(|t| {
                                t["id"] == turn.as_str()
                                    && t["context"]["workflowId"] == graph["id"]
                            }),
                        egui::Button::new("Confirm"),
                    )
                    .clicked()
                {
                    self.client.post(
                        &key,
                        scope(
                            &format!("/api/agent/sessions/{id}/turns/{turn}/{verb}"),
                            project,
                        ),
                        json!({}),
                    );
                    self.confirm_agent = None;
                    action = Some(Action::RefreshGraph);
                }
                if ui.button("Back").clicked() {
                    self.confirm_agent = None;
                }
            });
        }
        ui.add(
            egui::TextEdit::multiline(&mut self.agent_prompt)
                .hint_text("Ask or change anything…")
                .desired_rows(3),
        );
        if ui
            .add_enabled(
                !blocked
                    && !active
                    && !pending
                    && path_id(id)
                    && !self.agent_prompt.trim().is_empty(),
                egui::Button::new("Send to Flow Agent"),
            )
            .clicked()
        {
            let v = json!({"id":uuid::Uuid::new_v4().to_string(),"message":self.agent_prompt,"providerId":self.agent_provider,"model":if self.agent_model.is_empty(){"default"}else{&self.agent_model},"reasoningEffort":self.thinking,"context":{"page":"canvas","workflowId":graph["id"],"revision":graph["revision"].as_u64().unwrap_or(0),"selectedNodeIds":selection.iter().take(1000).collect::<Vec<_>>(),"regionIds":[]}});
            if self.client.post(
                &key,
                scope(&format!("/api/agent/sessions/{id}/turns"), project),
                v,
            ) {
                self.agent_prompt.clear();
            }
        }
        if active || pending {
            ui.ctx().request_repaint_after(Duration::from_millis(700));
            if path_id(id)
                && !pending
                && self.last_agent_poll.elapsed() > Duration::from_millis(700)
            {
                self.last_agent_poll = Instant::now();
                self.client
                    .get(&key, scope(&format!("/api/agent/sessions/{id}"), project));
            }
        }
        ui.weak("Sessions are stored by Flow. This panel uses the original agent API; the existing direct CLI bridge remains available separately.");
        action
    }
}
fn provider_picker(
    ui: &mut egui::Ui,
    providers: &Value,
    kind: &str,
    provider: &mut String,
    model: &mut String,
    key: &str,
) {
    let old = provider.clone();
    egui::ComboBox::from_id_salt((key, "provider"))
        .selected_text(provider.as_str())
        .show_ui(ui, |ui| {
            for p in rows(providers).filter(|p| {
                (key != "agent-provider" || p["id"] == "claude-code")
                    && rows(&p["capabilities"]).any(|c| c == kind)
            }) {
                ui.selectable_value(provider, strv(p, "id").into(), strv(p, "name"));
            }
        });
    if old != *provider {
        *model = "default".into();
    }
    let p = rows(providers).find(|p| p["id"] == provider.as_str());
    if let Some(p) = p {
        egui::ComboBox::from_id_salt((key, "model"))
            .selected_text(if model.is_empty() {
                "default"
            } else {
                model.as_str()
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(model, "default".into(), "Default");
                for m in rows(&p["models"]).filter_map(Value::as_str) {
                    ui.selectable_value(model, m.into(), m);
                }
                for m in
                    rows(&p["modelDetails"]).filter(|m| rows(&m["capabilities"]).any(|c| c == kind))
                {
                    let id = strv(m, "id");
                    ui.selectable_value(model, id.into(), id);
                }
            });
    } else {
        ui.text_edit_singleline(model);
    }
}
#[cfg(test)]
mod tests {
    use super::{is_media, path_id, query, scope};
    #[test]
    fn query_encodes_media() {
        assert_eq!(
            query(
                "/api/assets",
                &[("url", "/files/a b.png"), ("projectId", "a")]
            ),
            "/api/assets?url=%2Ffiles%2Fa+b.png&projectId=a"
        );
        assert_eq!(scope("/api/agent/sessions", ""), "/api/agent/sessions");
    }
    #[test]
    fn path_constraints() {
        assert!(path_id("abc-123"));
        assert!(!path_id("../bad"));
        assert!(is_media("/files/a.png"));
        assert!(!is_media("/files/../secret"));
    }
}
