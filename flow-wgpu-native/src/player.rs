//! Minimal in-app video player: ffprobe for size/fps/duration, ffmpeg decodes raw RGBA frames
//! on a worker thread, paced to real time; the UI uploads the newest frame into one texture.
use eframe::egui::{self, ColorImage, Context, TextureHandle};
use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, Sender, SyncSender, TryRecvError},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug)]
pub struct Info {
    pub width: usize,
    pub height: usize,
    pub fps: f64,
    pub duration: f64,
}
enum Ctl {
    Play,
    Pause,
    Seek(f64),
    Rate(f64),
}
enum Msg {
    Info(Info),
    Frame(Vec<u8>, f64),
    Error(String),
}
pub struct Player {
    pub path: String,
    ctl: Sender<Ctl>,
    rx: Receiver<Msg>,
    texture: Option<TextureHandle>,
    pub info: Option<Info>,
    pub pos: f64,
    pub playing: bool,
    pub rate: f64,
    pub audible: bool,
    audio: Option<Child>,
    url: String,
    pub error: Option<String>,
}
const MAX_W: usize = 1280;

fn probe(url: &str) -> Result<Info, String> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,r_frame_rate:format=duration",
            "-of",
            "json",
            url,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("ffprobe: {e}"))?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let s = &v["streams"][0];
    let (w, h) = (
        s["width"].as_u64().unwrap_or(0) as usize,
        s["height"].as_u64().unwrap_or(0) as usize,
    );
    if w < 2 || h < 2 || w > 16384 || h > 16384 {
        return Err("no video stream".into());
    }
    let fps = s["r_frame_rate"]
        .as_str()
        .and_then(|r| {
            let (a, b) = r.split_once('/')?;
            let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
            (b > 0. && a > 0.).then_some(a / b)
        })
        .unwrap_or(24.);
    let duration = v["format"]["duration"]
        .as_str()
        .and_then(|d| d.parse().ok())
        .unwrap_or(0.);
    Ok(Info {
        width: w,
        height: h,
        fps,
        duration,
    })
}

fn decode(url: &str, start: f64, w: usize, h: usize) -> std::io::Result<Child> {
    Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-ss",
            &format!("{start:.3}"),
            "-i",
            url,
            "-an",
            "-vf",
        ])
        .arg(format!("scale={w}:{h}"))
        .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
}

fn frame_width(i: Info) -> usize {
    (i.width
        .min(MAX_W)
        .min(1920 * i.width / i.height.max(1))
        .max(2))
        & !1
}
fn worker(url: String, ctl: Receiver<Ctl>, tx: SyncSender<Msg>, ctx: Context) {
    let info = match probe(&url) {
        Ok(i) => i,
        Err(e) => {
            let _ = tx.send(Msg::Error(e));
            return;
        }
    };
    let w = frame_width(info);
    let h = ((info.height as f64 * w as f64 / info.width as f64 / 2.).round() as usize * 2).max(2);
    if tx
        .send(Msg::Info(Info {
            width: info.width,
            height: info.height,
            ..info
        }))
        .is_err()
    {
        return;
    }
    let frame_len = w * h * 4;
    let step = 1. / info.fps.clamp(1., 240.);
    let mut rate = 1.;
    let mut single = false;
    let (mut start, mut playing) = (0_f64, true);
    'restart: loop {
        let Ok(mut child) = decode(&url, start, w, h) else {
            let _ = tx.send(Msg::Error("ffmpeg không chạy được".into()));
            return;
        };
        let mut out = child.stdout.take().unwrap();
        let mut n = 0_u64;
        let mut base = Instant::now();
        loop {
            loop {
                let msg = if playing || single {
                    ctl.try_recv()
                } else {
                    ctl.recv_timeout(Duration::from_millis(50))
                        .map_err(|e| match e {
                            mpsc::RecvTimeoutError::Timeout => TryRecvError::Empty,
                            mpsc::RecvTimeoutError::Disconnected => TryRecvError::Disconnected,
                        })
                };
                match msg {
                    Ok(Ctl::Rate(value)) => {
                        rate = value;
                        base = Instant::now() - Duration::from_secs_f64(n as f64 * step / rate);
                    }
                    Ok(Ctl::Play) => {
                        single = false;
                        playing = true;
                        base = Instant::now() - Duration::from_secs_f64(n as f64 * step / rate);
                    }
                    Ok(Ctl::Pause) => playing = false,
                    Ok(Ctl::Seek(t)) => {
                        let _ = child.kill();
                        let _ = child.wait();
                        single = !playing;
                        start = t.clamp(0., (info.duration - step).max(0.));
                        continue 'restart;
                    }
                    Err(TryRecvError::Disconnected) => {
                        let _ = child.kill();
                        let _ = child.wait();
                        return;
                    }
                    Err(TryRecvError::Empty) => {
                        if playing || single {
                            break;
                        }
                    }
                }
            }
            let mut buf = vec![0_u8; frame_len];
            if out.read_exact(&mut buf).is_err() {
                // End of clip: loop from the start.
                let _ = child.kill();
                let _ = child.wait();
                if n == 0 && start == 0. {
                    let _ = tx.send(Msg::Error("No decodable frames".into()));
                    ctx.request_repaint();
                    return;
                }
                start = 0.;
                continue 'restart;
            }
            let due = base + Duration::from_secs_f64(n as f64 * step / rate);
            let now = Instant::now();
            if due > now {
                thread::sleep(due - now);
            }
            if tx.send(Msg::Frame(buf, start + n as f64 * step)).is_err() {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
            ctx.request_repaint();
            single = false;
            n += 1;
        }
    }
}

impl Player {
    pub fn new(ctx: &Context, path: &str, origin: &str) -> Self {
        let (ctl, crx) = mpsc::channel();
        let (tx, rx) = mpsc::sync_channel(2);
        let url = format!("{origin}{path}");
        let c = ctx.clone();
        let source = url.clone();
        thread::spawn(move || worker(source, crx, tx, c));
        Self {
            path: path.into(),
            ctl,
            rx,
            texture: None,
            info: None,
            pos: 0.,
            playing: true,
            rate: 1.,
            audible: false,
            audio: None,
            url,
            error: None,
        }
    }
    /// Pull the newest decoded frame; returns the texture and its native (source) size.
    pub fn frame(&mut self, ctx: &Context) -> Option<(egui::TextureId, [usize; 2])> {
        let mut latest = None;
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Info(i) => self.info = Some(i),
                Msg::Frame(b, t) => latest = Some((b, t)),
                Msg::Error(e) => self.error = Some(e),
            }
        }
        if let (Some((buf, t)), Some(i)) = (latest, self.info) {
            let w = frame_width(i);
            let h = buf.len() / 4 / w.max(1);
            let img = ColorImage::from_rgba_unmultiplied([w, h], &buf);
            let looped = t + 0.2 < self.pos;
            self.pos = t;
            if looped && self.audible {
                self.sync_audio();
            }
            match &mut self.texture {
                Some(tex) => tex.set(img, egui::TextureOptions::LINEAR),
                None => {
                    self.texture = Some(ctx.load_texture(
                        format!("video:{}", self.path),
                        img,
                        egui::TextureOptions::LINEAR,
                    ))
                }
            }
        }
        if self.playing {
            ctx.request_repaint_after(Duration::from_millis(15));
        }
        let i = self.info?;
        self.texture.as_ref().map(|t| (t.id(), [i.width, i.height]))
    }
    pub fn toggle(&mut self) {
        self.playing = !self.playing;
        self.sync_audio();
        let _ = self
            .ctl
            .send(if self.playing { Ctl::Play } else { Ctl::Pause });
    }
    pub fn seek(&mut self, t: f64) {
        self.pos = t;
        let _ = self.ctl.send(Ctl::Seek(t));
        self.sync_audio();
    }
    pub fn set_rate(&mut self, r: f64) {
        self.rate = r;
        let _ = self.ctl.send(Ctl::Rate(r));
        self.sync_audio();
    }
    pub fn step(&mut self, direction: f64) {
        if self.playing {
            self.toggle();
        }
        if let Some(info) = self.info {
            self.seek((self.pos + direction / info.fps.max(1.)).clamp(0., info.duration.max(0.)));
        }
    }
    fn stop_audio(&mut self) {
        if let Some(mut c) = self.audio.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
    pub fn sync_audio(&mut self) {
        self.stop_audio();
        if !self.playing || !self.audible {
            return;
        }
        let filter = if self.rate < 0.5 {
            "atempo=0.5,atempo=0.5".to_owned()
        } else {
            format!("atempo={}", self.rate)
        };
        self.audio = Command::new("ffplay")
            .args([
                "-nostats",
                "-loglevel",
                "error",
                "-nodisp",
                "-autoexit",
                "-vn",
                "-ss",
                &self.pos.to_string(),
                "-af",
                &filter,
                "-i",
                &self.url,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();
        if self.audio.is_none() {
            self.audible = false;
        }
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.stop_audio();
    }
}
