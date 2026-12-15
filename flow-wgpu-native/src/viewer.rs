use super::*;
#[derive(Default)]
pub struct Viewer {
    rect: Option<Rect>,
    large: bool,
    dock: bool,
    lock: bool,
    aspect: f32,
    extra: f32,
}
impl Viewer {
    fn bounds(&mut self, screen: Rect, a: f32, video: bool) -> Rect {
        self.aspect = a.max(0.05);
        self.extra = if video { 152. } else { 108. };
        if self.large {
            return screen;
        }
        let limit = screen.shrink(8.);
        let h = (if video { 640. } else { 560. }) / self.aspect.max(1.);
        let size = egui::vec2((h * a + 20.).max(350.), h + self.extra);
        let mut r = self.rect.unwrap_or_else(|| {
            Rect::from_min_size(
                egui::pos2(
                    screen.right() - size.x - 16.,
                    screen.center().y - size.y / 2.,
                ),
                size,
            )
        });
        let sz = r.size().min(limit.size());
        if self.dock {
            r.min.x = limit.right() - sz.x;
        }
        Rect::from_min_size(r.min.max(limit.min).min(limit.max - sz), sz)
    }
    fn drag(&mut self, ui: &mut egui::Ui, r: Rect) {
        if self.large {
            return;
        }
        let head = Rect::from_min_max(
            r.min + Vec2::splat(7.),
            r.right_top() + egui::vec2(-250., 48.),
        );
        let resp = ui
            .interact(head, Id::new("move preview"), egui::Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::Grab);
        if resp.double_clicked() {
            self.large = true;
        }
        if resp.dragged() {
            self.rect = Some(r.translate(resp.drag_delta()));
        }
        for (x, y) in [
            (0, -1),
            (0, 1),
            (-1, 0),
            (1, 0),
            (-1, -1),
            (1, 1),
            (-1, 1),
            (1, -1),
        ] {
            let handle = |lo: f32, hi: f32, n: i32| match n {
                -1 => (lo, lo + 8.),
                1 => (hi - 8., hi),
                _ => (lo + 8., hi - 8.),
            };
            let (l, h) = handle(r.left(), r.right(), x);
            let (t, b) = handle(r.top(), r.bottom(), y);
            let cursor = match (x, y) {
                (0, _) => egui::CursorIcon::ResizeVertical,
                (_, 0) => egui::CursorIcon::ResizeHorizontal,
                _ if x == y => egui::CursorIcon::ResizeNwSe,
                _ => egui::CursorIcon::ResizeNeSw,
            };
            let resp = ui
                .interact(
                    Rect::from_min_max(egui::pos2(l, t), egui::pos2(h, b)),
                    Id::new(("edge preview", x, y)),
                    egui::Sense::drag(),
                )
                .on_hover_cursor(cursor);
            if resp.dragged() {
                let d = resp.drag_delta();
                let mut w = (r.width() + x as f32 * d.x).max(340.);
                let mut h = (r.height() + y as f32 * d.y).max(260.);
                if self.lock {
                    if x == 0 {
                        w = ((h - self.extra) * self.aspect + 20.).max(340.);
                    }
                    h = (w - 20.) / self.aspect + self.extra;
                }
                let at = egui::pos2(
                    if x < 0 { r.right() - w } else { r.left() },
                    if y < 0 { r.bottom() - h } else { r.top() },
                );
                self.rect = Some(Rect::from_min_size(at, egui::vec2(w, h)));
            }
        }
    }
}
impl App {
    pub(super) fn preview_window(&mut self, ctx: &egui::Context) {
        let Some(path) = self.preview.clone() else {
            self.preview_zoom = None;
            self.preview_pan = egui::Vec2::ZERO;
            self.player = None;
            self.preview_last.clear();
            return;
        };
        if self.preview_last != path {
            self.preview_last = path.clone();
            self.preview_zoom = None;
            self.preview_pan = egui::Vec2::ZERO;
            self.player = None;
        }
        let lower = path.to_ascii_lowercase();
        let is_video = [".mp4", ".mov", ".webm", ".mkv"]
            .iter()
            .any(|e| lower.ends_with(e));
        let file = path.rsplit('/').next().unwrap_or(&path).to_owned();
        let current = self.nodes.iter().find(|n| {
            n.media.contains(&path)
                && matches!(n.ty.as_str(), "image" | "video" | "output" | "video-output")
        });
        let label = current
            .map(|n| format!("{}  {}", self.code(n), n.title))
            .unwrap_or_default();
        let current_id = current.map(|n| n.id.clone());
        if !ctx.wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::F)) {
                self.viewer.large = !self.viewer.large;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::P)) {
                if let Some(id) = &current_id {
                    self.pick(id)
                }
            }
            let delta = ctx.input(|i| {
                i.key_pressed(egui::Key::ArrowRight) as i32
                    - i.key_pressed(egui::Key::ArrowLeft) as i32
            });
            if delta != 0 {
                let paths: Vec<_> = self
                    .nodes
                    .iter()
                    .filter(|n| {
                        matches!(n.ty.as_str(), "image" | "video" | "output" | "video-output")
                    })
                    .flat_map(|n| n.media.iter())
                    .collect();
                if let Some(i) = paths.iter().position(|p| **p == path) {
                    self.preview = Some(
                        paths[(i as i32 + delta).rem_euclid(paths.len() as i32) as usize].clone(),
                    );
                    ctx.request_repaint();
                }
            }
        }
        if is_video && self.player.is_none() {
            self.player = Some(player::Player::new(ctx, &path, &self.origin));
        }
        // full = native-resolution texture (image, or current video frame); low = quick thumbnail.
        let (full, low, failed) = if is_video {
            let p = self.player.as_mut().unwrap();
            let f = p.frame(ctx);
            let err = p.error.is_some();
            let low = if f.is_none() {
                self.media.get(&path)
            } else {
                None
            };
            (f, low, err)
        } else {
            let full = self.media.get_full(&path);
            let low = if full.is_none() {
                self.media.get_preview(&path)
            } else {
                None
            };
            (full, low, self.media.is_failed(&format!("full:{path}")))
        };
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let screen = ctx.screen_rect();
        let aspect = full
            .or(low)
            .map(|(_, s)| s[0] as f32 / s[1].max(1) as f32)
            .unwrap_or(1.6);
        let frame_rect = self.viewer.bounds(screen, aspect, is_video);
        let gray = egui::Color32::from_gray;
        egui::Area::new(egui::Id::new("preview-viewer"))
            .order(egui::Order::Foreground)
            .movable(false)
            .constrain(false)
            .fixed_pos(frame_rect.min)
            .show(ctx, |ui| {
                ui.set_clip_rect(frame_rect);
                ui.set_min_size(frame_rect.size());
                self.viewer.drag(ui, frame_rect);
                let painter = ui.painter().clone();
                painter.rect_filled(frame_rect, 14., egui::Color32::from_rgb(14, 14, 15));
                painter.rect_stroke(
                    frame_rect,
                    14.,
                    egui::Stroke::new(1_f32, gray(52)),
                    egui::StrokeKind::Inside,
                );
                let head =
                    egui::Rect::from_min_size(frame_rect.min, egui::vec2(frame_rect.width(), 52.));
                let foot_h = if is_video { 100. } else { 56. };
                let foot = egui::Rect::from_min_max(
                    egui::pos2(frame_rect.left(), frame_rect.bottom() - foot_h),
                    frame_rect.max,
                );
                let view = egui::Rect::from_min_max(
                    egui::pos2(frame_rect.left() + 10., head.bottom()),
                    egui::pos2(frame_rect.right() - 10., foot.top()),
                );
                painter.rect_filled(view, 8., egui::Color32::from_rgb(6, 6, 7));
                // --- viewer: wheel zooms at the cursor, drag pans, double-click toggles 1:1 / fit ---
                let tex = full.or(low);
                let (tex_px, real_px) = match (full, low) {
                    (Some((_, s)), _) => (s, Some(s)),
                    (None, Some((_, s))) => (s, None),
                    _ => ([1, 1], None),
                };
                let orig = real_px
                    .map(|s| egui::vec2(s[0] as f32, s[1] as f32))
                    .unwrap_or(egui::vec2(tex_px[0] as f32, tex_px[1] as f32));
                let fit = (view.width() / orig.x)
                    .min(view.height() / orig.y)
                    .min(if real_px.is_some() { 1. } else { 8. })
                    .max(0.01);
                let resp = ui.interact(
                    view,
                    egui::Id::new("preview-pan"),
                    egui::Sense::click_and_drag(),
                );
                let mut zoom = self.preview_zoom.unwrap_or(fit);
                if resp.hovered() {
                    let scroll = ctx.input(|i| i.raw_scroll_delta.y + i.zoom_delta().ln() * 300.);
                    if scroll != 0. {
                        let f = (scroll.clamp(-240., 240.) * 0.0022).exp();
                        let nz = (zoom * f).clamp(fit.min(0.05), 16.);
                        if let Some(p) = resp.hover_pos() {
                            let c = view.center() + self.preview_pan;
                            self.preview_pan += (p - c) * (1. - nz / zoom);
                        }
                        zoom = nz;
                        self.preview_zoom = Some(zoom);
                    }
                }
                if resp.dragged() {
                    self.preview_pan += resp.drag_delta();
                    self.preview_zoom = Some(zoom);
                }
                if resp.double_clicked() {
                    if self.preview_zoom.is_some_and(|z| (z - 1.).abs() < 0.01) || real_px.is_none()
                    {
                        self.preview_zoom = None;
                    } else {
                        if let Some(p) = resp.interact_pointer_pos() {
                            let c = view.center() + self.preview_pan;
                            self.preview_pan += (p - c) * (1. - 1. / zoom);
                        }
                        self.preview_zoom = Some(1.);
                    }
                    zoom = self.preview_zoom.unwrap_or(fit);
                }
                if self.preview_zoom.is_none() {
                    self.preview_pan = egui::Vec2::ZERO;
                }
                let size = orig * zoom;
                let lim = ((size + view.size()) * 0.5 - egui::vec2(60., 60.)).max(egui::Vec2::ZERO);
                self.preview_pan = self.preview_pan.clamp(-lim, lim);
                let img_rect = egui::Rect::from_center_size(view.center() + self.preview_pan, size);
                let vp = painter.with_clip_rect(view);
                if let Some((id, _)) = tex {
                    vp.rect_filled(img_rect.intersect(view), 0., gray(24));
                    vp.image(
                        id,
                        img_rect,
                        egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)),
                        egui::Color32::WHITE,
                    );
                } else {
                    vp.text(
                        view.center(),
                        egui::Align2::CENTER_CENTER,
                        "Đang tải…",
                        egui::FontId::proportional(16.),
                        egui::Color32::GRAY,
                    );
                }
                if resp.dragged() {
                    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                } else if resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::Grab);
                }
                // --- header ---
                let title = if label.is_empty() {
                    file.clone()
                } else {
                    label.clone()
                };
                painter
                    .with_clip_rect(Rect::from_min_max(
                        head.min,
                        head.max - egui::vec2(250., 0.),
                    ))
                    .text(
                        head.left_center() + egui::vec2(16., -8.),
                        egui::Align2::LEFT_CENTER,
                        &title,
                        egui::FontId::proportional(14.5),
                        gray(235),
                    );
                let kind = if is_video { "video" } else { "px gốc" };
                let info = match (real_px, failed) {
                    (Some(s), _) => format!(
                        "{} × {} {kind}  ·  {:.0}%  ·  {}",
                        s[0],
                        s[1],
                        zoom * 100.,
                        file
                    ),
                    (None, true) => format!("không tải được bản gốc  ·  {file}"),
                    (None, false) => format!("đang tải bản gốc…  ·  {file}"),
                };
                painter
                    .with_clip_rect(egui::Rect::from_min_max(
                        head.min,
                        egui::pos2(head.right() - 250., head.bottom()),
                    ))
                    .text(
                        head.left_center() + egui::vec2(16., 11.),
                        egui::Align2::LEFT_CENTER,
                        info,
                        egui::FontId::proportional(11.5),
                        gray(140),
                    );
                let mut hb = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_min_max(
                            egui::pos2(head.right() - 245., head.top() + 10.),
                            egui::pos2(head.right() - 10., head.bottom() - 8.),
                        ))
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                hb.spacing_mut().item_spacing.x = 4.;
                if hb
                    .add(
                        egui::Button::new(egui::RichText::new("x").size(15.))
                            .min_size(egui::vec2(30., 28.)),
                    )
                    .on_hover_text("Đóng (Esc)")
                    .clicked()
                {
                    close = true;
                }
                if hb
                    .small_button("F")
                    .on_hover_text("Fullscreen (F)")
                    .clicked()
                {
                    self.viewer.large = !self.viewer.large;
                }
                if hb
                    .add_enabled(
                        real_px.is_some(),
                        egui::Button::new("1:1").min_size(egui::vec2(36., 28.)),
                    )
                    .on_hover_text("Độ phân giải gốc 100% (double-click)")
                    .clicked()
                {
                    self.preview_zoom = Some(1.);
                    self.preview_pan = egui::Vec2::ZERO;
                }
                if hb
                    .add(egui::Button::new("Vừa").min_size(egui::vec2(40., 28.)))
                    .on_hover_text("Vừa khung")
                    .clicked()
                {
                    self.preview_zoom = None;
                }
                if hb
                    .add(egui::Button::new("+").min_size(egui::vec2(28., 28.)))
                    .clicked()
                {
                    self.preview_zoom = Some((zoom * 1.25).min(16.));
                }
                if hb
                    .add(egui::Button::new("−").min_size(egui::vec2(28., 28.)))
                    .clicked()
                {
                    self.preview_zoom = Some((zoom / 1.25).max(0.02));
                }
                // --- video transport ---
                if let Some(p) = self.player.as_mut().filter(|_| is_video) {
                    let bar = egui::Rect::from_min_size(
                        foot.min + egui::vec2(14., 8.),
                        egui::vec2(foot.width() - 28., 34.),
                    );
                    let mut vb = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(bar)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    let icon = if p.playing { "II" } else { "▶" };
                    let typing = ctx.wants_keyboard_input();
                    if vb
                        .add(
                            egui::Button::new(egui::RichText::new(icon).size(15.))
                                .min_size(egui::vec2(36., 30.)),
                        )
                        .on_hover_text("Phát / dừng (Space)")
                        .clicked()
                        || (!typing && ctx.input(|i| i.key_pressed(egui::Key::Space)))
                    {
                        p.toggle();
                    }
                    let dur = p.info.map(|i| i.duration).unwrap_or(0.).max(0.01);
                    let fps = p.info.map(|i| i.fps).unwrap_or(24.);
                    let mut t = p.pos;
                    vb.spacing_mut().slider_width = (bar.width() - 230.).max(80.);
                    let r = vb.add(egui::Slider::new(&mut t, 0.0..=dur).show_value(false));
                    if r.drag_stopped() || (r.changed() && !r.dragged()) {
                        p.seek(t);
                    } else if r.dragged() {
                        p.pos = t;
                    }
                    vb.label(
                        egui::RichText::new(format!("{:.2}/{:.2}s · {:.0}fps", p.pos, dur, fps))
                            .monospace()
                            .size(11.)
                            .color(gray(170)),
                    );
                }
                // --- actions ---
                let mut fb = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(
                            egui::Rect::from_min_max(
                                egui::pos2(foot.left(), foot.bottom() - 56.),
                                foot.max,
                            )
                            .shrink2(egui::vec2(14., 12.)),
                        )
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                fb.spacing_mut().item_spacing.x = 8.;
                if foot.width() > 480.
                    && is_video
                    && fb
                        .add(egui::Button::new("Mở bằng mpv").min_size(egui::vec2(0., 30.)))
                        .clicked()
                {
                    if let Err(e) = self.studio.play(&path) {
                        self.status = e;
                    }
                }
                if !is_video
                    && fb
                        .add(egui::Button::new("Sửa ảnh").min_size(egui::vec2(0., 30.)))
                        .clicked()
                {
                    self.studio
                        .open_media(studio::Page::Image, &path, &self.graph, &self.jobs);
                    close = true;
                }
                if fb
                    .add(egui::Button::new("Nguồn gốc").min_size(egui::vec2(0., 30.)))
                    .clicked()
                {
                    self.studio
                        .open_media(studio::Page::Lineage, &path, &self.graph, &self.jobs);
                    close = true;
                }
                if foot.width() > 490.
                    && (path.starts_with("/files/") || path.starts_with("/assets/"))
                    && fb
                        .add(egui::Button::new("App ngoài").min_size(egui::vec2(0., 30.)))
                        .clicked()
                {
                    let _ = std::process::Command::new("xdg-open")
                        .arg(format!("{}{}", self.origin, path))
                        .spawn();
                }
                if let Some(id) = &current_id {
                    if fb.small_button("Chọn").on_hover_text("P").clicked() {
                        self.pick(id);
                    }
                }
                if let Some(p) = self.player.as_mut() {
                    if fb
                        .small_button(if p.audible { "Mute" } else { "Audio" })
                        .clicked()
                    {
                        p.audible = !p.audible;
                        p.sync_audio();
                    }
                    if !ctx.wants_keyboard_input() {
                        if ctx.input(|i| i.key_pressed(egui::Key::Comma)) {
                            p.step(-1.);
                        }
                        if ctx.input(|i| i.key_pressed(egui::Key::Period)) {
                            p.step(1.);
                        }
                    }
                }
                fb.menu_button("...", |ui| {
                    if let Some(p) = self.player.as_mut() {
                        ui.horizontal(|ui| {
                            if ui.button("-1 frame").clicked() {
                                p.step(-1.);
                            }
                            if ui.button("+1 frame").clicked() {
                                p.step(1.);
                            }
                        });
                        ui.horizontal(|ui| {
                            for speed in [0.25, 0.5, 1., 1.5, 2.] {
                                if ui
                                    .selectable_label(p.rate == speed, format!("{speed}x"))
                                    .clicked()
                                {
                                    p.set_rate(speed);
                                }
                            }
                        });
                        if ui.button("mpv").clicked() {
                            if let Err(e) = self.studio.play(&path) {
                                self.status = e;
                            }
                        }
                        ui.separator();
                    }

                    ui.checkbox(&mut self.viewer.dock, "Ghim phải");
                    ui.checkbox(&mut self.viewer.lock, "Khóa tỷ lệ");
                    if ui.button("Tự vừa ảnh").clicked() {
                        self.viewer.rect = None;
                        self.viewer.large = false;
                    }
                });
            });
        if close {
            self.preview = None;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adaptive_bounds() {
        let s = Rect::from_min_size(Pos2::ZERO, egui::vec2(1920., 1080.));
        let mut v = Viewer::default();
        let a = v.bounds(s, 16. / 9., false);
        let b = v.bounds(s, 9. / 16., false);
        assert!(a.width() > a.height() && b.width() < b.height());
        assert!(s.contains_rect(b));
        v.rect = Some(Rect::from_min_size(
            egui::pos2(80., 50.),
            egui::vec2(710., 370.),
        ));
        assert_eq!(v.bounds(s, 1., true).size(), egui::vec2(710., 370.));
    }
}
