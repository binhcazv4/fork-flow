use eframe::egui::{self, ColorImage, Context, TextureHandle};
use std::{
    collections::{HashMap, HashSet},
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
    time::Duration,
};
struct Entry {
    texture: TextureHandle,
    stamp: u64,
}
pub struct Cache {
    tx: SyncSender<String>,
    priority: SyncSender<String>,
    rx: Receiver<(String, Option<ColorImage>)>,
    entries: HashMap<String, Entry>,
    pending: HashSet<String>,
    failed: HashSet<String>,
    clock: u64,
}
impl Cache {
    pub fn new(ctx: Context, origin: String) -> Self {
        let (tx, requests) = mpsc::sync_channel::<String>(24);
        let (priority, urgent) = mpsc::sync_channel::<String>(6);
        let (out, rx) = mpsc::sync_channel(8);
        for requests in [requests, urgent] {
            let out = out.clone();
            let ctx = ctx.clone();
            let origin = origin.clone();
            thread::spawn(move || {
                let client = reqwest::blocking::Client::builder()
                    .no_proxy()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(12))
                    .build()
                    .ok();
                while let Ok(path) = requests.recv() {
                    let img = (|| {
                        let c = client.as_ref()?;
                        let full = path.starts_with("full:");
                        let (mask, preview, url) = if let Some(url) = path.strip_prefix("tiny:") {
                            (false, false, url)
                        } else if let Some(url) = path.strip_prefix("medium:") {
                            (false, false, url)
                        } else if let Some(url) = path.strip_prefix("mask:") {
                            (true, false, url)
                        } else if let Some(url) = path.strip_prefix("preview:") {
                            (false, true, url)
                        } else if let Some(url) = path.strip_prefix("full:") {
                            (false, true, url)
                        } else {
                            (false, false, path.as_str())
                        };
                        if !url.starts_with("/files/") && !url.starts_with("/assets/") {
                            return None;
                        }
                        let limit = if path.starts_with("tiny:") {
                            48
                        } else if path.starts_with("medium:") {
                            256
                        } else if mask {
                            256
                        } else if preview {
                            512
                        } else {
                            128
                        };
                        let lower = url.to_ascii_lowercase();
                        if [".mp4", ".mov", ".webm", ".mkv"]
                            .iter()
                            .any(|e| lower.ends_with(e))
                        {
                            // Video: grab one frame with ffmpeg (1 s in, falls back to the first frame).
                            let grab = |at: &str| {
                                let scale = format!(
                                    "scale={limit}:{limit}:force_original_aspect_ratio=decrease"
                                );
                                std::process::Command::new("ffmpeg")
                                    .args(["-v", "error", "-ss", at, "-i"])
                                    .arg(format!("{origin}{url}"))
                                    .args([
                                        "-frames:v",
                                        "1",
                                        "-vf",
                                        if full { "scale=iw:ih" } else { &scale },
                                        "-f",
                                        "image2pipe",
                                        "-vcodec",
                                        "png",
                                        "-",
                                    ])
                                    .stdin(std::process::Stdio::null())
                                    .stderr(std::process::Stdio::null())
                                    .output()
                                    .ok()
                                    .filter(|o| o.status.success() && !o.stdout.is_empty())
                                    .map(|o| o.stdout)
                            };
                            let png = grab("1").or_else(|| grab("0"))?;
                            let frame = image::load_from_memory(&png).ok()?;
                            let d = if full {
                                frame.to_rgba8()
                            } else {
                                frame.thumbnail(limit, limit).to_rgba8()
                            };
                            return Some(ColorImage::from_rgba_unmultiplied(
                                [d.width() as usize, d.height() as usize],
                                d.as_raw(),
                            ));
                        }
                        let mut request = format!("{origin}{url}");
                        if !full && !mask && url.starts_with("/files/") && !url.contains('?') {
                            let tier = match limit {
                                48 => 96,
                                128 => 192,
                                256 => 384,
                                _ => 768,
                            };
                            request.push_str(&format!("?w={tier}"));
                        }
                        let response = c.get(request).send().ok()?.error_for_status().ok()?;
                        use std::io::Read;
                        let mut buf = vec![];
                        let cap = if full { 96 } else { 32 } * 1024 * 1024;
                        response.take(cap + 1).read_to_end(&mut buf).ok()?;
                        if buf.len() as u64 > cap {
                            return None;
                        }
                        let mut reader = image::ImageReader::new(std::io::Cursor::new(buf))
                            .with_guessed_format()
                            .ok()?;
                        let mut limits = image::Limits::default();
                        limits.max_image_width = Some(8192);
                        limits.max_image_height = Some(8192);
                        limits.max_alloc = Some(256 * 1024 * 1024);
                        reader.limits(limits);
                        let decoded = reader.decode().ok()?;
                        let mut d = if full {
                            decoded.to_rgba8()
                        } else {
                            decoded.thumbnail(limit, limit).to_rgba8()
                        };
                        if mask {
                            for p in d.pixels_mut() {
                                let alpha = p.0[0];
                                p.0 = [102, 184, 255, alpha];
                            }
                        }
                        Some(ColorImage::from_rgba_unmultiplied(
                            [d.width() as usize, d.height() as usize],
                            d.as_raw(),
                        ))
                    })();
                    if out.send((path, img)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        }
        Self {
            priority,
            tx,
            rx,
            entries: HashMap::new(),
            pending: HashSet::new(),
            failed: HashSet::new(),
            clock: 0,
        }
    }
    pub fn drain(&mut self, ctx: &Context) {
        while let Ok((key, img)) = self.rx.try_recv() {
            self.pending.remove(&key);
            if let Some(img) = img {
                let options = if key.starts_with("full:") {
                    egui::TextureOptions {
                        magnification: egui::TextureFilter::Nearest,
                        minification: egui::TextureFilter::Linear,
                        wrap_mode: egui::TextureWrapMode::ClampToEdge,
                        mipmap_mode: Some(egui::TextureFilter::Linear),
                    }
                } else {
                    egui::TextureOptions::LINEAR
                };
                let texture = ctx.load_texture(&key, img, options);
                self.entries.insert(
                    key,
                    Entry {
                        texture,
                        stamp: self.clock,
                    },
                );
            } else {
                self.failed.insert(key);
            }
        }
        while self.entries.len() > 1400
            || self
                .entries
                .values()
                .map(|e| {
                    let s = e.texture.size();
                    s[0] * s[1] * 4
                })
                .sum::<usize>()
                > 320 * 1024 * 1024
        {
            if let Some(k) = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.stamp)
                .map(|(k, _)| k.clone())
            {
                self.entries.remove(&k);
            } else {
                break;
            }
        }
    }
    pub fn thumbnail(&mut self, path: &str, size: f32) -> Option<(egui::TextureId, [usize; 2])> {
        let key = if size <= 48. {
            format!("tiny:{path}")
        } else if size <= 128. {
            path.to_owned()
        } else if size <= 256. {
            format!("medium:{path}")
        } else {
            format!("preview:{path}")
        };
        if let Some(t) = self.get(&key) {
            return Some(t);
        }
        for k in [
            path.to_owned(),
            format!("medium:{path}"),
            format!("tiny:{path}"),
            format!("preview:{path}"),
        ] {
            if self.entries.contains_key(&k) {
                return self.get(&k);
            }
        }
        None
    }
    pub fn get_preview(&mut self, path: &str) -> Option<(egui::TextureId, [usize; 2])> {
        if !path.starts_with("/files/") && !path.starts_with("/assets/") {
            return None;
        }
        self.get(&format!("preview:{path}"))
    }
    /// Original resolution (no downscale) for the zoomable preview.
    pub fn get_full(&mut self, path: &str) -> Option<(egui::TextureId, [usize; 2])> {
        if !path.starts_with("/files/") && !path.starts_with("/assets/") {
            return None;
        }
        self.get(&format!("full:{path}"))
    }
    pub fn is_failed(&self, key: &str) -> bool {
        self.failed.contains(key)
    }
    pub fn get_mask(&mut self, path: &str) -> Option<(egui::TextureId, [usize; 2])> {
        if !path.starts_with("/files/editors/") {
            return None;
        }
        self.get(&format!("mask:{path}"))
    }
    pub fn get(&mut self, path: &str) -> Option<(egui::TextureId, [usize; 2])> {
        self.clock += 1;
        if let Some(e) = self.entries.get_mut(path) {
            e.stamp = self.clock;
            return Some((e.texture.id(), e.texture.size()));
        }
        if !self.pending.contains(path)
            && !self.failed.contains(path)
            && (if path.starts_with("full:") {
                &self.priority
            } else {
                &self.tx
            })
            .try_send(path.to_owned())
            .is_ok()
        {
            self.pending.insert(path.to_owned());
        }
        None
    }
}
