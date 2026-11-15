//! GenLang `convert --json` belge modeli ve belge içi sorgular.

use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashMap;

/// GenLang değişim JSON'unun üst düzey nesnesi.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Document {
    #[serde(deserialize_with = "null_default")]
    pub types: Vec<Type>,
    #[serde(deserialize_with = "null_default")]
    pub sets: Vec<Set>,
    #[serde(deserialize_with = "null_default")]
    pub entities: Vec<Entity>,
    #[serde(deserialize_with = "null_default")]
    pub memberships: Vec<Membership>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Type {
    pub kind: String,
    pub name: String,
    pub parent: Option<String>,
    pub properties: serde_json::Value,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Set {
    pub name: String,
    pub properties: serde_json::Value,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entity {
    pub name: String,
    #[serde(rename = "type")]
    pub entity_type: Option<String>,
    pub value: serde_json::Value,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Membership {
    pub entity: String,
    pub set: String,
}

#[derive(Debug, thiserror::Error)]
#[error("GenLang JSON çözümlenemedi: {0}")]
pub struct DocumentError(#[from] pub serde_json::Error);

/// Go'daki `ParseJSON`: eksik veya `null` listeler boş listeye normalize edilir.
pub fn parse_json(data: &[u8]) -> Result<Document, DocumentError> {
    Ok(serde_json::from_slice(data)?)
}

fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

impl Document {
    pub(crate) fn entity_map(&self) -> HashMap<&str, &Entity> {
        self.entities
            .iter()
            .map(|entity| (entity.name.as_str(), entity))
            .collect()
    }

    fn parent_of(&self) -> HashMap<&str, &str> {
        self.types
            .iter()
            .filter_map(|kind| {
                kind.parent
                    .as_deref()
                    .filter(|parent| !parent.is_empty())
                    .map(|parent| (kind.name.as_str(), parent))
            })
            .collect()
    }

    fn children_of(&self) -> HashMap<&str, Vec<&str>> {
        let mut out: HashMap<&str, Vec<&str>> = HashMap::new();
        for kind in &self.types {
            if let Some(parent) = kind.parent.as_deref().filter(|p| !p.is_empty()) {
                out.entry(parent).or_default().push(&kind.name);
            }
        }
        out
    }

    pub fn find_type(&self, name: &str) -> Option<&Type> {
        self.types
            .iter()
            .find(|kind| kind.name.eq_ignore_ascii_case(name))
    }

    pub fn find_set(&self, name: &str) -> Option<&Set> {
        self.sets
            .iter()
            .find(|set| set.name.eq_ignore_ascii_case(name))
    }

    /// Üst türleri, kendisi hariç ve en yakın üstten başlayarak döndürür.
    pub fn ancestors(&self, name: &str) -> Vec<String> {
        let Some(kind) = self.find_type(name) else {
            return Vec::new();
        };
        let parent_of = self.parent_of();
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::from([kind.name.as_str()]);
        let mut current = kind.name.as_str();
        while let Some(parent) = parent_of.get(current).copied() {
            if parent.is_empty() || !seen.insert(parent) {
                break;
            }
            out.push(parent.to_string());
            current = parent;
        }
        out
    }

    /// Alt türleri, bildirim sırasını koruyan BFS ile ve kendisi hariç döndürür.
    pub fn descendants(&self, name: &str) -> Vec<String> {
        let Some(kind) = self.find_type(name) else {
            return Vec::new();
        };
        let children = self.children_of();
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::from([kind.name.as_str()]);
        let mut queue = std::collections::VecDeque::from([kind.name.as_str()]);
        while let Some(current) = queue.pop_front() {
            for child in children.get(current).into_iter().flatten().copied() {
                if seen.insert(child) {
                    out.push(child.to_string());
                    queue.push_back(child);
                }
            }
        }
        out
    }

    /// Varlığın kendi türü ve ardından bütün üst türleri.
    pub fn types_of(&self, entity_name: &str) -> Vec<String> {
        let Some(entity_type) = self
            .entity_map()
            .get(entity_name)
            .and_then(|entity| entity.entity_type.as_deref())
            .filter(|name| !name.is_empty())
        else {
            return Vec::new();
        };
        let mut out = vec![entity_type.to_string()];
        out.extend(self.ancestors(entity_type));
        out
    }

    pub fn sets_of(&self, entity_name: &str) -> Vec<String> {
        self.memberships
            .iter()
            .filter(|membership| membership.entity == entity_name)
            .map(|membership| membership.set.clone())
            .collect()
    }

    /// Set üyelerini bildirim sırasıyla ve yinelenmeden döndürür.
    pub fn members(&self, set_name: &str) -> Vec<String> {
        let Some(set) = self.find_set(set_name) else {
            return Vec::new();
        };
        let mut seen = std::collections::HashSet::new();
        self.memberships
            .iter()
            .filter(|membership| {
                membership.set == set.name && seen.insert(membership.entity.as_str())
            })
            .map(|membership| membership.entity.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) const MUSIC_JSON: &str = r#"{"types":[{"kind":"cins","name":"Medya","parent":null,"properties":{"baslik":""}},{"kind":"cins","name":"Ses","parent":"Medya","properties":null},{"kind":"tur","name":"Album","parent":"Ses","properties":null},{"kind":"tur","name":"Parca","parent":"Ses","properties":{"sure_sn":0}}],"sets":[{"name":"Favoriler","properties":null},{"name":"Gece","properties":null},{"name":"Enstruman","properties":null}],"entities":[{"name":"gece_yuruyusu","type":"Album","value":{"baslik":"Gece Yürüyüşü","sanatci":"Padros","yil":2026}},{"name":"parca_01","type":"Parca","value":{"baslik":"İlk Işık","sure_sn":214,"album":{"$ref":"gece_yuruyusu"},"yol":"/music/Gece/ilk-isik.flac"}},{"name":"parca_02","type":"Parca","value":{"baslik":"Yağmur","sure_sn":187,"album":{"$ref":"gece_yuruyusu"}}},{"name":"parca_03","type":"Parca","value":{"baslik":"Sessizlik","sure_sn":96,"album":{"$ref":"gece_yuruyusu"},"yol":"Gece/sessizlik.mp3"}}],"memberships":[{"entity":"parca_01","set":"Favoriler"},{"entity":"parca_01","set":"Gece"},{"entity":"parca_02","set":"Gece"},{"entity":"parca_03","set":"Enstruman"},{"entity":"parca_03","set":"Gece"},{"entity":"gece_yuruyusu","set":"Favoriler"}]}"#;

    #[test]
    fn parses_schema_and_queries_hierarchy() {
        let doc = parse_json(MUSIC_JSON.as_bytes()).unwrap();
        assert_eq!(doc.members("gece"), ["parca_01", "parca_02", "parca_03"]);
        assert_eq!(doc.types_of("parca_01"), ["Parca", "Ses", "Medya"]);
        assert_eq!(doc.descendants("ses"), ["Album", "Parca"]);
        assert_eq!(doc.sets_of("parca_01"), ["Favoriler", "Gece"]);
    }

    #[test]
    fn missing_and_null_lists_become_empty() {
        let doc = parse_json(br#"{"types":null,"entities":null}"#).unwrap();
        assert!(doc.types.is_empty());
        assert!(doc.sets.is_empty());
        assert!(doc.entities.is_empty());
        assert!(doc.memberships.is_empty());
    }

    #[test]
    fn json_field_names_match_genlang() {
        let doc = parse_json(MUSIC_JSON.as_bytes()).unwrap();
        let value = serde_json::to_value(&doc).unwrap();
        assert!(value.get("types").is_some());
        assert!(value.get("sets").is_some());
        assert!(value.get("entities").is_some());
        assert!(value.get("memberships").is_some());
        assert_eq!(value["entities"][0]["type"], "Album");
        assert!(value["entities"][0].get("entity_type").is_none());
    }

    #[test]
    fn hierarchy_cycles_terminate() {
        let doc = parse_json(
            br#"{"types":[{"name":"A","parent":"B"},{"name":"B","parent":"A"}],"entities":[{"name":"x","type":"A"}]}"#,
        )
        .unwrap();
        assert_eq!(doc.ancestors("A"), ["B"]);
        assert_eq!(doc.descendants("A"), ["B"]);
        assert_eq!(doc.types_of("x"), ["A", "B"]);
    }
}
