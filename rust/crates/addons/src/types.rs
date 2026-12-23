use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// Seznam, ve kterém jedna vadná položka nezahodí ostatní.
fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned>(input: D) -> Result<Vec<T>, D::Error> {
    let value = Value::deserialize(input)?;
    let Value::Array(items) = value else {
        return Ok(Vec::new());
    };
    Ok(items
        .into_iter()
        .filter_map(|item| serde_json::from_value(item).ok())
        .collect())
}

/// Text, který některé addony posílají jako číslo nebo null.
fn text<'de, D: Deserializer<'de>>(input: D) -> Result<String, D::Error> {
    Ok(match Value::deserialize(input)? {
        Value::String(text) => text,
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    })
}

fn or_default<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(
    input: D,
) -> Result<T, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(input)?).unwrap_or_default())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    pub name: String,
    #[serde(default, deserialize_with = "text")]
    pub version: String,
    #[serde(default, deserialize_with = "text")]
    pub description: String,
    #[serde(default, deserialize_with = "text")]
    pub logo: String,
    #[serde(default, deserialize_with = "lenient")]
    pub types: Vec<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub resources: Vec<Resource>,
    #[serde(default, deserialize_with = "lenient")]
    pub catalogs: Vec<Catalog>,
    #[serde(default, deserialize_with = "or_default")]
    pub id_prefixes: Option<Vec<String>>,
    #[serde(default, deserialize_with = "or_default")]
    pub behavior_hints: ManifestHints,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ManifestHints {
    pub configurable: bool,
    pub configuration_required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Resource {
    Name(String),
    #[serde(rename_all = "camelCase")]
    Detailed {
        name: String,
        #[serde(default)]
        types: Option<Vec<String>>,
        #[serde(default)]
        id_prefixes: Option<Vec<String>>,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: String,
    #[serde(default, deserialize_with = "text")]
    pub name: String,
    #[serde(default, deserialize_with = "lenient")]
    pub extra: Vec<Extra>,
    #[serde(default, deserialize_with = "lenient")]
    pub extra_supported: Vec<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub extra_required: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Extra {
    pub name: String,
    #[serde(default, deserialize_with = "or_default")]
    pub is_required: bool,
    #[serde(default, deserialize_with = "lenient")]
    pub options: Vec<String>,
}

impl Manifest {
    /// Má smysl se addonu na tohle ptát?
    pub fn supports(&self, resource: &str, kind: &str, id: &str) -> bool {
        self.resources.iter().any(|entry| {
            let (name, types, prefixes) = match entry {
                Resource::Name(name) => (name, None, None),
                Resource::Detailed {
                    name,
                    types,
                    id_prefixes,
                } => (name, types.as_ref(), id_prefixes.as_ref()),
            };
            let types = types.unwrap_or(&self.types);
            let prefixes = prefixes
                .or(self.id_prefixes.as_ref())
                .filter(|list| !list.is_empty());
            name == resource
                && types.iter().any(|entry| entry == kind)
                && prefixes
                    .is_none_or(|list| list.iter().any(|prefix| id.starts_with(prefix.as_str())))
        })
    }
}

impl Catalog {
    pub fn supports(&self, extra: &str) -> bool {
        self.extra.iter().any(|entry| entry.name == extra)
            || self.extra_supported.iter().any(|name| name == extra)
    }

    /// Katalog, který se dá otevřít bez dalšího zadání.
    pub fn opens_directly(&self) -> bool {
        !self.extra.iter().any(|entry| entry.is_required) && self.extra_required.is_empty()
    }

    pub fn genres(&self) -> &[String] {
        self.extra
            .iter()
            .find(|entry| entry.name == "genre")
            .map_or(&[], |entry| &entry.options)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub id: String,
    #[serde(rename = "type", default, deserialize_with = "text")]
    pub kind: String,
    #[serde(default, deserialize_with = "text")]
    pub name: String,
    #[serde(default, deserialize_with = "text")]
    pub poster: String,
    #[serde(default, deserialize_with = "text")]
    pub background: String,
    #[serde(default, deserialize_with = "text")]
    pub logo: String,
    #[serde(default, deserialize_with = "text")]
    pub description: String,
    #[serde(default, deserialize_with = "text")]
    pub release_info: String,
    #[serde(default, deserialize_with = "text")]
    pub imdb_rating: String,
    #[serde(default, deserialize_with = "text")]
    pub runtime: String,
    #[serde(default, deserialize_with = "lenient")]
    pub genres: Vec<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub cast: Vec<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub director: Vec<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub videos: Vec<Video>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Video {
    pub id: String,
    #[serde(default, alias = "name", deserialize_with = "text")]
    pub title: String,
    #[serde(default, deserialize_with = "or_default")]
    pub season: u32,
    #[serde(default, alias = "number", deserialize_with = "or_default")]
    pub episode: u32,
    #[serde(default, deserialize_with = "text")]
    pub thumbnail: String,
    #[serde(default, alias = "description", deserialize_with = "text")]
    pub overview: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stream {
    #[serde(default, deserialize_with = "text")]
    pub name: String,
    #[serde(default, deserialize_with = "text")]
    pub title: String,
    #[serde(default, deserialize_with = "text")]
    pub description: String,
    #[serde(default, deserialize_with = "text")]
    url: String,
    #[serde(default, deserialize_with = "text")]
    external_url: String,
    #[serde(default, deserialize_with = "lenient")]
    pub subtitles: Vec<Subtitle>,
    #[serde(default, deserialize_with = "or_default")]
    behavior_hints: StreamHints,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct StreamHints {
    #[serde(deserialize_with = "or_default")]
    proxy_headers: ProxyHeaders,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct ProxyHeaders {
    #[serde(deserialize_with = "or_default")]
    request: BTreeMap<String, String>,
}

/// Co se zdrojem jde udělat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Direct {
        url: String,
        headers: Vec<(String, String)>,
    },
    /// Stránka, která se otevře v prohlížeči.
    Browser(String),
    /// Torrent bez přímého odkazu, YouTube a podobně.
    Unsupported,
}

impl Stream {
    pub fn source(&self) -> Source {
        if is_web(&self.url) {
            let headers = self
                .behavior_hints
                .proxy_headers
                .request
                .clone()
                .into_iter()
                .collect();
            Source::Direct {
                url: self.url.clone(),
                headers,
            }
        } else if is_web(&self.external_url) {
            Source::Browser(self.external_url.clone())
        } else {
            Source::Unsupported
        }
    }

    /// Popis zdroje; starší addony ho mají v `title`.
    pub fn details(&self) -> &str {
        if self.description.is_empty() {
            &self.title
        } else {
            &self.description
        }
    }

    /// Text, ze kterého se pozná kvalita a jazyk.
    pub fn text(&self) -> String {
        format!("{} {} {}", self.name, self.description, self.title)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Subtitle {
    #[serde(default, deserialize_with = "text")]
    pub id: String,
    pub url: String,
    #[serde(default, deserialize_with = "text")]
    pub lang: String,
}

/// Addon smí vrátit jen webovou adresu, ne třeba soubor z disku.
pub(crate) fn is_web(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn manifest(value: Value) -> Manifest {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn asks_only_for_supported_things() {
        let addon = manifest(json!({
            "id": "a", "name": "A", "types": ["movie", "series"], "idPrefixes": ["tt"],
            "resources": ["catalog", { "name": "stream", "types": ["movie"], "idPrefixes": ["tt", "kitsu"] }]
        }));
        assert!(addon.supports("stream", "movie", "tt1"));
        assert!(addon.supports("stream", "movie", "kitsu:1"));
        assert!(!addon.supports("stream", "series", "tt1"));
        assert!(!addon.supports("stream", "movie", "x1"));
        assert!(!addon.supports("meta", "movie", "tt1"));
        assert!(addon.supports("catalog", "series", "tt"));
    }

    #[test]
    fn knows_catalogs_that_need_input() {
        let addon = manifest(json!({ "id": "a", "name": "A", "catalogs": [
            { "type": "movie", "id": "top", "extra": [{ "name": "genre", "options": ["Drama"] }, { "name": "skip" }] },
            { "type": "movie", "id": "find", "extra": [{ "name": "search", "isRequired": true }] },
            { "type": "movie", "id": "old", "extraSupported": ["search"], "extraRequired": ["search"] },
            { "id": "bez typu" }
        ]}));
        let direct: Vec<_> = addon.catalogs.iter().map(Catalog::opens_directly).collect();
        assert_eq!(direct, [true, false, false]);
        assert!(addon.catalogs[1].supports("search") && addon.catalogs[2].supports("search"));
        assert_eq!(addon.catalogs[0].genres(), ["Drama"]);
    }

    #[test]
    fn reads_what_a_stream_offers() {
        let read = |value| serde_json::from_value::<Stream>(value).unwrap().source();
        assert_eq!(
            read(
                json!({ "url": "https://x/v.mkv", "behaviorHints": { "proxyHeaders": { "request": { "Referer": "https://x" } } } })
            ),
            Source::Direct {
                url: "https://x/v.mkv".into(),
                headers: vec![("Referer".into(), "https://x".into())]
            }
        );
        assert_eq!(
            read(json!({ "externalUrl": "https://x/film" })),
            Source::Browser("https://x/film".into())
        );
        assert_eq!(
            read(json!({ "infoHash": "abc", "fileIdx": 1 })),
            Source::Unsupported
        );
        assert_eq!(
            read(json!({ "url": "file:///C:/tajne.txt" })),
            Source::Unsupported
        );
        assert_eq!(
            read(json!({ "url": "https://x/v", "behaviorHints": null })),
            Source::Direct {
                url: "https://x/v".into(),
                headers: vec![]
            }
        );
    }
}
