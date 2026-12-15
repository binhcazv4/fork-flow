#[cfg(test)]
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;
#[cfg(test)]
use std::collections::BTreeSet;

pub fn blank() -> Value {
    json!({"id":format!("native-{}",uuid::Uuid::new_v4()),"revision":0,"name":"Native workflow","nodes":[],"edges":[]})
}
pub fn title(v: &Value) -> &str {
    v["data"]["label"]
        .as_str()
        .or(v["type"].as_str())
        .unwrap_or("Node")
}
#[cfg(test)]
pub fn index(v: &Value, key: &str) -> BTreeMap<String, Value> {
    v[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| Some((x["id"].as_str()?.to_owned(), x.clone())))
        .collect()
}
pub fn rows(v: &Value) -> Vec<Value> {
    v.as_array()
        .or_else(|| v["workflows"].as_array())
        .cloned()
        .unwrap_or_default()
}
pub fn resolved<'a>(root: &'a Value, mut v: &'a Value) -> &'a Value {
    for _ in 0..16 {
        match v["$ref"]
            .as_str()
            .and_then(|s| s.strip_prefix('#'))
            .and_then(|s| root.pointer(s))
        {
            Some(next) => v = next,
            None => break,
        }
    }
    v
}
fn node_schema(schema: &Value) -> &Value {
    resolved(
        schema,
        &resolved(schema, &schema["properties"]["nodes"])["items"],
    )
}
#[cfg(test)]
pub fn kinds(schema: &Value) -> Vec<String> {
    resolved(schema, &node_schema(schema)["properties"]["type"])["enum"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(str::to_owned))
        .collect()
}
pub fn properties(schema: &Value) -> BTreeMap<String, Value> {
    let data = resolved(schema, &node_schema(schema)["properties"]["data"]);
    data["properties"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| (k.clone(), resolved(schema, v).clone()))
        .collect()
}
#[cfg(test)]
pub fn edit_value(s: &Value, text: &str) -> Result<Value> {
    let v = if s["type"] == "string" {
        json!(text)
    } else {
        serde_json::from_str(text).context("Enter a valid JSON value")?
    };
    let valid = match s["type"].as_str() {
        Some("integer") => v.as_i64().is_some() || v.as_u64().is_some(),
        Some("number") => v.is_number(),
        Some("string") => v.is_string(),
        Some("boolean") => v.is_boolean(),
        Some("array") => v.is_array(),
        Some("object") => v.is_object(),
        _ => true,
    };
    if !valid {
        bail!("Wrong field type");
    }
    if let Some(values) = s["enum"].as_array() {
        if !values.contains(&v) {
            bail!("Value outside enum");
        }
    }
    if let Some(n) = v.as_f64() {
        if s["minimum"].as_f64().is_some_and(|x| n < x)
            || s["maximum"].as_f64().is_some_and(|x| n > x)
        {
            bail!("Number outside schema bounds");
        }
    }
    if let Some(t) = v.as_str() {
        let n = t.chars().count() as u64;
        if s["minLength"].as_u64().is_some_and(|x| n < x)
            || s["maxLength"].as_u64().is_some_and(|x| n > x)
        {
            bail!("String length outside schema bounds");
        }
    }
    Ok(v)
}
pub fn short(s: &str, n: usize) -> String {
    let mut c = s.chars();
    let mut t: String = c.by_ref().take(n).collect();
    if c.next().is_some() {
        t.push('…');
    }
    t
}
#[cfg(test)]
pub fn validate_edges(g: &Value, catalog: &Value) -> Result<()> {
    let nodes = index(g, "nodes");
    let mut incoming = BTreeMap::<String, Vec<String>>::new();
    let mut edge_ids = BTreeSet::new();
    for e in g["edges"].as_array().context("Missing edges")? {
        let id = e["id"].as_str().context("Missing edge id")?;
        if !edge_ids.insert(id) {
            bail!("Duplicate edge id");
        }
        let a = e["source"].as_str().context("Missing source")?;
        let b = e["target"].as_str().context("Missing target")?;
        let source = nodes.get(a).context("Missing source node")?["type"]
            .as_str()
            .context("Missing source type")?;
        let target = nodes.get(b).context("Missing target node")?["type"]
            .as_str()
            .context("Missing target type")?;
        let out = catalog[source]["output"]
            .as_str()
            .context("Source has no output")?;
        if !catalog[target]["inputs"]
            .as_array()
            .is_some_and(|v| v.iter().any(|x| x == out))
        {
            bail!("Cannot connect {source} → {target}");
        }
        for k in ["sourceHandle", "targetHandle"] {
            if let Some(h) = e[k].as_str() {
                if h != out {
                    bail!("Wrong socket: {h}; expected {out}");
                }
            }
        }
        incoming.entry(b.into()).or_default().push(a.into());
    }
    fn visit(
        id: &str,
        inc: &BTreeMap<String, Vec<String>>,
        visiting: &mut BTreeSet<String>,
        done: &mut BTreeSet<String>,
    ) -> Result<()> {
        if done.contains(id) {
            return Ok(());
        }
        if !visiting.insert(id.into()) {
            bail!("Graph contains a cycle");
        }
        if let Some(v) = inc.get(id) {
            for a in v {
                visit(a, inc, visiting, done)?;
            }
        }
        visiting.remove(id);
        done.insert(id.into());
        Ok(())
    }
    let mut done = BTreeSet::new();
    for id in nodes.keys() {
        visit(id, &incoming, &mut BTreeSet::new(), &mut done)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn field_types() {
        assert_eq!(
            edit_value(&json!({"type":"integer","minimum":1}), "2").unwrap(),
            json!(2)
        );
        assert!(edit_value(&json!({"type":"integer","minimum":1}), "0").is_err());
        assert_eq!(
            edit_value(&json!({"type":"string"}), "hello").unwrap(),
            json!("hello")
        );
    }
    #[test]
    fn schema_fields() {
        let s = json!({"properties":{"nodes":{"items":{"properties":{"type":{"enum":["prompt"]},"data":{"properties":{"label":{"type":"string"}}}}}}}});
        assert_eq!(kinds(&s), vec!["prompt"]);
        assert!(properties(&s).contains_key("label"));
    }
    #[test]
    fn typed_edges() {
        let c = json!({"prompt":{"output":"text","inputs":["text"]},"generate":{"output":"image","inputs":["text"]}});
        let mut g = json!({"nodes":[{"id":"a","type":"prompt"},{"id":"b","type":"generate"}],"edges":[{"id":"1","source":"a","target":"b","sourceHandle":"text"}]});
        assert!(validate_edges(&g, &c).is_ok());
        g["edges"][0]["sourceHandle"] = json!("image");
        assert!(validate_edges(&g, &c).is_err());
    }
}
