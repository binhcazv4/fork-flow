//! Native editors for structured upstream node data. Drafts are applied atomically.
use eframe::egui::{self, Ui};
use serde_json::{json, Value};
pub struct Draft {
    pub workflow: String,
    pub node: String,
    pub ty: String,
    pub original: Value,
    pub data: Value,
    pub scene: Option<usize>,
}
impl Draft {
    pub fn new(workflow: String, n: &crate::graph::Node, scene: Option<usize>) -> Self {
        Self {
            workflow,
            node: n.id.clone(),
            ty: n.ty.clone(),
            original: n.data.clone(),
            data: n.data.clone(),
            scene,
        }
    }
}
fn text(ui: &mut Ui, v: &mut Value, key: &str, label: &str, multi: bool) {
    let mut s = v[key].as_str().unwrap_or("").to_owned();
    ui.label(label);
    let r = if multi {
        ui.add(
            egui::TextEdit::multiline(&mut s)
                .desired_rows(5)
                .desired_width(f32::INFINITY),
        )
    } else {
        ui.text_edit_singleline(&mut s)
    };
    if r.changed() {
        v[key] = json!(s);
    }
}
fn enum_field(ui: &mut Ui, v: &mut Value, key: &str, label: &str, values: &[&str]) {
    let mut s = v[key].as_str().unwrap_or("").to_owned();
    let before = s.clone();
    ui.label(label);
    egui::ComboBox::from_id_salt(key)
        .selected_text(if s.is_empty() { "Default" } else { &s })
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut s, String::new(), "Default");
            for val in values {
                ui.selectable_value(&mut s, (*val).to_owned(), *val);
            }
        });
    if s != before {
        if s.is_empty() {
            if let Some(obj) = v.as_object_mut() {
                obj.remove(key);
            }
        } else {
            v[key] = json!(s);
        }
    }
}
fn number(ui: &mut Ui, v: &mut Value, key: &str, label: &str, default: i64, min: i64, max: i64) {
    let mut n = v[key].as_i64().unwrap_or(default);
    ui.horizontal(|ui| {
        ui.label(label);
        if ui
            .add(egui::DragValue::new(&mut n).range(min..=max))
            .changed()
        {
            v[key] = json!(n);
        }
    });
}
fn provider(ui: &mut Ui, v: &mut Value, providers: &Value, kind: &str) {
    let current = v["providerId"].as_str().unwrap_or("").to_owned();
    let mut chosen = current.clone();
    ui.label("Provider");
    egui::ComboBox::from_id_salt("provider")
        .selected_text(if current.is_empty() {
            "Default"
        } else {
            &current
        })
        .show_ui(ui, |ui| {
            for p in providers.as_array().into_iter().flatten() {
                let matches = p["capabilities"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|x| x == kind))
                    || p["modelDetails"].as_array().is_some_and(|a| {
                        a.iter().any(|m| {
                            m["capabilities"]
                                .as_array()
                                .is_some_and(|c| c.iter().any(|x| x == kind))
                        })
                    });
                if matches {
                    if let Some(id) = p["id"].as_str() {
                        ui.selectable_value(
                            &mut chosen,
                            id.to_owned(),
                            p["name"].as_str().unwrap_or(id),
                        );
                    }
                }
            }
        });
    if chosen != current {
        v["providerId"] = json!(chosen);
        if let Some(o) = v.as_object_mut() {
            o.remove("model");
        }
    }
    let p = providers
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["id"] == v["providerId"]);
    if let Some(p) = p {
        let models: Vec<&str> = if let Some(details) = p["modelDetails"].as_array() {
            details
                .iter()
                .filter(|m| {
                    m["capabilities"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|x| x == kind))
                })
                .filter_map(|m| m["id"].as_str())
                .collect()
        } else {
            p["models"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect()
        };
        if !models.is_empty() {
            enum_field(ui, v, "model", "Model", &models);
        } else {
            text(ui, v, "model", "Model", false);
        }
    } else {
        text(ui, v, "providerId", "Provider ID", false);
        text(ui, v, "model", "Model", false);
    }
}
const RATIOS: &[&str] = &[
    "1:1", "2:1", "3:2", "2:3", "16:9", "9:16", "4:3", "3:4", "1:2", "19.5:9", "9:19.5", "20:9",
    "9:20", "21:9", "5:2", "auto",
];
fn generation(ui: &mut Ui, v: &mut Value, providers: &Value, kind: &str) {
    provider(ui, v, providers, kind);
    if kind == "text" {
        return;
    }
    number(ui, v, "count", "Copies", 1, 1, 500);
    enum_field(ui, v, "ratio", "Aspect ratio", RATIOS);
    enum_field(
        ui,
        v,
        "quality",
        "Quality",
        &["auto", "high", "medium", "low"],
    );
    if kind == "video" {
        let mut options = v["video"]
            .as_object()
            .map(|o| Value::Object(o.clone()))
            .unwrap_or(json!({}));
        let old = options.clone();
        enum_field(
            ui,
            &mut options,
            "resolution",
            "Video resolution",
            &["360p", "480p", "720p", "1080p", "4k"],
        );
        number(
            ui,
            &mut options,
            "durationSeconds",
            "Duration (seconds)",
            5,
            1,
            30,
        );
        enum_field(
            ui,
            &mut options,
            "mode",
            "Mode",
            &["text", "image", "reference"],
        );
        if options != old {
            v["video"] = options;
        }
    } else {
        let mut options = v["image"]
            .as_object()
            .map(|o| Value::Object(o.clone()))
            .unwrap_or(json!({}));
        let old = options.clone();
        enum_field(
            ui,
            &mut options,
            "resolution",
            "Image resolution",
            &["1k", "1.5k", "2k"],
        );
        enum_field(
            ui,
            &mut options,
            "outputFormat",
            "Format",
            &["png", "jpeg", "webp", "gif", "svg"],
        );
        enum_field(
            ui,
            &mut options,
            "background",
            "Background",
            &["auto", "opaque", "transparent"],
        );
        if options["outputFormat"] == "gif" {
            number(ui, &mut options, "frameCount", "Frames", 4, 2, 16);
            number(
                ui,
                &mut options,
                "frameDurationMs",
                "Frame duration (ms)",
                200,
                20,
                2000,
            );
        } else if let Some(o) = options.as_object_mut() {
            o.remove("frameCount");
            o.remove("frameDurationMs");
        }
        if options != old {
            v["image"] = options;
        }
    }
}
pub fn show(ui: &mut Ui, d: &mut Draft, providers: &Value) {
    text(ui, &mut d.data, "label", "Name", false);
    match d.ty.as_str() {
        "prompt" | "template" | "variations" => {
            let key = if d.ty == "variations" {
                "lines"
            } else {
                "text"
            };
            text(
                ui,
                &mut d.data,
                key,
                if d.ty == "template" {
                    "Template ({{field}})"
                } else {
                    "Prompt"
                },
                true,
            );
        }
        "prompt-generate" => {
            generation(ui, &mut d.data, providers, "text");
            text(ui, &mut d.data, "text", "Instructions", true);
        }
        "generate" | "video-generate" => {
            text(
                ui,
                &mut d.data,
                "text",
                "Prompt (nối sau prompt đầu vào)",
                true,
            );
            let kind = if d.ty == "generate" { "image" } else { "video" };
            if !d.data["modes"].is_array() {
                generation(ui, &mut d.data, providers, kind);
                if ui.button("Add generation mode").clicked() {
                    let mut first = json!({"id":"default","label":"Default","providerId":if kind=="image"{"codex"}else{"gemini-video"}});
                    for k in [
                        "providerId",
                        "model",
                        "count",
                        "seed",
                        "ratio",
                        "quality",
                        "image",
                        "video",
                    ] {
                        if let Some(v) = d.data.get(k) {
                            first[k] = v.clone();
                        }
                    }
                    d.data["modes"] = json!([first]);
                }
            } else {
                let modes = d.data["modes"].as_array_mut().unwrap();
                let mut remove = None;
                let can_remove = modes.len() > 1;
                for (i, mode) in modes.iter_mut().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.group(|ui| {
                            text(ui, mode, "label", "Mode name", false);
                            generation(ui, mode, providers, kind);
                            if can_remove && ui.button("Remove mode").clicked() {
                                remove = Some(i);
                            }
                        });
                    });
                }
                if let Some(i) = remove {
                    modes.remove(i);
                }
                if modes.len() < 12 && ui.button("Add generation mode").clicked() {
                    let first = modes.first().cloned().unwrap_or(
                        json!({"providerId":if kind=="image"{"codex"}else{"gemini-video"}}),
                    );
                    let mut next = first;
                    next["id"] = json!(uuid::Uuid::new_v4().to_string());
                    next["label"] = json!("New mode");
                    modes.push(next);
                }
            }
        }
        "prompt-set" => {
            if !d.data["prompts"].is_array() {
                d.data["prompts"] = json!([]);
            }
            let rows = d.data["prompts"].as_array_mut().unwrap();
            let mut remove = None;
            let mut swap = None;
            let len = rows.len();
            for (i, row) in rows.iter_mut().enumerate() {
                let title = format!(
                    "{:02} · {}",
                    i + 1,
                    row["label"].as_str().unwrap_or("Scene")
                );
                egui::CollapsingHeader::new(title)
                    .id_salt(("scene", i))
                    .default_open(d.scene == Some(i))
                    .show(ui, |ui| {
                        text(ui, row, "label", "Scene name", false);
                        text(ui, row, "scene", "Scene", true);
                        text(ui, row, "concept", "Concept", true);
                        let mut enabled = row["enabled"] != false;
                        if ui.checkbox(&mut enabled, "Enabled").changed() {
                            row["enabled"] = json!(enabled);
                        }
                        number(ui, row, "count", "Copies", 1, 1, 500);
                        enum_field(ui, row, "ratio", "Aspect ratio", RATIOS);
                        ui.horizontal(|ui| {
                            if i > 0 && ui.button("↑").clicked() {
                                swap = Some((i, i - 1));
                            }
                            if i + 1 < len && ui.button("↓").clicked() {
                                swap = Some((i, i + 1));
                            }
                            if ui.button("Remove scene").clicked() {
                                remove = Some(i);
                            }
                        });
                    });
            }
            if let Some(i) = remove {
                rows.remove(i);
            } else if let Some((a, b)) = swap {
                rows.swap(a, b);
            }
            if rows.len() < 500 && ui.button("+ Add scene").clicked() {
                rows.push(json!({"id":uuid::Uuid::new_v4().to_string(),"label":format!("Scene {}",rows.len()+1),"scene":"","enabled":true}));
            }
        }
        "filter" => {
            text(ui, &mut d.data, "filterField", "Keep records where", false);
            let mut values = d.data["filterValues"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            ui.label("is one of (comma separated)");
            if ui.text_edit_singleline(&mut values).changed() {
                d.data["filterValues"] = json!(values
                    .split(',')
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .collect::<Vec<_>>());
            }
        }
        "dataset" => {
            if !d.data["records"].is_array() {
                d.data["records"] = json!([]);
            }
            let rows = d.data["records"].as_array_mut().unwrap();
            let mut remove = None;
            for (i, row) in rows.iter_mut().enumerate() {
                let title = row["fields"]["title"]
                    .as_str()
                    .or(row["fields"]["author"].as_str())
                    .or(row["id"].as_str())
                    .unwrap_or("Record")
                    .to_owned();
                egui::CollapsingHeader::new(title)
                    .id_salt(("record", i))
                    .show(ui, |ui| {
                        if let Some(fields) = row["fields"].as_object_mut() {
                            for (k, v) in fields.iter_mut() {
                                let mut s = v.as_str().unwrap_or("").to_owned();
                                ui.label(k);
                                if ui.text_edit_multiline(&mut s).changed() {
                                    *v = json!(s);
                                }
                            }
                        }
                        if ui.button("Remove record").clicked() {
                            remove = Some(i);
                        }
                    });
            }
            if let Some(i) = remove {
                rows.remove(i);
            }
            if rows.len() < 500 && ui.button("+ Add record").clicked() {
                rows.push(
                    json!({"id":uuid::Uuid::new_v4().to_string(),"fields":{"title":"","scene":""}}),
                );
            }
        }
        "section" => {
            text(ui, &mut d.data, "subtitle", "Description", true);
            number(ui, &mut d.data, "width", "Width", 1200, 200, 100000);
            number(ui, &mut d.data, "height", "Height", 650, 100, 100000);
            enum_field(
                ui,
                &mut d.data,
                "tone",
                "Tone",
                &["neutral", "quote", "cover"],
            );
        }
        _ => {
            ui.label("Media and advanced options are available in Properties.");
        }
    }
}
