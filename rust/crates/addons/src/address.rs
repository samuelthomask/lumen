use std::fmt;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use url::Url;

/// Stejné znaky jako `encodeURIComponent` v JavaScriptu, tak to addony čekají.
const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

const MANIFEST: &str = "/manifest.json";

/// Adresa addonu. Může v ní být osobní klíč, proto se nedá vypsat přes `Debug` ani `Display`.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct AddonUrl {
    base: String,
    query: String,
}

impl AddonUrl {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = match text.split_once("://") {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("stremio") => {
                format!("https://{rest}")
            }
            _ => text.to_owned(),
        };
        let url = Url::parse(&text).ok()?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return None;
        }
        let query = url
            .query()
            .map(|query| format!("?{query}"))
            .unwrap_or_default();
        let whole = &url[..url::Position::AfterPath];
        let base = whole
            .strip_suffix(MANIFEST)
            .unwrap_or(whole)
            .trim_end_matches('/')
            .to_owned();
        Some(Self { base, query })
    }

    /// Rozdělí vložený text (řádky, mezery, čárky) na adresy; vrací i pořadí těch, které nejsou platné.
    pub fn parse_many(text: &str) -> (Vec<Self>, Vec<usize>) {
        let mut urls = Vec::new();
        let mut invalid = Vec::new();
        let parts = text
            .split([' ', '\t', '\r', '\n', ','])
            .filter(|part| !part.is_empty());
        for (index, part) in parts.enumerate() {
            match Self::parse(part) {
                Some(url) if !urls.contains(&url) => urls.push(url),
                Some(_) => {}
                None => invalid.push(index + 1),
            }
        }
        (urls, invalid)
    }

    /// Celá adresa i s klíčem. Jen pro uložení a pro dotaz na server.
    pub fn secret(&self) -> String {
        format!("{}{MANIFEST}{}", self.base, self.query)
    }

    /// Stránka nastavení addonu v prohlížeči.
    pub fn configure(&self) -> String {
        format!("{}/configure{}", self.base, self.query)
    }

    pub fn resource(&self, resource: &str, kind: &str, id: &str, extra: &[(&str, &str)]) -> String {
        let encode = |text: &str| utf8_percent_encode(text, COMPONENT).to_string();
        let mut url = format!(
            "{}/{}/{}/{}",
            self.base,
            encode(resource),
            encode(kind),
            encode(id)
        );
        if !extra.is_empty() {
            let pairs: Vec<_> = extra
                .iter()
                .map(|(name, value)| format!("{}={}", encode(name), encode(value)))
                .collect();
            url = format!("{url}/{}", pairs.join("&"));
        }
        format!("{url}.json{}", self.query)
    }
}

impl fmt::Debug for AddonUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AddonUrl(skryto)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_forms_people_paste() {
        let expected = "https://a.example/key/manifest.json";
        for text in [
            "https://a.example/key/manifest.json",
            " stremio://a.example/key/manifest.json ",
            "STREMIO://a.example/key/manifest.json",
            "https://a.example/key/",
            "https://a.example/key",
        ] {
            assert_eq!(AddonUrl::parse(text).unwrap().secret(), expected, "{text}");
        }
        for text in [
            "",
            "ahoj",
            "file:///etc/passwd",
            "ftp://a.example/manifest.json",
        ] {
            assert!(AddonUrl::parse(text).is_none(), "{text}");
        }
    }

    #[test]
    fn builds_resource_addresses() {
        let url = AddonUrl::parse("https://a.example/k/manifest.json").unwrap();
        assert_eq!(
            url.resource("stream", "series", "tt1:1:2", &[]),
            "https://a.example/k/stream/series/tt1%3A1%3A2.json"
        );
        assert_eq!(
            url.resource(
                "catalog",
                "movie",
                "top",
                &[("search", "Pelíšky & spol"), ("skip", "100")]
            ),
            "https://a.example/k/catalog/movie/top/search=Pel%C3%AD%C5%A1ky%20%26%20spol&skip=100.json"
        );
    }

    #[test]
    fn query_is_kept() {
        let url = AddonUrl::parse("https://a.example/manifest.json?token=abc").unwrap();
        assert_eq!(url.secret(), "https://a.example/manifest.json?token=abc");
        assert_eq!(
            url.resource("meta", "movie", "tt1", &[]),
            "https://a.example/meta/movie/tt1.json?token=abc"
        );
    }

    #[test]
    fn debug_hides_the_address() {
        let url = AddonUrl::parse("https://a.example/tajny-klic/manifest.json").unwrap();
        assert!(!format!("{url:?}").contains("tajny"));
    }

    #[test]
    fn splits_many_and_counts_invalid_ones() {
        let (urls, invalid) = AddonUrl::parse_many(
            "https://a.example\nnesmysl\nhttps://b.example, https://a.example/manifest.json",
        );
        assert_eq!(urls.len(), 2);
        assert_eq!(invalid, [2]);
    }
}
