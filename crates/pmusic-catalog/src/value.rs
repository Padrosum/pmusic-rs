//! GenLang değer nesnelerinden bilinen alanları okuma yardımcıları.

use serde_json::{Map, Value};

pub(crate) fn object_value(value: &Value) -> Option<&Map<String, Value>> {
    value.as_object()
}

pub(crate) fn string_field<'a>(object: Option<&'a Map<String, Value>>, keys: &[&str]) -> &'a str {
    let Some(object) = object else {
        return "";
    };
    keys.iter()
        .find_map(|key| object.get(*key).and_then(Value::as_str))
        .filter(|value| !value.is_empty())
        .unwrap_or("")
}

pub(crate) fn ref_name(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_object)
        .and_then(|object| object.get("$ref"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

pub(crate) fn entity_title(object: Option<&Map<String, Value>>, fallback: &str) -> String {
    let title = string_field(object, &["baslik", "isim", "title", "name"]);
    if title.is_empty() {
        fallback.to_string()
    } else {
        title.to_string()
    }
}

pub(crate) fn entity_path(object: Option<&Map<String, Value>>) -> &str {
    string_field(object, &["yol", "path"])
}

pub(crate) fn entity_artist(object: Option<&Map<String, Value>>) -> String {
    string_field(object, &["sanatci", "artist"]).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_turkish_and_english_aliases() {
        let object = json!({
            "title": "Song",
            "artist": "Artist",
            "path": "a.mp3",
            "album": {"$ref": " album_1 "}
        });
        let object = object_value(&object);
        assert_eq!(entity_title(object, "fallback"), "Song");
        assert_eq!(entity_artist(object), "Artist");
        assert_eq!(entity_path(object), "a.mp3");
        assert_eq!(ref_name(object.and_then(|o| o.get("album"))), "album_1");
    }
}
