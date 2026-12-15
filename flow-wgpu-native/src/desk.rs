use super::*;
use std::path::PathBuf;
#[derive(Default)]
pub struct Desk {
    pub focus: bool,
    pub error: Option<String>,
    pub hidden: HashSet<String>,
    folded: HashSet<String>,
    pub snap: bool,
    pub locked: HashSet<String>,
    pub export: Option<std::sync::mpsc::Receiver<String>>,
    pub after_save: Option<Value>,
    mode: usize,
    query: String,
    number: HashMap<String, usize>,
    meta: Value,
    filter: usize,
    scale: f32,
    quick: bool,
    compare: Vec<String>,
    pub hide: bool,
    pub only: bool,
    notify: String,
}
fn media(n: &Node) -> bool {
    matches!(n.ty.as_str(), "image" | "video" | "output" | "video-output")
}
fn video(n: &Node) -> bool {
    n.ty.starts_with("video")
}
fn key(id: &str) -> String {
    id.as_bytes().iter().map(|x| format!("{x:02x}")).collect()
}
fn storage(id: &str) -> PathBuf {
    last_workflow_file()
        .parent()
        .unwrap()
        .join("boards")
        .join(key(id))
}
fn store(id: &str, v: &Value) -> std::io::Result<()> {
    let p = storage(id);
    std::fs::create_dir_all(&p)?;
    let tmp = p.join(format!("{}.tmp", uuid::Uuid::new_v4()));
    std::fs::write(&tmp, v.to_string())?;
    std::fs::rename(tmp, p.join("board.json"))
}
impl Desk {
    pub fn visibility(&mut self, nodes: &[Node]) {
        self.hidden.clear();
        for s in nodes
            .iter()
            .filter(|n| n.ty == "section" && self.folded.contains(&n.id))
        {
            let members: HashSet<_> = s.data["members"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            for n in nodes {
                if n.id != s.id
                    && (members.contains(n.id.as_str())
                        || s.rect.contains_rect(n.rect) && s.rect != n.rect)
                {
                    self.hidden.insert(n.id.clone());
                }
            }
        }
    }
    pub fn reset(&mut self) {
        *self = Self::default()
    }
    pub fn load(&mut self, id: &str, nodes: &[Node], demo: bool) {
        if self.meta.is_null() {
            self.scale = 175.;
            self.meta = std::fs::read(storage(id).join("board.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .filter(Value::is_object)
                .unwrap_or(json!({}));
            self.locked = serde_json::from_value(self.meta["locked"].clone()).unwrap_or_default();
            self.number = serde_json::from_value(self.meta["numbers"].clone()).unwrap_or_default();
        }
        for n in nodes.iter().filter(|n| media(n)) {
            for k in ["scene", "order", "note", "duration"] {
                self.meta[k][&n.id] = n.data["shot"][k].clone();
            }
        }
        let mut next = self.number.values().max().copied().unwrap_or_default();
        let before = next;
        for n in nodes.iter().filter(|n| media(n)) {
            self.number.entry(n.id.clone()).or_insert_with(|| {
                next += 1;
                next
            });
        }
        if before != next {
            self.meta["numbers"] = json!(self.number);
            if !demo {
                if let Err(e) = store(id, &self.meta) {
                    self.notify = e.to_string();
                }
            }
        }
    }
}
const MODES: [&str; 6] = [
    "Canvas",
    "Storyboard",
    "Gallery",
    "Overview",
    "Find / Sections",
    "Compare",
];
impl App {
    pub fn code(&self, n: &Node) -> String {
        self.desk
            .number
            .get(&n.id)
            .map(|i| format!("{}{:03}", if video(n) { "V" } else { "I" }, i))
            .unwrap_or_default()
    }
    fn persist(&mut self) {
        if !self.demo {
            if let Err(e) = store(self.id(), &self.desk.meta) {
                self.status = e.to_string();
            }
        }
    }
    pub fn pick(&mut self, id: &str) {
        if self.busy {
            return;
        }
        let Some(i) = self.graph["nodes"]
            .as_array()
            .and_then(|ns| ns.iter().position(|v| v["id"] == id))
        else {
            return;
        };
        self.checkpoint();
        let on = self.graph["nodes"][i]["data"]["picked"] != true;
        let scene = self.desk.meta["scene"][id].as_str().unwrap_or("");
        if on && !scene.is_empty() {
            let v = self.graph["nodes"][i]["type"]
                .as_str()
                .unwrap_or("")
                .starts_with("video");
            for n in self.graph["nodes"].as_array_mut().unwrap() {
                if self.desk.meta["scene"][n["id"].as_str().unwrap_or("")] == scene
                    && n["type"].as_str().unwrap_or("").starts_with("video") == v
                    && n["data"]["picked"] == true
                {
                    n["data"]["picked"] = json!(false);
                }
            }
        }
        self.graph["nodes"][i]["data"]["picked"] = json!(on);
        self.changed();
    }
    pub(super) fn fold(&mut self, id: &str) {
        if !self.desk.folded.remove(id) {
            self.desk.folded.insert(id.to_owned());
        }
        self.desk.visibility(&self.nodes);
        self.selection.retain(|i| !self.desk.hidden.contains(i));
        self.refresh_scene();
    }
    pub fn badges(&self, p: &egui::Painter) {
        for n in self
            .nodes
            .iter()
            .filter(|n| media(n) && !self.desk.hidden.contains(&n.id))
        {
            let r = self.camera.rect(n.rect, self.view.min);
            if !r.intersects(self.view) {
                continue;
            }
            let s = self.code(n);
            let w = if s.len() > 4 { 26. } else { 22. };
            let at = if r.width() < w || r.height() < 13. {
                if !p
                    .ctx()
                    .pointer_hover_pos()
                    .is_some_and(|pos| r.contains(pos))
                {
                    continue;
                }
                r.right_top()
            } else {
                r.left_bottom() - egui::vec2(0., 11.)
            };
            let b = Rect::from_min_size(at, egui::vec2(w, 11.));
            p.rect_filled(b, 3., Color32::from_black_alpha(232));
            p.text(
                b.center(),
                Align2::CENTER_CENTER,
                s,
                FontId::monospace(8.5),
                if n.data["picked"] == true {
                    Color32::LIGHT_GREEN
                } else {
                    gray(240)
                },
            );
        }
    }
    fn jump(&mut self, id: &str) {
        if self.desk.hidden.contains(id) {
            self.desk.folded.clear();
            self.desk.hidden.clear();
        }
        if let Some(n) = self.nodes.iter().find(|n| n.id == id) {
            self.camera.fit(std::slice::from_ref(n), self.view);
            self.selection = HashSet::from([id.to_string()]);
            self.refresh_scene();
            self.desk.mode = 0;
        }
    }
    fn tidy(&mut self) {
        let list: Vec<_> = self
            .nodes
            .iter()
            .filter(|n| {
                n.ty != "section"
                    && self.selection.contains(&n.id)
                    && !self.desk.locked.contains(&n.id)
            })
            .collect();
        if list.len() < 2 || self.busy {
            self.status = "Chọn ít nhất hai node".into();
            return;
        }
        let start = list.iter().fold(Rect::NOTHING, |r, n| r.union(n.rect)).min;
        let width = list.iter().map(|n| n.rect.width()).fold(340., f32::max) + 48.;
        let height = list.iter().map(|n| n.rect.height()).fold(0., f32::max) + 56.;
        let cols = (list.len() as f32).sqrt().ceil() as usize;
        let positions: HashMap<_, _> = list
            .iter()
            .enumerate()
            .map(|(i, n)| {
                (
                    n.id.clone(),
                    json!({"x":start.x+(i%cols) as f32*width,"y":start.y+(i/cols) as f32*height}),
                )
            })
            .collect();
        self.checkpoint();
        for n in self.graph["nodes"].as_array_mut().unwrap() {
            if let Some(pos) = positions.get(n["id"].as_str().unwrap_or("")) {
                n["position"] = pos.clone();
            }
        }
        self.changed();
    }
    pub(super) fn desk_menu(&mut self, ui: &mut egui::Ui, w: f32) {
        let name = self.graph["name"].as_str().unwrap_or("Workflow");
        if ui
            .button(format!(
                "{} {}",
                model::short(name, if w < 1000. { 10 } else { 23 }),
                if self.dirty { "•" } else { "v" }
            ))
            .on_hover_text(format!(
                "{}\n{} · {}/1000",
                name,
                self.status,
                self.nodes.len()
            ))
            .clicked()
        {
            self.picker = !self.picker;
            let _ = self.backend.tx.send(Cmd::List);
        }
        ui.menu_button(MODES[self.desk.mode], |ui| {
            for (i, label) in MODES.iter().enumerate() {
                if ui
                    .selectable_value(&mut self.desk.mode, i, *label)
                    .clicked()
                {
                    self.desk.query.clear();
                    self.desk.filter = 0;
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.button("Expand all sections").clicked() {
                self.desk.folded.clear();
                self.desk.hidden.clear();
                self.refresh_scene();
            }
            if ui
                .add_enabled(
                    !self.demo
                        && self.exists
                        && !self.dirty
                        && !self.busy
                        && self.desk.locked.is_empty(),
                    egui::Button::new("Auto layout • preview"),
                )
                .clicked()
            {
                let mut geometry = json!({});
                for n in &self.nodes {
                    if n.ty != "section" {
                        geometry[&n.id] = json!({"width":n.rect.width(),"height":n.rect.height()});
                    }
                }
                self.busy = true;
                let _ = self.backend.tx.send(Cmd::Layout(
                    self.id().to_owned(),
                    json!({"revision":self.graph["revision"],"preview":true,"geometry":geometry}),
                ));
                ui.close_menu();
            }
            if ui.button("Tidy selection").clicked() {
                self.tidy();
                ui.close_menu();
            }
            ui.checkbox(&mut self.desk.snap, "Snap to grid");
            if ui.button("Lock / unlock selection").clicked() {
                for id in &self.selection {
                    if !self.desk.locked.remove(id) {
                        self.desk.locked.insert(id.clone());
                    }
                }
                self.desk.meta["locked"] = json!(self.desk.locked);
                self.persist();
            }
            if ui.button("Export picked + contact sheet").clicked() {
                self.export_board(true);
            }
            if ui.button("Export storyboard").clicked() {
                self.export_board(false);
            }
            if ui.button("Restore last checkpoint").clicked() {
                self.restore(false);
            }
            if ui.button("Recover unsaved draft").clicked() {
                self.restore(true);
            }
            if ui.button("Checkpoint").clicked() {
                self.snapshot();
                ui.close_menu();
            }
            if ui.checkbox(&mut self.desk.hide, "Hide wires").changed() {
                self.refresh_scene();
            }
            if ui
                .checkbox(&mut self.desk.only, "Focus connections")
                .changed()
            {
                self.refresh_scene();
            }
            ui.label("Tab • Focus   Ctrl+K • Find   P • Pick");
            ui.label(&self.desk.notify);
        });
    }
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::Key::*;
        if self.desk.quick && !ctx.input(|i| i.key_down(Space)) {
            self.preview = None;
            self.desk.quick = false
        }
        if ctx.wants_keyboard_input()
            || self.run_confirm
            || self.studio.page.is_some()
            || self.editor.is_some()
        {
            return;
        }
        let press = |k| ctx.input(|i| i.key_pressed(k));
        if press(Tab) {
            self.desk.focus = !self.desk.focus;
            if self.desk.focus {
                self.panel = None;
                self.desk.mode = 0;
                self.harness_open = false;
            }
        }
        if ctx.input(|i| i.modifiers.command) && (press(K) || press(F)) {
            self.desk.mode = 4;
            self.desk.filter = 0;
            self.desk.query.clear();
        }
        if press(Escape) && self.preview.is_none() {
            self.desk.mode = 0;
        }
        if self.preview.is_some() || self.desk.mode != 0 {
            return;
        }
        if press(Space) {
            if let Some(id) = ctx.pointer_hover_pos().and_then(|p| self.hit_node(p)) {
                self.preview = self
                    .nodes
                    .iter()
                    .find(|n| n.id == id)
                    .and_then(|n| n.media.first())
                    .cloned();
                self.desk.quick = self.preview.is_some();
            }
        }
        if press(P) && self.selection.len() == 1 {
            if let Some(id) = self
                .nodes
                .iter()
                .find(|n| media(n) && self.selection.contains(&n.id))
                .map(|n| n.id.clone())
            {
                self.pick(&id);
            }
        }
        if press(F) && ctx.input(|i| i.modifiers.shift) {
            self.desk.only = !self.desk.only;
            self.refresh_scene();
        }
        for (i, k) in [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9]
            .iter()
            .enumerate()
        {
            if press(*k) {
                let key = i.to_string();
                if ctx.input(|i| i.modifiers.command) {
                    self.desk.meta["camera"][&key] =
                        json!([self.camera.zoom, self.camera.offset.x, self.camera.offset.y]);
                    self.persist();
                } else if let Ok([z, x, y]) =
                    serde_json::from_value::<[f32; 3]>(self.desk.meta["camera"][&key].clone())
                {
                    self.camera.zoom = z.clamp(0.01, 5.);
                    self.camera.offset = egui::vec2(x, y);
                }
            }
        }
    }
    fn snapshot(&mut self) {
        if self.demo {
            return;
        }
        let p = storage(self.id());
        let result = std::fs::create_dir_all(&p).and_then(|_| {
            std::fs::write(
                p.join(format!("checkpoint-{}.json", uuid::Uuid::new_v4())),
                self.graph.to_string(),
            )
        });
        self.desk.notify = result
            .map(|_| p.display().to_string())
            .unwrap_or_else(|e| e.to_string());
    }
    pub(super) fn desk_windows(&mut self, ctx: &egui::Context) {
        let mode = self.desk.mode;
        if mode == 0 {
            return;
        }
        let mut open = true;
        let mut jump = None;
        let mut pick = None;
        let mut save = HashSet::<String>::new();
        egui::Window::new(MODES[mode])
            .open(&mut open)
            .default_pos(egui::pos2(75., 24.))
            .default_size(ctx.screen_rect().size() * 0.72)
            .resizable(true)
            .show(ctx, |ui| {
                if mode == 5 {
                    ui.columns(2, |cols| {
                        for (ui, path) in cols.iter_mut().zip(&self.desk.compare) {
                            if let Some((id, s)) = self.media.get_full(path) {
                                let sz = egui::vec2(s[0] as f32, s[1] as f32);
                                ui.image((
                                    id,
                                    sz * (ui.available_width() / sz.x)
                                        .min(ui.available_height() / sz.y),
                                ));
                            }
                        }
                    });
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.desk.query)
                            .hint_text("ID, tên, prompt…"),
                    );
                    if mode == 4 && ui.memory(|m| m.focused().is_none()) {
                        resp.request_focus();
                    }
                    for (i, l) in [
                        "All", "Image", "Video", "Picked", "Running", "Sections", "Failed",
                    ]
                    .iter()
                    .enumerate()
                    {
                        ui.selectable_value(&mut self.desk.filter, i, *l);
                    }
                    if mode < 3 {
                        ui.add(
                            egui::Slider::new(&mut self.desk.scale, 145.0..=360.).show_value(false),
                        );
                    }
                });
                let q = self.desk.query.to_lowercase();
                let mut rows: Vec<_> = self
                    .nodes
                    .iter()
                    .filter(|n| {
                        (mode == 4 || media(n) || self.desk.filter == 5)
                            && (match self.desk.filter {
                                1 => !video(n) && media(n),
                                2 => video(n),
                                3 => n.data["picked"] == true,
                                4 => n.running,
                                5 => n.ty == "section",
                                6 => n.failed,
                                _ => true,
                            })
                            && (q.is_empty()
                                || format!(
                                    "{} {} {} {} {}",
                                    self.code(n),
                                    n.title,
                                    n.id,
                                    n.data["text"],
                                    self.desk.meta["scene"][&n.id]
                                )
                                .to_lowercase()
                                .contains(&q))
                    })
                    .collect();
                if mode == 1 || mode == 3 {
                    rows.sort_by_cached_key(|n| {
                        (
                            self.desk.meta["order"][&n.id].as_u64().unwrap_or(99999),
                            self.desk.meta["scene"][&n.id]
                                .as_str()
                                .unwrap_or("")
                                .to_owned(),
                        )
                    });
                }
                let secs: f64 = rows
                    .iter()
                    .filter(|n| n.data["picked"] == true)
                    .filter_map(|n| n.data["shot"]["duration"].as_f64())
                    .sum();
                ui.label(format!(
                    "{} items   •   {} picked   •   {} running   •   {secs:.1} s picked",
                    rows.len(),
                    rows.iter().filter(|n| n.data["picked"] == true).count(),
                    rows.iter().filter(|n| n.running).count()
                ));
                let tile = self.desk.scale.max(145.);
                let cols = if mode >= 3 {
                    1
                } else {
                    ((ui.available_width() - 14.) / (tile + 10.))
                        .floor()
                        .max(1.) as usize
                };
                let height = if mode >= 3 {
                    32.
                } else {
                    tile * 0.60 + if mode == 1 { 178. } else { 86. }
                };
                egui::ScrollArea::vertical().show_rows(
                    ui,
                    height,
                    rows.len().div_ceil(cols),
                    |ui, range| {
                        for row in range {
                            ui.horizontal(|ui| {
                                for n in rows.iter().skip(row * cols).take(cols) {
                                    let id = &n.id;
                                    let label = format!(
                                        "{}  {}",
                                        self.desk
                                            .number
                                            .get(&n.id)
                                            .map(|i| format!(
                                                "{}{:03}",
                                                if video(n) { "V" } else { "I" },
                                                i
                                            ))
                                            .unwrap_or_default(),
                                        n.title
                                    );
                                    let on = n.data["picked"] == true;
                                    let path = n.media.first();
                                    let status = if n.running {
                                        "Running"
                                    } else if n.failed {
                                        "Failed"
                                    } else if path.is_some() {
                                        "Ready"
                                    } else {
                                        "—"
                                    };
                                    if mode >= 3 {
                                        if ui
                                            .button(model::short(&label, 48))
                                            .on_hover_text(id)
                                            .clicked()
                                        {
                                            jump = Some(id.clone());
                                        }
                                        ui.label(status);
                                        if media(n) && ui.selectable_label(on, "Chọn").clicked() {
                                            pick = Some(id.clone());
                                        }
                                        if let Some(path) = path {
                                            if ui.button("Preview").clicked() {
                                                self.preview = Some(path.clone());
                                            }
                                        }
                                        continue;
                                    }
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(tile, height - 4.),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            ui.set_width(tile);
                                            let (r, resp) = ui.allocate_exact_size(
                                                egui::vec2(tile, tile * 0.60),
                                                egui::Sense::click(),
                                            );
                                            ui.painter().rect_filled(r, 7., gray(12));
                                            if let Some(path) = path {
                                                if let Some((tex, s)) =
                                                    self.media.thumbnail(path, tile)
                                                {
                                                    let sz = egui::vec2(s[0] as f32, s[1] as f32);
                                                    let target = Rect::from_center_size(
                                                        r.center(),
                                                        sz * (r.width() / sz.x)
                                                            .min(r.height() / sz.y),
                                                    );
                                                    ui.painter().image(
                                                        tex,
                                                        target,
                                                        Rect::from_min_max(
                                                            Pos2::ZERO,
                                                            egui::pos2(1., 1.),
                                                        ),
                                                        Color32::WHITE,
                                                    );
                                                }
                                                if resp.clicked() {
                                                    self.preview = Some(path.clone());
                                                }
                                            } else {
                                                ui.painter().text(
                                                    r.center(),
                                                    Align2::CENTER_CENTER,
                                                    status,
                                                    FontId::proportional(12.),
                                                    gray(168),
                                                );
                                            }
                                            if ui
                                                .link(model::short(&label, (tile / 8.) as usize))
                                                .on_hover_text(&label)
                                                .clicked()
                                            {
                                                jump = Some(id.clone())
                                            }
                                            ui.horizontal(|ui| {
                                                if ui.selectable_label(on, "Chọn").clicked() {
                                                    pick = Some(id.clone());
                                                }
                                                if let Some(path) = path {
                                                    if ui.small_button("A/B").clicked() {
                                                        self.desk.compare.retain(|p| p != path);
                                                        self.desk.compare.push(path.clone());
                                                        if self.desk.compare.len() > 2 {
                                                            self.desk.compare.remove(0);
                                                        }
                                                        if self.desk.compare.len() == 2 {
                                                            self.desk.mode = 5;
                                                        }
                                                    }
                                                }
                                                ui.small(status);
                                            });
                                            if mode == 1 {
                                                ui.add_enabled_ui(!self.busy, |ui| {
                                                    let mut dur = self.desk.meta["duration"][id]
                                                        .as_f64()
                                                        .unwrap_or(0.);
                                                    ui.horizontal(|ui| {
                                                        if ui
                                                            .add(
                                                                egui::DragValue::new(&mut dur)
                                                                    .range(0.0..=86400.)
                                                                    .speed(0.1)
                                                                    .suffix(" s"),
                                                            )
                                                            .changed()
                                                        {
                                                            self.desk.meta["duration"][id] =
                                                                json!(dur);
                                                            save.insert(id.clone());
                                                        }
                                                        ui.small(format!(
                                                            "{} take(s)",
                                                            n.media_count
                                                        ));
                                                    });
                                                    let mut scene = self.desk.meta["scene"][id]
                                                        .as_str()
                                                        .unwrap_or("")
                                                        .to_string();
                                                    let mut order = self.desk.meta["order"][id]
                                                        .as_u64()
                                                        .unwrap_or(0);
                                                    ui.horizontal(|ui| {
                                                        if ui
                                                            .add(
                                                                egui::DragValue::new(&mut order)
                                                                    .prefix("#"),
                                                            )
                                                            .changed()
                                                        {
                                                            self.desk.meta["order"][id] =
                                                                json!(order);
                                                            save.insert(id.clone());
                                                        }
                                                        if ui
                                                            .add(
                                                                egui::TextEdit::singleline(
                                                                    &mut scene,
                                                                )
                                                                .char_limit(120)
                                                                .hint_text("Scene ID"),
                                                            )
                                                            .changed()
                                                        {
                                                            self.desk.meta["scene"][id] =
                                                                json!(scene);
                                                            save.insert(id.clone());
                                                        }
                                                    });
                                                    let mut note = self.desk.meta["note"][id]
                                                        .as_str()
                                                        .unwrap_or("")
                                                        .to_string();
                                                    if ui
                                                        .add(
                                                            egui::TextEdit::singleline(&mut note)
                                                                .char_limit(2000)
                                                                .hint_text("Ghi chú"),
                                                        )
                                                        .changed()
                                                    {
                                                        self.desk.meta["note"][id] = json!(note);
                                                        save.insert(id.clone());
                                                    }
                                                });
                                            }
                                        },
                                    );
                                }
                            });
                        }
                    },
                );
            });
        if !save.is_empty() && !self.busy {
            self.checkpoint();
            for n in self.graph["nodes"].as_array_mut().unwrap() {
                let id = n["id"].as_str().unwrap_or("").to_owned();
                if !save.contains(&id) {
                    continue;
                }
                let mut shot = json!({});
                for k in ["scene", "order", "note", "duration"] {
                    let v = &self.desk.meta[k][&id];
                    if !v.is_null() {
                        shot[k] = v.clone();
                    }
                }
                n["data"]["shot"] = shot;
            }
            self.changed();
        }
        if let Some(id) = jump {
            self.jump(&id)
        }
        if let Some(id) = pick {
            self.pick(&id)
        }
        if !open {
            self.desk.mode = 0;
        }
    }
}

impl App {
    pub(super) fn backup_draft(&mut self) {
        let dir = storage(self.id());
        let tmp = dir.join(format!("{}.tmp", uuid::Uuid::new_v4()));
        if let Err(e) = std::fs::create_dir_all(&dir)
            .and_then(|_| std::fs::write(&tmp, self.graph.to_string()))
            .and_then(|_| std::fs::rename(tmp, dir.join("draft.json")))
        {
            self.desk.notify = e.to_string();
        }
    }
    pub(super) fn clear_draft(&self) {
        let _ = std::fs::remove_file(storage(self.id()).join("draft.json"));
    }
    fn restore(&mut self, draft: bool) {
        if self.busy || self.demo || self.conflict.is_some() {
            return;
        }
        let dir = storage(self.id());
        let file = if draft {
            Some(dir.join("draft.json"))
        } else {
            std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("checkpoint-"))
                .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
                .map(|e| e.path())
        };
        let Some(mut g) = file
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .filter(|v| {
                v["id"] == self.id()
                    && v["nodes"].as_array().is_some_and(|a| a.len() <= 1000)
                    && v["edges"].is_array()
            })
        else {
            self.desk.notify = "No matching backup".into();
            return;
        };
        self.snapshot();
        self.checkpoint();
        g["revision"] = self.graph["revision"].clone();
        self.graph = g;
        self.changed();
        self.dirty_since = None;
        self.desk.notify = "Restored locally. Ctrl+S to save, Ctrl+Z to undo.".into();
    }
    fn export_board(&mut self, picked: bool) {
        if self.desk.export.is_some() || self.demo {
            return;
        }
        let mut rows = Vec::new();
        for n in self
            .nodes
            .iter()
            .filter(|n| media(n) && (!picked || n.data["picked"] == true))
        {
            let id = &n.id;
            rows.push(json!({"code":self.code(n),"node":id,"title":n.title,"scene":self.desk.meta["scene"][id],"order":self.desk.meta["order"][id],"note":self.desk.meta["note"][id],"duration":self.desk.meta["duration"][id],"picked":n.data["picked"]==true,"url":n.media.first()}));
        }
        rows.sort_by_cached_key(|v| {
            (
                v["order"].as_u64().unwrap_or(99999),
                v["scene"].as_str().unwrap_or("").to_string(),
            )
        });
        let dir = storage(self.id()).join(format!("export-{}", uuid::Uuid::new_v4()));
        let origin = self.origin.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.desk.export = Some(rx);
        self.desk.notify = "Exporting…".into();
        std::thread::spawn(move || {
            let result = export(&dir, &origin, rows);
            let _ = tx.send(result.unwrap_or_else(|e| e.to_string()));
        });
    }
    pub(super) fn export_status(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.desk.export {
            if let Ok(msg) = rx.try_recv() {
                self.desk.export = None;
                self.desk.notify = msg.clone();
                self.status = msg;
            } else {
                ctx.request_repaint_after(Duration::from_millis(300));
            }
        }
    }
}
fn export(dir: &std::path::Path, origin: &str, mut rows: Vec<Value>) -> anyhow::Result<String> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(120))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let mut failed = 0;
    for row in &mut rows {
        let Some(url) = row["url"].as_str() else {
            continue;
        };
        if !url.starts_with("/files/") && !url.starts_with("/assets/") {
            failed += 1;
            continue;
        }
        let ext = url
            .split('?')
            .next()
            .unwrap_or("")
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(
            ext.as_str(),
            "mp4" | "mov" | "webm" | "mkv" | "m4v" | "png" | "jpg" | "jpeg" | "webp" | "gif"
        ) {
            failed += 1;
            continue;
        }
        let file = format!("{}.{}", row["code"].as_str().unwrap(), ext);
        let tmp = dir.join(format!("{file}.part"));
        let result = (|| -> anyhow::Result<()> {
            let mut r = client.get(format!("{origin}{url}")).send()?;
            anyhow::ensure!(r.status().is_success(), "Download failed");
            let mut out = std::fs::File::create(&tmp)?;
            r.copy_to(&mut out)?;
            out.flush()?;
            std::fs::rename(&tmp, dir.join(&file))?;
            Ok(())
        })();
        if result.is_err() {
            failed += 1;
            continue;
        }
        row["file"] = json!(file);
    }
    std::fs::write(
        dir.join("storyboard.json"),
        serde_json::to_vec_pretty(&rows)?,
    )?;
    let mut html=String::from("<!doctype html><meta charset=utf-8><title>Storyboard</title><style>body{font:14px sans-serif;display:grid;grid-template-columns:repeat(3,1fr);gap:16px}article{break-inside:avoid}img,video{width:100%;height:160px;object-fit:contain;background:#111}</style>");
    for row in rows {
        html.push_str("<article>");
        if let Some(f) = row["file"].as_str() {
            html += &if api::is_video_path(f) {
                format!("<video controls src='{f}'></video>")
            } else {
                format!("<img src='{f}'>")
            };
        }
        for k in ["code", "scene", "title", "note"] {
            if let Some(t) = row[k].as_str() {
                html += &format!(
                    "<div>{}</div>",
                    t.replace('&', "&amp;")
                        .replace('<', "&lt;")
                        .replace('>', "&gt;")
                );
            }
        }
        html += "</article>";
    }
    std::fs::write(dir.join("contact-sheet.html"), html)?;
    Ok(format!("{} • {failed} failed", dir.display()))
}
