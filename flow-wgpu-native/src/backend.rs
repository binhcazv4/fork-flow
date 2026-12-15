use crate::api::Api;
use eframe::egui::Context;
use serde_json::Value;
use std::{
    io::{BufRead, BufReader},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
pub enum Cmd {
    List,
    Load(String),
    Layout(String, Value),
    Save(Value, bool),
    Plan(Value, Value),
    Run(Value, Value),
    Upload(String, String, Option<String>),
    RunHistory,
    Remaining(String),
    RunAction(String, String, Option<String>),
    Refresh,
}
pub enum Event {
    List(Value),
    Graph(Value),
    Layout(Value),
    Saved(Value),
    Plan(Value),
    Run(Value),
    Results(String, Value),
    Schema(Value),
    Providers(Value),
    RunHistory(Value),
    Remaining(Value),
    ActionDone,
    Error(String),
    Remote(Value),
    Uploaded(String, Value),
}
pub struct Backend {
    pub tx: Sender<Cmd>,
    pub rx: Receiver<Event>,
}
impl Backend {
    pub fn offline() -> Self {
        let (tx, _) = mpsc::channel();
        let (_, rx) = mpsc::channel();
        Self { tx, rx }
    }
    pub fn new(api: Api, ctx: Context) -> Self {
        let (tx, commands) = mpsc::channel();
        let (events, rx) = mpsc::channel();
        let invalidated = Arc::new(AtomicBool::new(false));
        let event_flag = invalidated.clone();
        let origin = api.origin().to_owned();
        thread::spawn(move || {
            let client = reqwest::blocking::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(50))
                .build();
            let Ok(client) = client else { return };
            loop {
                if let Ok(resp) = client.get(format!("{origin}/api/events")).send() {
                    if resp.status().is_success() {
                        for line in BufReader::new(resp).lines().map_while(Result::ok) {
                            if let Some(data) = line.strip_prefix("data: ") {
                                if let Ok(v) = serde_json::from_str::<Value>(data) {
                                    if matches!(
                                        v["type"].as_str(),
                                        Some(
                                            "job"
                                                | "run"
                                                | "progress"
                                                | "workflow"
                                                | "workflow.updated"
                                        )
                                    ) {
                                        event_flag.store(true, Ordering::Relaxed);
                                    }
                                }
                            }
                        }
                    }
                }
                thread::sleep(Duration::from_secs(2));
            }
        });
        thread::spawn(move || {
            let send = |e| {
                let _ = events.send(e);
                ctx.request_repaint();
            };
            let mut id = String::new();
            let mut previous = Value::Null;
            let mut results = Value::Null;
            let mut last = Instant::now();
            let mut list = Value::Null;
            let mut last_list = Instant::now();
            if let Ok(s) = api.schema() {
                send(Event::Schema(s));
            } else {
                send(Event::Error(
                    "Flow backend not reachable; start npm run serve".into(),
                ));
            }
            if let Ok(v) = api.get("/api/providers") {
                send(Event::Providers(v));
            }
            loop {
                let mut refresh = false;
                match commands.recv_timeout(Duration::from_millis(200)) {
                    Ok(cmd) => {
                        let r = match cmd {
                            Cmd::List => api.list().map(|v| {
                                list = v.clone();
                                Event::List(v)
                            }),
                            Cmd::Load(x) => api.load(&x).map(|v| {
                                id = x;
                                previous = v.clone();
                                results = Value::Null;
                                refresh = true;
                                Event::Graph(v)
                            }),
                            Cmd::Save(g, exists) => api.save(g, exists).map(|v| {
                                id = v["id"].as_str().unwrap_or("").into();
                                previous = v.clone();
                                refresh = true;
                                Event::Saved(v)
                            }),
                            Cmd::Layout(id, body) => api.organize(&id, body).map(Event::Layout),
                            Cmd::Plan(g, o) => api.plan(g, o).map(Event::Plan),
                            Cmd::Run(g, o) => api
                                .run(g, o, uuid::Uuid::new_v4().to_string())
                                .map(Event::Run),
                            Cmd::Upload(node, path, project) => api
                                .upload(&path, project.as_deref())
                                .map(|v| Event::Uploaded(node, v)),
                            Cmd::Remaining(id) => api.remaining(&id).map(Event::Remaining),
                            Cmd::RunHistory => api.get("/api/runs").map(Event::RunHistory),
                            Cmd::RunAction(id, action, project) => {
                                api.run_action(&id, &action, project.as_deref()).map(|_| {
                                    refresh = true;
                                    Event::ActionDone
                                })
                            }
                            Cmd::Refresh => {
                                refresh = true;
                                Ok(Event::Results(String::new(), Value::Null))
                            }
                        };
                        match r {
                            Ok(Event::Results(x, _)) if x.is_empty() => {}
                            Ok(e) => send(e),
                            Err(e) => send(Event::Error(e.to_string())),
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                if last_list.elapsed() > Duration::from_secs(5) {
                    last_list = Instant::now();
                    if let Ok(v) = api.list() {
                        if v != list {
                            list = v.clone();
                            send(Event::List(v));
                        }
                    }
                }
                let event_due = last.elapsed() > Duration::from_millis(180)
                    && invalidated.swap(false, Ordering::Relaxed);
                if !id.is_empty()
                    && (refresh || event_due || last.elapsed() > Duration::from_secs(2))
                {
                    last = Instant::now();
                    if let Ok(Some(v)) = api.newer(&id, previous["revision"].as_u64()) {
                        if v != previous {
                            previous = v.clone();
                            send(Event::Remote(v));
                        }
                    }
                    if let Ok(v) = api.get(&format!("/api/workflows/{id}/results")) {
                        if v != results {
                            results = v.clone();
                            send(Event::Results(id.clone(), v));
                        }
                    }
                }
            }
        });
        Self { tx, rx }
    }
}
