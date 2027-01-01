//! Model list parsing for OpenAI-compatible `/models` responses.

use serde_json::Value;

/// One model from a `/models` list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModelInfo {
    pub id: String,
    pub owned_by: String,
}

impl ModelInfo {
    pub fn new(id: impl Into<String>, owned_by: impl Into<String>) -> Self {
        ModelInfo {
            id: id.into(),
            owned_by: owned_by.into(),
        }
    }
}

/// Normalize a model id for comparison: trim whitespace and drop a leading
/// `models/` (Google lists ids that way).
pub fn normalize_model_id(id: &str) -> &str {
    let id = id.trim();
    id.strip_prefix("models/").unwrap_or(id)
}

/// Parse a model list payload into [`ModelInfo`] entries.
///
/// Accepts:
/// - OpenAI shape: `{"object":"list","data":[{"id":"...","owned_by":"..."}]}`
/// - Google shape: `{"models":[{"name":"models/gemini-...","ownedBy":"..."}]}`
/// - a plain array of strings or objects.
///
/// Entries without an id/name are skipped; repeated ids are kept once, in
/// order.
pub fn parse_models(v: &Value) -> Vec<ModelInfo> {
    let list: &[Value] = if let Some(a) = v.as_array() {
        a
    } else if let Some(a) = v.get("data").and_then(Value::as_array) {
        a
    } else if let Some(a) = v.get("models").and_then(Value::as_array) {
        a
    } else {
        return Vec::new();
    };
    let mut out: Vec<ModelInfo> = Vec::new();
    for item in list {
        let info = match item {
            Value::String(s) => {
                let id = s.trim();
                if id.is_empty() {
                    None
                } else {
                    Some(ModelInfo::new(id, ""))
                }
            }
            Value::Object(_) => {
                let id = item
                    .get("id")
                    .and_then(Value::as_str)
                    .or_else(|| item.get("name").and_then(Value::as_str))
                    .unwrap_or("")
                    .trim();
                if id.is_empty() {
                    None
                } else {
                    let owner = item
                        .get("owned_by")
                        .and_then(Value::as_str)
                        .or_else(|| item.get("ownedBy").and_then(Value::as_str))
                        .unwrap_or("");
                    Some(ModelInfo::new(id, owner))
                }
            }
            _ => None,
        };
        if let Some(info) = info {
            if !out.iter().any(|m| m.id == info.id) {
                out.push(info);
            }
        }
    }
    out
}

/// Ids only, from [`parse_models`]. Keeps the ids as the server wrote them.
pub fn parse_model_ids(v: &Value) -> Vec<String> {
    parse_models(v).into_iter().map(|m| m.id).collect()
}

/// True when `model` is in a `/models` id list. A leading `models/` prefix is
/// ignored on both sides. Empty model names never match.
pub fn model_listed(ids: &[String], model: &str) -> bool {
    let want = normalize_model_id(model);
    !want.is_empty() && ids.iter().any(|id| normalize_model_id(id) == want)
}

/// Pick the model to use from a live list: the chosen model when it is in
/// the list, otherwise `default_model`. When the live list is empty, the
/// chosen model is kept if non-empty, else the default is used.
pub fn pick_available_model(live: &[String], chosen: &str, default_model: &str) -> String {
    let chosen = chosen.trim();
    if live.is_empty() {
        return if chosen.is_empty() {
            default_model.to_string()
        } else {
            chosen.to_string()
        };
    }
    if !chosen.is_empty() && live.iter().any(|m| m.trim() == chosen) {
        chosen.to_string()
    } else {
        default_model.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_openai_data_shape() {
        let v = json!({
            "object": "list",
            "data": [
                {"id": "glimmer_1_5", "object": "model", "owned_by": "meta"},
                {"id": "gemini-3.8-flash", "owned_by": "google"},
                {"id": "glimmer_1_5", "owned_by": "duplicate"}
            ]
        });
        let models = parse_models(&v);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0], ModelInfo::new("glimmer_1_5", "meta"));
        assert_eq!(models[1].id, "gemini-3.8-flash");
        assert_eq!(models[1].owned_by, "google");
        assert_eq!(parse_model_ids(&v), vec!["glimmer_1_5", "gemini-3.8-flash"]);
    }

    #[test]
    fn parses_google_models_shape_and_plain_arrays() {
        let v = json!({
            "models": [
                {"name": "models/gemini-3.8-flash", "displayName": "Gemini", "ownedBy": "google"},
                {"name": "models/gemini-pro", "owned_by": "google"}
            ]
        });
        let models = parse_models(&v);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "models/gemini-3.8-flash");
        assert_eq!(models[0].owned_by, "google");
        assert_eq!(models[1].owned_by, "google");

        let v = json!(["a", {"id": "b"}, {"name": "models/c"}, 5, "", {"id": ""}, {}]);
        assert_eq!(parse_model_ids(&v), vec!["a", "b", "models/c"]);
    }

    #[test]
    fn malformed_payloads_give_an_empty_list() {
        assert!(parse_models(&json!(null)).is_empty());
        assert!(parse_models(&json!({})).is_empty());
        assert!(parse_models(&json!({"data": "nope"})).is_empty());
        assert!(parse_models(&json!(5)).is_empty());
        assert!(parse_models(&json!([])).is_empty());
    }

    #[test]
    fn model_listed_ignores_models_prefix() {
        let ids = vec![
            "glimmer_1_5".to_string(),
            "models/gemini-3.8-flash".to_string(),
            "openai/gpt-oss-120b".to_string(),
        ];
        assert!(model_listed(&ids, "glimmer_1_5"));
        assert!(model_listed(&ids, "gemini-3.8-flash"));
        assert!(model_listed(&ids, "models/gemini-3.8-flash"));
        assert!(model_listed(&ids, "models/glimmer_1_5"));
        assert!(model_listed(&ids, "openai/gpt-oss-120b"));
        assert!(model_listed(&ids, " gemini-3.8-flash "));
        assert!(!model_listed(&ids, "gemini-2.5-flash"));
        assert!(!model_listed(&ids, ""));
        assert!(!model_listed(&ids, "models/"));
        assert!(!model_listed(&[], "glimmer_1_5"));
    }

    #[test]
    fn normalize_model_id_trims_and_strips_prefix() {
        assert_eq!(normalize_model_id(" models/x "), "x");
        assert_eq!(normalize_model_id("models/models/x"), "models/x");
        assert_eq!(normalize_model_id("x"), "x");
        assert_eq!(normalize_model_id("  "), "");
    }

    #[test]
    fn pick_available_model_falls_back_to_default() {
        let live = vec!["Qwen/Qwen3.8-Flash-Next".to_string(), "other".to_string()];
        assert_eq!(pick_available_model(&live, "other", "default"), "other");
        assert_eq!(pick_available_model(&live, "missing", "default"), "default");
        assert_eq!(pick_available_model(&live, "", "default"), "default");
        assert_eq!(pick_available_model(&[], "chosen", "default"), "chosen");
        assert_eq!(pick_available_model(&[], "", "default"), "default");
        assert_eq!(pick_available_model(&[], "  ", "default"), "default");
    }
}
