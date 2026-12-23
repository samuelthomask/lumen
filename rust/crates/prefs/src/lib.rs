//! Pozná kvalitu a češtinu z názvu zdroje a podle toho zdroje seřadí a přefiltruje.
//! Chová se stejně jako `web/src/common/streamPrefs.js` v dosavadním Lumenu.

use std::sync::LazyLock;

use regex::Regex;

/// Skupiny kvality, které jde zaškrtnout: 4K, Full HD a nižší.
pub const QUALITIES: [u16; 3] = [2160, 1080, 0];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefs {
    pub czech_only: bool,
    /// Prázdné = bez filtru.
    pub qualities: Vec<u16>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            czech_only: false,
            qualities: vec![2160, 1080],
        }
    }
}

// `(?i-u:…)` = velikost písmen a hranice slov jen v ASCII, jako v JavaScriptu bez příznaku `u`.
// Mezera je `\s` z JavaScriptu: proti Rustu navíc U+FEFF a bez U+0085.
static QUALITY: LazyLock<[(u16, Regex); 5]> = LazyLock::new(|| {
    let space = r"[[\s\u{FEFF}]--\u{85}]";
    [
        (2160, r"(?i-u:\b(2160p?|4k|uhd)\b)".to_owned()),
        (1440, r"(?i-u:\b(1440p?|2k)\b)".to_owned()),
        (
            1080,
            format!(r"(?-u:\b)(?:(?i-u:1080[pi]?|fhd)|(?i-u:full){space}?(?i-u:hd))(?-u:\b)"),
        ),
        (
            720,
            r"(?i-u:\b720p?\b)|(^|[^a-zA-Z])(?i-u:hd)([^a-zA-Z]|$)".to_owned(),
        ),
        (480, r"(?i-u:\b(576p?|480p?|dvd|sd)\b)".to_owned()),
    ]
    .map(|(quality, pattern)| (quality, pattern_of(&pattern)))
});

static CZECH: LazyLock<Regex> = LazyLock::new(|| {
    pattern_of(concat!(
        "🇨🇿|(^|[^a-zA-Z])(",
        "(?i-u:cz|cze|czech|cesky|cesk[eay]|dabing|titulky)",
        "|[čČ](?i-u:esk)[éÉáÁýÝaAyY]",
        ")([^a-zA-Z]|$)"
    ))
});

fn pattern_of(pattern: &str) -> Regex {
    Regex::new(pattern).expect("pevný vzor")
}

pub fn detect_quality(text: &str) -> Option<u16> {
    QUALITY
        .iter()
        .find(|(_, pattern)| pattern.is_match(text))
        .map(|(quality, _)| *quality)
}

pub fn is_czech(text: &str) -> bool {
    CZECH.is_match(text)
}

fn group(quality: u16) -> u16 {
    QUALITIES
        .into_iter()
        .find(|limit| quality >= *limit)
        .unwrap_or(0)
}

/// Vrátí pořadí zdrojů (indexy do `texts`) a kolik jich filtr skryl.
/// Zdroj s neznámou kvalitou se ukáže vždy, ale až na konci.
pub fn apply<T: AsRef<str>>(texts: &[T], prefs: &Prefs) -> (Vec<usize>, usize) {
    let mut kept: Vec<(u16, usize)> = texts
        .iter()
        .enumerate()
        .filter_map(|(index, text)| {
            let text = text.as_ref();
            let quality = detect_quality(text);
            let quality_fits = prefs.qualities.is_empty()
                || quality.is_none_or(|q| prefs.qualities.contains(&group(q)));
            let shown = quality_fits && (!prefs.czech_only || is_czech(text));
            shown.then_some((quality.unwrap_or(0), index))
        })
        .collect();
    kept.sort_by_key(|(quality, index)| (std::cmp::Reverse(*quality), *index));
    let hidden = texts.len() - kept.len();
    (kept.into_iter().map(|(_, index)| index).collect(), hidden)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_quality() {
        for (text, quality) in [
            ("Film 2160p HDR", Some(2160)),
            ("Film.4K.x265", Some(2160)),
            ("1440p", Some(1440)),
            ("Full HD", Some(1080)),
            ("FullHD", Some(1080)),
            ("1080i", Some(1080)),
            ("film_hd_", Some(720)),
            ("HDR", None),
            ("DVD", Some(480)),
            ("Film", None),
        ] {
            assert_eq!(detect_quality(text), quality, "{text}");
        }
    }

    #[test]
    fn recognises_czech() {
        for text in [
            "🇨🇿",
            "CZ dabing",
            "[cz]",
            "Český",
            "ČESKÁ verze",
            "česky",
            "titulky",
        ] {
            assert!(is_czech(text), "{text}");
        }
        for text in ["Czernobyl", "jazz", "English", "českáfilm", "Čeští"] {
            assert!(!is_czech(text), "{text}");
        }
    }

    #[test]
    fn sorts_and_hides() {
        let texts = ["720p", "neznámá", "1080p a", "4K CZ", "1080p b"];
        assert_eq!(apply(&texts, &Prefs::default()), (vec![3, 2, 4, 1], 1));
        let czech = Prefs {
            czech_only: true,
            qualities: vec![],
        };
        assert_eq!(apply(&texts, &czech), (vec![3], 4));
    }
}
