use crate::{
    graph::{self, Camera, Node},
    media::Cache,
};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, TextureHandle, Vec2,
};
use std::collections::HashMap;
pub fn gray(n: u8) -> Color32 {
    Color32::from_gray(n)
}
pub struct Icons {
    items: HashMap<String, TextureHandle>,
}
impl Icons {
    pub fn new(ctx: &egui::Context) -> Self {
        let mut items = HashMap::new();
        for (name, bytes) in [
            ("logo", include_bytes!("../assets/logo.png").as_slice()),
            (
                "brand-codex",
                include_bytes!("../assets/brands/codex-color.png").as_slice(),
            ),
            (
                "brand-claude-code",
                include_bytes!("../assets/brands/claudecode-color.png").as_slice(),
            ),
            (
                "brand-gemini-cli",
                include_bytes!("../assets/brands/geminicli-color.png").as_slice(),
            ),
            (
                "brand-pi",
                include_bytes!("../assets/brands/pi-color.png").as_slice(),
            ),
            (
                "files",
                include_bytes!("../assets/icons/lc/folder-open.png").as_slice(),
            ),
            (
                "add",
                include_bytes!("../assets/icons/lc/plus.png").as_slice(),
            ),
            (
                "agent",
                include_bytes!("../assets/icons/lc/message-square.png").as_slice(),
            ),
            (
                "inspect",
                include_bytes!("../assets/icons/lc/sliders-horizontal.png").as_slice(),
            ),
            (
                "runs",
                include_bytes!("../assets/icons/lc/clock.png").as_slice(),
            ),
            (
                "image",
                include_bytes!("../assets/icons/lc/image.png").as_slice(),
            ),
            (
                "video",
                include_bytes!("../assets/icons/lc/video.png").as_slice(),
            ),
            (
                "prompt",
                include_bytes!("../assets/icons/lc/type.png").as_slice(),
            ),
            (
                "generate",
                include_bytes!("../assets/icons/lc/sparkles.png").as_slice(),
            ),
            (
                "output",
                include_bytes!("../assets/icons/lc/grid-2x2.png").as_slice(),
            ),
            (
                "section",
                include_bytes!("../assets/icons/lc/workflow.png").as_slice(),
            ),
            (
                "tools",
                include_bytes!("../assets/icons/lc/settings-2.png").as_slice(),
            ),
            (
                "menu",
                include_bytes!("../assets/icons/lc/ellipsis.png").as_slice(),
            ),
            (
                "fit",
                include_bytes!("../assets/icons/lc/maximize.png").as_slice(),
            ),
            (
                "undo",
                include_bytes!("../assets/icons/lc/undo-2.png").as_slice(),
            ),
            (
                "redo",
                include_bytes!("../assets/icons/lc/redo-2.png").as_slice(),
            ),
            (
                "plus",
                include_bytes!("../assets/icons/lc/plus.png").as_slice(),
            ),
            (
                "minus",
                include_bytes!("../assets/icons/lc/minus.png").as_slice(),
            ),
            (
                "save",
                include_bytes!("../assets/icons/lc/save.png").as_slice(),
            ),
            (
                "play",
                include_bytes!("../assets/icons/lc/play.png").as_slice(),
            ),
            (
                "pointer",
                include_bytes!("../assets/icons/lc/mouse-pointer-2.png").as_slice(),
            ),
            (
                "export",
                include_bytes!("../assets/icons/lc/upload.png").as_slice(),
            ),
            (
                "hand",
                include_bytes!("../assets/icons/lc/hand.png").as_slice(),
            ),
            (
                "chevron",
                include_bytes!("../assets/icons/lc/chevron-down.png").as_slice(),
            ),
            (
                "palette",
                include_bytes!("../assets/icons/lc/palette.png").as_slice(),
            ),
            (
                "terminal",
                include_bytes!("../assets/icons/lc/terminal.png").as_slice(),
            ),
            (
                "import",
                include_bytes!("../assets/icons/lc/file-input.png").as_slice(),
            ),
            (
                "panel",
                include_bytes!("../assets/icons/lc/panel-left-close.png").as_slice(),
            ),
            (
                "cpu",
                include_bytes!("../assets/icons/lc/cpu.png").as_slice(),
            ),
            (
                "help",
                include_bytes!("../assets/icons/lc/circle-question-mark.png").as_slice(),
            ),
            (
                "layout",
                include_bytes!("../assets/icons/lc/network.png").as_slice(),
            ),
            (
                "send",
                include_bytes!("../assets/icons/lc/arrow-up.png").as_slice(),
            ),
            (
                "upload",
                include_bytes!("../assets/icons/lc/upload.png").as_slice(),
            ),
            (
                "check",
                include_bytes!("../assets/icons/lc/check.png").as_slice(),
            ),
            (
                "checks",
                include_bytes!("../assets/icons/lc/check-check.png").as_slice(),
            ),
            (
                "clock",
                include_bytes!("../assets/icons/lc/clock.png").as_slice(),
            ),
            (
                "arrow-right",
                include_bytes!("../assets/icons/lc/arrow-right.png").as_slice(),
            ),
            (
                "open",
                include_bytes!("../assets/icons/lc/arrow-up-right.png").as_slice(),
            ),
            (
                "close",
                include_bytes!("../assets/icons/lc/x.png").as_slice(),
            ),
            (
                "film",
                include_bytes!("../assets/icons/lc/film.png").as_slice(),
            ),
        ] {
            if let Ok(img) = image::load_from_memory(bytes) {
                let img = img.to_rgba8();
                let texture = ctx.load_texture(
                    name,
                    egui::ColorImage::from_rgba_unmultiplied(
                        [img.width() as usize, img.height() as usize],
                        img.as_raw(),
                    ),
                    egui::TextureOptions::LINEAR,
                );
                items.insert(name.into(), texture);
            }
        }
        Self { items }
    }
    pub fn draw(&self, p: &Painter, r: Rect, name: &str) {
        let tint = if name == "logo" || name.starts_with("brand-") {
            Color32::WHITE
        } else {
            gray(196)
        };
        self.draw_tinted(p, r, name, tint);
    }
    pub fn draw_tinted(&self, p: &Painter, r: Rect, name: &str, tint: Color32) {
        if let Some(t) = self.items.get(name) {
            p.image(
                t.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
                tint,
            );
        }
    }
    /// Web-style rail/tool button: 40×40, hover gray, active = white tile with dark icon.
    pub fn tool(&self, ui: &mut egui::Ui, name: &str, label: &str, active: bool) -> bool {
        let (r, resp) = ui.allocate_exact_size(egui::vec2(40., 40.), egui::Sense::click());
        if active {
            ui.painter().rect_filled(r, 8., gray(232));
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 8., gray(36));
        }
        self.draw_tinted(
            ui.painter(),
            Rect::from_center_size(r.center(), Vec2::splat(20.)),
            name,
            if active { gray(20) } else { gray(190) },
        );
        resp.on_hover_text(label).clicked()
    }
}
struct Card<'a> {
    p: &'a Painter,
    r: Rect,
    z: f32,
}
impl Card<'_> {
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        self.r.min + egui::vec2(x, y) * self.z
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.pt(x, y), egui::vec2(w, h) * self.z)
    }
    fn text(&self, x: f32, y: f32, s: &str, size: f32, c: Color32) {
        self.p.text(
            self.pt(x, y),
            Align2::LEFT_TOP,
            s,
            FontId::proportional((size * self.z).max(1.)),
            c,
        );
    }
    fn wrap(&self, x: f32, y: f32, w: f32, h: f32, s: &str, size: f32, c: Color32) {
        let r = self.rect(x, y, w, h);
        if r.width() < 5. || r.height() < 3. {
            return;
        }
        let p = self.p.with_clip_rect(r.intersect(self.p.clip_rect()));
        let galley = p.layout(
            s.to_owned(),
            FontId::proportional((size * self.z).max(1.)),
            c,
            r.width(),
        );
        p.galley(r.min, galley, c);
    }
    fn line(&self, y: f32, w: f32, c: Color32) {
        self.p.line_segment(
            [self.pt(0., y), self.pt(w, y)],
            Stroke::new(self.z.max(0.5), c),
        );
    }
    fn field(&self, x: f32, y: f32, w: f32, h: f32, text: &str) {
        let r = self.rect(x, y, w, h);
        self.p.rect_filled(r, 4. * self.z, gray(13));
        self.p.rect_stroke(
            r,
            4. * self.z,
            Stroke::new(self.z.max(0.5), gray(65)),
            egui::StrokeKind::Inside,
        );
        self.wrap(x + 9., y + 8., w - 18., h - 14., text, 12., gray(199));
    }
    fn button(&self, x: f32, y: f32, w: f32, h: f32, label: &str) {
        let r = self.rect(x, y, w, h);
        self.p.rect_filled(r, 6. * self.z, gray(21));
        self.p.rect_stroke(
            r,
            6. * self.z,
            Stroke::new(self.z.max(0.5), gray(64)),
            egui::StrokeKind::Inside,
        );
        self.p.text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(11. * self.z),
            gray(215),
        );
    }
    /// Web-style action row: icon + label on the left, optional trailing glyph on the right.
    fn action(
        &self,
        icons: &Icons,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        icon: &str,
        label: &str,
        trail: &str,
    ) {
        let r = self.rect(x, y, w, h);
        self.p.rect_filled(r, 6. * self.z, gray(21));
        self.p.rect_stroke(
            r,
            6. * self.z,
            Stroke::new(self.z.max(0.5), gray(64)),
            egui::StrokeKind::Inside,
        );
        if !icon.is_empty() {
            icons.draw(self.p, self.rect(x + 11., y + h / 2. - 6.5, 13., 13.), icon);
        }
        self.text(
            x + if icon.is_empty() { 11. } else { 30. },
            y + h / 2. - 7.,
            label,
            11.,
            gray(222),
        );
        if !trail.is_empty() {
            icons.draw(
                self.p,
                self.rect(x + w - 24., y + h / 2. - 6., 12., 12.),
                trail,
            );
        }
    }
    fn pill(&self, icons: &Icons, x: f32, y: f32, on: bool, label: &str) {
        let r = self.rect(x, y, 78., 30.);
        self.p.rect_filled(
            r,
            15. * self.z,
            if on {
                gray(238)
            } else {
                Color32::from_black_alpha(150)
            },
        );
        self.p.rect_stroke(
            r,
            15. * self.z,
            Stroke::new(self.z.max(0.5), gray(if on { 238 } else { 96 })),
            egui::StrokeKind::Inside,
        );
        icons.draw_tinted(
            self.p,
            self.rect(x + 10., y + 8., 14., 14.),
            "check",
            if on { gray(20) } else { gray(200) },
        );
        self.text(
            x + 30.,
            y + 7.,
            label,
            12.,
            if on { gray(15) } else { gray(235) },
        );
    }
    fn image(&self, rect: Rect, src: Option<&str>, cache: &mut Cache) {
        self.p.rect_filled(rect, 4. * self.z, gray(39));
        if let Some((tex, size)) =
            src.and_then(|s| cache.thumbnail(s, rect.width().max(rect.height())))
        {
            let a = size[0] as f32 / size[1].max(1) as f32;
            let target = rect.width() / rect.height().max(1.);
            let uv = if a > target {
                let w = target / a;
                Rect::from_min_max(egui::pos2((1. - w) / 2., 0.), egui::pos2((1. + w) / 2., 1.))
            } else {
                let h = a / target;
                Rect::from_min_max(egui::pos2(0., (1. - h) / 2.), egui::pos2(1., (1. + h) / 2.))
            };
            self.p.image(tex, rect, uv, Color32::WHITE);
        } else {
            self.p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                if src.is_some() {
                    "Preview"
                } else {
                    "No media yet"
                },
                FontId::proportional(11. * self.z),
                gray(130),
            );
        }
    }
}
pub fn paint(
    p: &Painter,
    n: &Node,
    camera: Camera,
    origin: Pos2,
    icons: &Icons,
    cache: &mut Cache,
    usage: &crate::usage::Usage,
    selected: bool,
    detail: bool,
) {
    let r = camera.rect(n.rect, origin);
    if !r.intersects(p.clip_rect()) {
        return;
    }
    let scale = if n.ty == "section" {
        1.
    } else {
        graph::NODE_SCALE
    };
    let z = camera.zoom * scale;
    let c = Card { p, r, z };
    let k = graph::kind(&n.ty);
    let w = n.rect.width() / scale;
    let h = n.rect.height() / scale;
    let d = &n.data;
    if n.ty == "section" {
        if z < 0.65 {
            if r.width() > 100. && r.height() > 55. && z >= 0.14 {
                let t = crate::model::short(&n.title, ((r.width() - 16.) / 8.) as usize);
                p.with_clip_rect(r.intersect(p.clip_rect())).text(
                    r.min + egui::vec2(5., 2.),
                    Align2::LEFT_TOP,
                    t,
                    FontId::proportional(11.),
                    gray(202),
                );
            }
        } else {
            c.text(26., 23., &n.title, 18., gray(190));
            c.wrap(
                26.,
                49.,
                (w - 185.).max(20.),
                36.,
                d["subtitle"].as_str().unwrap_or(""),
                11.,
                gray(138),
            );
            c.button(w - 150., 18., 126., 30., "Focus flow");
        }
        return;
    }
    if camera.zoom < 0.65 || (!detail && z < 0.75) {
        let inset = r.shrink((r.width() * 0.035).clamp(0.5, 5.));
        if !inset.is_positive() {
            return;
        }
        if let Some(src) = n.media.first() {
            c.image(inset, Some(src), cache);
        } else if r.width() > 14. && r.height() > 14. {
            let side = (r.height() * 0.42).min(r.width() * 0.42).min(28.);
            icons.draw(
                p,
                Rect::from_center_size(r.center(), Vec2::splat(side)),
                k.icon,
            );
        }
        if r.width() >= 84. && r.height() > 22. {
            let bar = Rect::from_min_size(r.min, egui::vec2(r.width(), 18.));
            p.rect_filled(bar, 3., Color32::from_black_alpha(210));
            p.with_clip_rect(bar.intersect(p.clip_rect())).text(
                bar.left_center() + egui::vec2(4., 0.),
                Align2::LEFT_CENTER,
                crate::model::short(&n.title, ((r.width() - 12.) / 7.) as usize),
                FontId::proportional(11.),
                gray(225),
            );
        }
        if n.running {
            p.circle_filled(
                r.right_top() + egui::vec2(-8., 8.),
                4.,
                Color32::from_rgb(255, 200, 90),
            );
        }
        return;
    }
    icons.draw(p, c.rect(14., 15., 15., 15.), k.icon);
    c.wrap(37., 15., w - 68., 25., &n.title, 12., gray(222));
    icons.draw(p, c.rect(w - 27., 15., 16., 16.), "menu");
    c.line(45., w, gray(66));
    for port in k.ports {
        let point = camera.screen(graph::socket(n, *port), origin);
        p.circle_filled(point, (5. * z).max(1.4), gray(212));
        p.circle_stroke(
            point,
            (5. * z).max(1.4),
            Stroke::new((2. * z).max(0.5), gray(48)),
        );
        if (selected
            || p.clip_rect().contains(point)
                && p.ctx()
                    .pointer_hover_pos()
                    .is_some_and(|pos| r.contains(pos)))
            && z > 0.5
        {
            p.text(
                point + egui::vec2(if port.out { 8. } else { -8. }, 0.) * z,
                if port.out {
                    Align2::LEFT_CENTER
                } else {
                    Align2::RIGHT_CENTER
                },
                port.label,
                FontId::proportional(8. * z),
                gray(195),
            );
        }
    }
    match n.ty.as_str() {
        "image" => {
            c.image(
                c.rect(10., 55., w - 20., 220.),
                n.media.first().map(String::as_str),
                cache,
            );
            if !n.media.is_empty() {
                c.pill(icons, 18., 63., d["picked"] == true, "Chọn");
            }
            icons.draw(p, c.rect(13., 285., 12., 12.), "image");
            c.wrap(
                31.,
                284.,
                w - 44.,
                20.,
                d["subtitle"]
                    .as_str()
                    .map(|s| s.rsplit('/').next().unwrap_or(s))
                    .or(n.media.first().map(|s| s.rsplit('/').next().unwrap_or(s)))
                    .unwrap_or("No image added"),
                10.,
                gray(170),
            );
            c.action(
                icons,
                12.,
                h - 44.,
                w - 24.,
                32.,
                "upload",
                if n.media.is_empty() {
                    "Upload image"
                } else {
                    "Replace image"
                },
                "",
            );
        }
        "prompt" => {
            let text = d["text"].as_str().unwrap_or("");
            let first: String = text.chars().take(90).collect();
            c.wrap(
                12.,
                55.,
                w - 24.,
                34.,
                &format!(
                    "{first}{}",
                    if text.chars().count() > 90 { "…" } else { "" }
                ),
                10.,
                gray(150),
            );
            c.button(
                12.,
                h - 50.,
                w - 24.,
                36.,
                &format!("Xem prompt  ·  {} ký tự   ↗", text.chars().count()),
            );
        }
        "video" => {
            let r = c.rect(10., 55., w - 20., 220.);
            c.image(r, n.media.first().map(String::as_str), cache);
            icons.draw(
                p,
                Rect::from_center_size(r.center(), Vec2::splat(30. * z)),
                "video",
            );
            c.wrap(
                13.,
                286.,
                w - 26.,
                20.,
                d["subtitle"].as_str().unwrap_or(""),
                10.,
                gray(205),
            );
        }
        "template" => {
            c.field(10., 55., w - 20., 200., d["text"].as_str().unwrap_or(""));
            if n.ty == "template" {
                c.text(14., h - 29., "Template fields", 10., gray(140));
            }
        }
        "variations" => {
            c.field(10., 55., w - 20., 142., d["lines"].as_str().unwrap_or(""));
            c.line(h - 34., w, gray(66));
            c.text(14., h - 23., "Prompt variations", 9., gray(143));
        }
        "prompt-set" => {
            let items = d["prompts"].as_array();
            c.text(
                14.,
                58.,
                &format!("{} scenes", items.map_or(0, Vec::len)),
                12.,
                gray(170),
            );
            if let Some(items) = items {
                for (i, item) in items
                    .iter()
                    .take((((h - 158.) / 40.).floor() as usize).min(7))
                    .enumerate()
                {
                    let y = 86. + i as f32 * 40.;
                    c.line(y, w, gray(37));
                    c.text(14., y + 13., &format!("{:02}", i + 1), 10., gray(170));
                    c.wrap(
                        44.,
                        y + 12.,
                        w - 124.,
                        25.,
                        item["label"].as_str().unwrap_or("Scene"),
                        12.,
                        gray(238),
                    );
                    c.text(
                        w - 65.,
                        y + 13.,
                        n.scene_status
                            .get(item["id"].as_str().unwrap_or(""))
                            .map(String::as_str)
                            .unwrap_or("Not run"),
                        10.,
                        gray(170),
                    );
                }
            }
            c.button(12., h - 72., (w - 36.) / 2., 32., "Edit scenes");
            c.button(w / 2. + 6., h - 72., (w - 36.) / 2., 32., "Run set");
            c.line(h - 34., w, gray(66));
            c.text(
                14.,
                h - 22.,
                &format!(
                    "{} enabled",
                    items.map_or(0, |xs| xs.iter().filter(|x| x["enabled"] != false).count())
                ),
                9.,
                gray(143),
            );
        }
        "generate" | "video-generate" => {
            let modes = d["modes"].as_array();
            let count = modes.map_or(1, Vec::len).clamp(1, 12);
            c.wrap(
                14.,
                47.,
                w - 78.,
                36.,
                if n.result_text.is_empty() {
                    "Nhập prompt…"
                } else {
                    &n.result_text
                },
                12.,
                gray(220),
            );
            let tile = c.rect(w - 54., 45., 40., 40.);
            p.rect_filled(
                tile,
                7. * z,
                if n.media_count > 0 {
                    Color32::from_rgb(28, 68, 48)
                } else {
                    gray(38)
                },
            );
            icons.draw(
                p,
                c.rect(w - 44., 55., 20., 20.),
                if n.media_count > 0 { "checks" } else { "clock" },
            );
            for i in 0..count {
                let mode = modes.and_then(|m| m.get(i)).unwrap_or(d);
                let y = 89. + 68. * i as f32;
                let provider = mode["providerId"]
                    .as_str()
                    .unwrap_or(if n.ty == "generate" {
                        "codex"
                    } else {
                        "gemini-video"
                    });
                c.field(12., y, w - 24., 32., "");
                c.wrap(
                    20.,
                    y + 9.,
                    w - 40.,
                    18.,
                    &format!(
                        "{}  /  {}",
                        provider,
                        mode["model"].as_str().unwrap_or("default")
                    ),
                    11.,
                    gray(218),
                );
                let estimate = if provider == "codex" {
                    "0 cr".into()
                } else if crate::usage::is_paid(mode) {
                    match usage.estimate(&n.id, mode) {
                        Some(Some(cost)) => format!("~{} cr", crate::fmt_credits(cost)),
                        Some(None) => "? cr".into(),
                        None => "… cr".into(),
                    }
                } else {
                    "? cr".into()
                };
                c.wrap(
                    14.,
                    y + 38.,
                    w - 30.,
                    20.,
                    &format!(
                        "{}   •   {}   •   {}",
                        d["ratio"].as_str().unwrap_or("Auto"),
                        estimate,
                        if n.running {
                            "Running"
                        } else if n.failed {
                            "Failed"
                        } else if n.media_count > 0 {
                            "Có kết quả"
                        } else {
                            "Ready"
                        }
                    ),
                    11.,
                    gray(182),
                );
            }
            c.action(
                icons,
                12.,
                h - 45.,
                w - 24.,
                33.,
                "play",
                if n.running {
                    "Đang chạy…"
                } else {
                    "Chạy node này"
                },
                if n.ty == "video-generate" {
                    "video"
                } else {
                    "image"
                },
            );
        }
        "output" | "video-output" => {
            if n.media.is_empty() {
                icons.draw(p, c.rect(w / 2. - 14., 175., 28., 28.), "output");
            } else {
                for (i, src) in n.media.iter().enumerate() {
                    let t = graph::output_tile(w, n.media.len(), i);
                    let r = c.rect(t.min.x, t.min.y, t.width(), t.height());
                    if n.ty == "video-output" {
                        c.image(r, Some(src), cache);
                        icons.draw(
                            p,
                            Rect::from_center_size(r.center(), Vec2::splat(24. * z)),
                            "video",
                        );
                    } else {
                        c.image(r, Some(src), cache);
                    }
                }
                c.pill(icons, 18., 63., d["picked"] == true, "Chọn");
            }
            c.line(h - 97., w, gray(66));
            c.text(
                14.,
                h - 85.,
                &format!(
                    "•  {} {} generated",
                    n.media_count,
                    if n.ty == "video-output" {
                        "videos"
                    } else {
                        "images"
                    }
                ),
                9.,
                gray(173),
            );
            c.action(
                icons,
                12.,
                h - 78.,
                w - 24.,
                33.,
                "play",
                "Preview",
                "arrow-right",
            );
            c.action(
                icons,
                12.,
                h - 39.,
                w - 24.,
                29.,
                "",
                "Open gallery",
                "open",
            );
        }
        "dataset" => {
            let records = d["records"].as_array();
            c.text(
                16.,
                62.,
                &format!("{} records", records.map_or(0, Vec::len)),
                13.,
                gray(228),
            );
            if let Some(records) = records {
                for (i, item) in records.iter().take(6).enumerate() {
                    let y = 93. + i as f32 * 34.;
                    c.field(
                        14.,
                        y,
                        w - 28.,
                        30.,
                        item["fields"]["author"]
                            .as_str()
                            .or(item["fields"]["title"].as_str())
                            .or(item["id"].as_str())
                            .unwrap_or("Record"),
                    );
                }
            }
            c.button(12., h - 42., w - 24., 30., "Add records");
        }
        "filter" => {
            c.text(14., 61., "Field", 10., gray(163));
            c.field(
                14.,
                77.,
                w - 28.,
                30.,
                d["filterField"].as_str().unwrap_or(""),
            );
            c.text(14., 116., "Values", 10., gray(163));
            c.field(14., 132., w - 28., 34., &d["filterValues"].to_string());
        }
        "prompt-generate" => {
            c.text(
                14.,
                58.,
                d["providerId"].as_str().unwrap_or("Codex"),
                12.,
                gray(220),
            );
            c.text(16., 102., "INSTRUCTIONS", 9., gray(138));
            c.field(10., 118., w - 20., 112., d["text"].as_str().unwrap_or(""));
            c.field(
                13.,
                243.,
                w - 26.,
                h - 298.,
                if n.result_text.is_empty() {
                    "AI result"
                } else {
                    &n.result_text
                },
            );
            c.button(12., h - 45., w - 24., 33., "▶   Run this node");
        }
        _ => {}
    }
}
