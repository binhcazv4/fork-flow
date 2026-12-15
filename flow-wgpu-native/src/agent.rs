use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

pub const AGENTS: [&str; 1] = ["claude"];
pub struct Job {
    pub events: Receiver<Value>,
    stop: Arc<AtomicBool>,
}
impl Job {
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
    }
}
pub fn start(
    agent: &str,
    session: Option<&str>,
    prompt: &str,
    cwd: &str,
    workflow: &str,
    project: &str,
    origin: &str,
) -> Result<Job> {
    let exe = std::env::current_exe()?;
    let script = exe
        .ancestors()
        .skip(1)
        .take(4)
        .map(|p| p.join("tools/agent-bridge.mjs"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/agent-bridge.mjs")
        });
    let mut child = Command::new("node")
        .arg(script)
        .current_dir(cwd)
        .env("FG_WF", workflow)
        .env("FG_PROJECT", project)
        .env("FLOW_ORIGIN", origin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .context("Cannot start local agent bridge")?;
    let pid = child.id() as i32;
    let request = json!({"agent":agent,"session":session,"prompt":prompt,"cwd":cwd}).to_string();
    let (tx, rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let cancel = stop.clone();
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let writer = thread::spawn(move || {
        let _ = stdin.write_all(request.as_bytes());
    });
    let a = tx.clone();
    let out = thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(|line| line.ok()) {
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                if a.send(v).is_err() {
                    break;
                }
            }
        }
    });
    let a = tx.clone();
    let err = thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(|line| line.ok()) {
            if a.send(json!({"type":"stderr","text":line})).is_err() {
                break;
            }
        }
    });
    thread::spawn(move || {
        let mut killed_at = None;
        let status = loop {
            // Check child first; never signal an already reaped process group.
            match child.try_wait() {
                Ok(Some(s)) => break Some(s),
                Err(_) => break None,
                Ok(None) => {}
            }
            if cancel.load(Ordering::Relaxed) {
                if killed_at.is_none() {
                    unsafe {
                        libc::kill(-pid, libc::SIGTERM);
                    };
                    killed_at = Some(Instant::now());
                } else if killed_at.is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
                    unsafe {
                        libc::kill(-pid, libc::SIGKILL);
                    };
                }
            }
            thread::sleep(Duration::from_millis(80));
        };
        // Child descendants normally close pipes; do not block UI on them.
        let _ = writer.join();
        let _ = out.join();
        let _ = err.join();
        let _=tx.send(json!({"type":"done","ok":status.is_some_and(|s|s.success())&&!cancel.load(Ordering::Relaxed),"cancelled":cancel.load(Ordering::Relaxed)}));
    });
    Ok(Job { events: rx, stop })
}
