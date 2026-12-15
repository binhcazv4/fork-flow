//! Background usage snapshot (Higgsfield balance, project spend, Codex/Claude limits)
//! and per-node credit estimates, both from tools/usage.mjs. Never blocks the UI thread.
use eframe::egui::Context;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Default)]
struct Shared {
    snapshot: Option<Value>,
    estimates: HashMap<String, Option<f64>>,
    pending: std::collections::HashSet<String>,
}

pub struct Usage {
    shared: Arc<Mutex<Shared>>,
    tx: Sender<Req>,
}

enum Req {
    Refresh,
    Estimate(String, Value),
}

fn script() -> PathBuf {
    if let Ok(p) = std::env::var("FLOW_USAGE_SCRIPT") {
        return p.into();
    }
    let exe = std::env::current_exe().unwrap_or_default();
    for dir in exe.ancestors().skip(1).take(4) {
        let p = dir.join("tools/usage.mjs");
        if p.exists() {
            return p;
        }
    }
    dirs_home().join("flow-wgpu-native/tools/usage.mjs")
}

fn dirs_home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn node(args: &[&str]) -> Option<Value> {
    let out = Command::new("node")
        .arg(script())
        .args(args)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

impl Usage {
    pub fn new(ctx: Context, offline: bool) -> Self {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (tx, rx) = channel::<Req>();
        if !offline {
            let s = shared.clone();
            let tick = tx.clone();
            thread::spawn(move || loop {
                let _ = tick.send(Req::Refresh);
                thread::sleep(Duration::from_secs(60));
            });
            thread::spawn(move || {
                while let Ok(req) = rx.recv() {
                    match req {
                        Req::Refresh => {
                            if let Some(v) = node(&[]) {
                                s.lock().unwrap().snapshot = Some(v);
                            }
                        }
                        Req::Estimate(id, data) => {
                            let v = node(&["estimate", &data.to_string()]);
                            let credits = v.as_ref().and_then(|v| v["credits"].as_f64());
                            let mut g = s.lock().unwrap();
                            g.pending.remove(&id);
                            g.estimates.insert(id, credits);
                        }
                    }
                    ctx.request_repaint();
                }
            });
        }
        Self { shared, tx }
    }
    pub fn refresh(&self) {
        self.shared.lock().unwrap().estimates.clear();
        let _ = self.tx.send(Req::Refresh);
    }
    pub fn snapshot(&self) -> Option<Value> {
        self.shared.lock().unwrap().snapshot.clone()
    }
    /// Estimate for one generator node. `None` while pending; `Some(None)` if unknown.
    pub fn estimate(&self, _node_id: &str, data: &Value) -> Option<Option<f64>> {
        let key = format!(
            "{}|{}|{}|{}|{}|{}|{}",
            data["providerId"],
            data["model"],
            data["ratio"],
            data["count"],
            data["video"]["resolution"],
            data["video"]["durationSeconds"],
            data["image"]["resolution"]
        );
        let mut s = self.shared.lock().unwrap();
        if let Some(v) = s.estimates.get(&key) {
            return Some(*v);
        }
        if !is_paid(data) {
            s.estimates.insert(key, Some(0.));
            return Some(Some(0.));
        }
        if s.pending.insert(key.clone()) {
            let _ = self.tx.send(Req::Estimate(key, data.clone()));
        }
        None
    }
}

pub fn is_paid(data: &Value) -> bool {
    data["providerId"]
        .as_str()
        .is_some_and(|p| p.starts_with("higgsfield"))
}

/// Human time until a unix timestamp: "2h10", "3d".
pub fn until(ts: Option<i64>) -> String {
    let Some(ts) = ts else { return String::new() };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let s = (ts - now).max(0);
    if s >= 86400 {
        format!("{}d{}h", s / 86400, (s % 86400) / 3600)
    } else {
        format!("{}h{:02}", s / 3600, (s % 3600) / 60)
    }
}
