use anyhow::{bail, Context, Result};
use reqwest::blocking::Client;
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Clone)]
pub struct Api {
    base: String,
    client: Client,
}
impl Api {
    pub fn new(base: &str) -> Result<Self> {
        let url = reqwest::Url::parse(base)?;
        if url.scheme() != "http"
            || !matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || url.path() != "/"
        {
            bail!("Use a loopback HTTP Flow origin");
        }
        Ok(Self {
            base: base.trim_end_matches('/').into(),
            client: Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(25))
                .build()?,
        })
    }
    pub fn origin(&self) -> &str {
        &self.base
    }
    pub fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value> {
        let mut r = self.client.request(method, format!("{}{path}", self.base));
        if let Some(v) = body {
            r = r.json(&v);
        }
        let r = r
            .send()
            .context("Cannot reach Flow; start its local server")?;
        let status = r.status();
        let text = r.text()?;
        if !status.is_success() {
            bail!("HTTP {status}: {text}");
        }
        serde_json::from_str(&text).context("Flow returned non-JSON")
    }
    pub fn get(&self, path: &str) -> Result<Value> {
        self.request(reqwest::Method::GET, path, None)
    }
    pub fn load(&self, id: &str) -> Result<Value> {
        self.get(&format!("/api/workflows/{}", safe_id(id)?))
    }
    pub fn newer(&self, id: &str, revision: Option<u64>) -> Result<Option<Value>> {
        let Some(rev) = revision else {
            return self.load(id).map(Some);
        };
        let r = self
            .client
            .get(format!(
                "{}/api/workflows/{}?since={rev}",
                self.base,
                safe_id(id)?
            ))
            .send()?
            .error_for_status()?;
        if r.status() == reqwest::StatusCode::NO_CONTENT {
            return Ok(None);
        }
        Ok(Some(r.json()?))
    }
    pub fn list(&self) -> Result<Value> {
        self.get("/api/workflows?summary=1")
    }
    pub fn schema(&self) -> Result<Value> {
        self.get("/api/schema/workflow")
    }
    pub fn save(&self, graph: Value, exists: bool) -> Result<Value> {
        anyhow::ensure!(
            graph["nodes"].as_array().is_some_and(|ns| ns.len() <= 1000),
            "Maximum 1000 nodes"
        );
        let id = safe_id(graph["id"].as_str().context("Missing workflow id")?)?;
        if exists {
            self.request(
                reqwest::Method::PUT,
                &format!("/api/workflows/{id}"),
                Some(graph),
            )
        } else {
            self.request(
                reqwest::Method::POST,
                "/api/workflows?singleVideo=1",
                Some(graph),
            )
        }
    }
    pub fn upload(&self, path: &str, project: Option<&str>) -> Result<Value> {
        let file = std::path::Path::new(path);
        let meta = std::fs::metadata(file)?;
        let video = is_video_path(path);
        let max = if video {
            1024 * 1024 * 1024
        } else {
            32 * 1024 * 1024
        };
        if !meta.is_file() || meta.len() > max {
            bail!("Choose a regular image (≤ 32 MB) or video file");
        }
        let part = reqwest::blocking::multipart::Part::file(file)?;
        let field = if video { "videos" } else { "images" };
        let mut form = reqwest::blocking::multipart::Form::new().part(field, part);
        if let Some(project) = project {
            form = form.text("projectId", project.to_owned());
        }
        let endpoint = if video {
            "/api/uploads/video"
        } else {
            "/api/uploads"
        };
        let resp = self
            .client
            .post(format!("{}{}", self.base, endpoint))
            .multipart(form)
            .send()?;
        let status = resp.status();
        let text = resp.text()?;
        if !status.is_success() {
            bail!("HTTP {status}: {text}");
        }
        Ok(serde_json::from_str(&text)?)
    }
    pub fn plan(&self, graph: Value, options: Value) -> Result<Value> {
        self.request(
            reqwest::Method::POST,
            "/api/plan",
            Some(json!({"workflow":graph,"options":options})),
        )
    }
    pub fn run(&self, graph: Value, options: Value, request_id: String) -> Result<Value> {
        let target = options["nodeId"]
            .as_str()
            .or_else(|| options["promptSet"]["nodeId"].as_str());
        anyhow::ensure!(
            target.is_some_and(|id| !id.is_empty()
                && graph["nodes"]
                    .as_array()
                    .is_some_and(|ns| ns.iter().any(|n| n["id"] == id))),
            "Select one node"
        );
        self.request(
            reqwest::Method::POST,
            "/api/runs",
            Some(
                json!({"workflowId":graph["id"],"expectedRevision":graph["revision"],"options":options,"requestId":request_id,"concurrency":4}),
            ),
        )
    }
    pub fn run_action(&self, id: &str, action: &str, project: Option<&str>) -> Result<Value> {
        if !matches!(action, "pause" | "resume" | "retry" | "cancel") {
            bail!("Invalid run action");
        }
        self.request(
            reqwest::Method::POST,
            &format!("/api/runs/{}/{}", safe_id(id)?, action),
            Some(json!({"projectId":project})),
        )
    }
    pub fn remaining(&self, id: &str) -> Result<Value> {
        self.get(&format!("/api/runs/{}/remaining", safe_id(id)?))
    }
    pub fn organize(&self, id: &str, body: Value) -> Result<Value> {
        self.request(
            reqwest::Method::POST,
            &format!("/api/workflows/{}/organize", safe_id(id)?),
            Some(body),
        )
    }
}
fn safe_id(id: &str) -> Result<&str> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        bail!("Invalid Flow identifier");
    }
    Ok(id)
}

pub fn is_video_path(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    [".mp4", ".mov", ".webm", ".mkv", ".m4v"]
        .iter()
        .any(|e| p.ends_with(e))
}
