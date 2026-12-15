use super::*;
// Missing keys are distinct from explicit JSON nulls. Arrays other than the
// graph's node/edge lists are atomic (e.g. ordered reference images).
fn field(
    b: Option<&Value>,
    l: Option<&Value>,
    r: Option<&Value>,
    clash: &mut bool,
) -> Option<Value> {
    if l == b || r == l {
        return r.cloned();
    }
    if r == b {
        return l.cloned();
    }
    if let (Some(Value::Object(b)), Some(Value::Object(l)), Some(Value::Object(r))) = (b, l, r) {
        let mut out = r.clone();
        for k in b.keys().chain(l.keys()).collect::<HashSet<_>>() {
            match field(b.get(k), l.get(k), r.get(k), clash) {
                Some(v) => {
                    out.insert(k.clone(), v);
                }
                None => {
                    out.remove(k);
                }
            }
        }
        return Some(Value::Object(out));
    }
    *clash = true;
    l.cloned()
}
fn index(v: &Value) -> HashMap<&str, &Value> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| Some((n["id"].as_str()?, n)))
        .collect()
}
pub fn merge(b: &Value, l: &Value, r: &Value) -> (Value, bool) {
    let mut clash = false;
    let mut out = r.clone();
    for key in ["name", "viewport"] {
        if l[key] != b[key] {
            out[key] = l[key].clone();
        }
    }
    for k in ["nodes", "edges"] {
        let (bm, lm, rm) = (index(&b[k]), index(&l[k]), index(&r[k]));
        let mut rows = Vec::new();
        for n in r[k].as_array().into_iter().flatten().chain(
            l[k].as_array()
                .into_iter()
                .flatten()
                .filter(|v| !rm.contains_key(v["id"].as_str().unwrap_or(""))),
        ) {
            let Some(id) = n["id"].as_str() else {
                clash = true;
                continue;
            };
            let mut base = bm.get(id).copied().cloned();
            if let (Some(v), Some(local), Some(remote)) = (&mut base, lm.get(id), rm.get(id)) {
                if k == "nodes" {
                    if local["position"] != v["position"] {
                        v["position"] = remote["position"].clone();
                    }
                    if local["data"]["picked"] != v["data"]["picked"]
                        && remote["data"].is_object()
                        && v["data"].is_object()
                    {
                        v["data"]["picked"] = remote["data"]["picked"].clone();
                    }
                }
            }
            if let Some(x) = field(
                base.as_ref(),
                lm.get(id).copied(),
                rm.get(id).copied(),
                &mut clash,
            ) {
                rows.push(x)
            }
        }
        out[k] = Value::Array(rows);
    }
    let ids = index(&out["nodes"]);
    if ids.len() > 1000
        || out["edges"].as_array().unwrap().iter().any(|e| {
            ["source", "target"]
                .iter()
                .any(|k| !ids.contains_key(e[*k].as_str().unwrap_or("")))
        })
    {
        clash = true
    }
    (out, clash)
}
impl App {
    pub(super) fn remote(&mut self, v: Value) {
        if v["id"] != self.graph["id"]
            || v["revision"] == self.graph["revision"]
            || matches!((v["revision"].as_u64(),self.graph["revision"].as_u64()),(Some(a),Some(b)) if a<b)
        {
            return;
        }
        if self.busy || self.gesture.is_some() || self.conflict.is_some() {
            self.pending_remote = Some(v);
            return;
        }
        self.plan = None;
        self.run_confirm = false;
        if self.dirty {
            let (g, c) = merge(&self.base, &self.graph, &v);
            if c {
                self.conflict = Some(v);
                return;
            }
            self.graph = g;
            self.dirty_since = Some(Instant::now());
        } else {
            self.graph = v.clone();
        }
        self.history.clear();
        self.redo.clear();
        self.base = v;
        self.rebuild();
        self.status = "Đã đồng bộ từ Flow".into();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent() {
        let b = json!({"nodes":[{"id":"a","position":{"x":0},"data":{"text":"b"}}],"edges":[]});
        let mut l = b.clone();
        let mut r = b.clone();
        l["nodes"][0]["data"]["text"] = json!("edited");
        r["nodes"][0]["position"]["x"] = json!(4);
        let (m, c) = merge(&b, &l, &r);
        assert!(!c);
        assert_eq!(m["nodes"][0]["data"]["text"], "edited");
        assert_eq!(m["nodes"][0]["position"]["x"], 4);
        r["nodes"][0]["data"]["text"] = json!("other");
        assert!(merge(&b, &l, &r).1)
    }
    #[test]
    fn thousand() {
        let b = graph::benchmark(1000);
        let (m, c) = merge(&b, &b, &b);
        assert!(!c);
        assert_eq!(m["nodes"].as_array().unwrap().len(), 1000);
    }
    #[test]
    fn shader() {
        let m = naga::front::wgsl::parse_str(include_str!("scene.wgsl")).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&m)
        .unwrap();
    }
}
