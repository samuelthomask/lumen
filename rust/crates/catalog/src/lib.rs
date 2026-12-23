//! Katalog filmů a seriálů z TMDB: řady, hledání, české popisy, díly.
//! Tento produkt používá TMDB API, ale není jím schválen ani certifikován.

use std::time::Duration;

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("TMDB neodpovídá")]
    Offline,
    #[error("klíč TMDB není platný")]
    Key,
    #[error("TMDB vrátilo chybu")]
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Movie,
    Series,
}

impl Kind {
    /// Název typu v protokolu addonů.
    pub fn name(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Series => "series",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "movie" => Some(Self::Movie),
            "series" => Some(Self::Series),
            _ => None,
        }
    }

    fn path(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Series => "tv",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    Trending,
    Popular,
    TopRated,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Item {
    pub id: u64,
    pub series: bool,
    pub name: String,
    pub overview: String,
    pub poster: String,
    pub background: String,
    pub year: String,
    pub rating: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Details {
    pub item: Item,
    /// Podle něj se ptá addonů; některé tituly ho nemají.
    pub imdb: Option<String>,
    pub logo: String,
    pub runtime: u64,
    pub genres: Vec<String>,
    pub cast: Vec<String>,
    pub directors: Vec<String>,
    pub seasons: Vec<u64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Episode {
    pub number: u64,
    pub name: String,
    pub overview: String,
    pub image: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Genre {
    pub id: u64,
    pub name: String,
}

/// Klíč se nedá vypsat, proto tu není `Debug`.
#[derive(Clone)]
pub struct Tmdb {
    http: reqwest::Client,
    base: String,
    key: String,
    language: &'static str,
}

impl Tmdb {
    pub fn new(key: &str, czech: bool) -> Self {
        Self::with_base("https://api.themoviedb.org/3", key, czech)
    }

    pub fn with_base(base: &str, key: &str, czech: bool) -> Self {
        let http = reqwest::Client::builder()
            .user_agent("Lumen")
            .timeout(Duration::from_secs(15))
            .build();
        Self {
            http: http.unwrap_or_default(),
            base: base.into(),
            key: key.trim().into(),
            language: if czech { "cs-CZ" } else { "en-US" },
        }
    }

    pub async fn list(&self, kind: Kind, list: List, page: u32) -> Result<Vec<Item>, Error> {
        let kind_path = kind.path();
        let path = match list {
            List::Trending => format!("/trending/{kind_path}/week"),
            List::Popular => format!("/{kind_path}/popular"),
            List::TopRated => format!("/{kind_path}/top_rated"),
        };
        let reply = self.get(&path, &[("page", &page.to_string())]).await?;
        Ok(items(&reply, Some(kind)))
    }

    pub async fn genre(&self, kind: Kind, genre: u64, page: u32) -> Result<Vec<Item>, Error> {
        let path = format!("/discover/{}", kind.path());
        let query = [
            ("with_genres", genre.to_string()),
            ("page", page.to_string()),
        ];
        let query: Vec<_> = query
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        Ok(items(&self.get(&path, &query).await?, Some(kind)))
    }

    pub async fn genres(&self, kind: Kind) -> Result<Vec<Genre>, Error> {
        let reply = self
            .get(&format!("/genre/{}/list", kind.path()), &[])
            .await?;
        Ok(list(&reply["genres"])
            .filter_map(|genre| {
                Some(Genre {
                    id: genre["id"].as_u64()?,
                    name: text(&genre["name"]),
                })
            })
            .collect())
    }

    /// Filmy i seriály dohromady, lidi vynechá.
    pub async fn search(&self, query: &str) -> Result<Vec<Item>, Error> {
        Ok(items(
            &self.get("/search/multi", &[("query", query)]).await?,
            None,
        ))
    }

    /// Najde titul podle IMDb ID, které používají addony.
    pub async fn find(&self, imdb: &str) -> Result<Option<(Kind, u64)>, Error> {
        let imdb: String = imdb.chars().filter(char::is_ascii_alphanumeric).collect();
        let reply = self
            .get(&format!("/find/{imdb}"), &[("external_source", "imdb_id")])
            .await?;
        let first = |key: &str| reply[key][0]["id"].as_u64();
        Ok(first("movie_results")
            .map(|id| (Kind::Movie, id))
            .or_else(|| first("tv_results").map(|id| (Kind::Series, id))))
    }

    pub async fn details(&self, kind: Kind, id: u64) -> Result<Details, Error> {
        let reply = self
            .get(
                &format!("/{}/{id}", kind.path()),
                &[
                    (
                        "append_to_response",
                        "credits,external_ids,images,translations",
                    ),
                    ("include_image_language", "cs,en,null"),
                ],
            )
            .await?;
        let mut item = item(&reply, Some(kind)).ok_or(Error::Invalid)?;
        if item.overview.is_empty() {
            item.overview = english(&reply, "overview");
        }
        let names = |value: &Value| {
            list(value)
                .map(|entry| text(&entry["name"]))
                .filter(|name| !name.is_empty())
                .collect()
        };
        let directors = match kind {
            Kind::Movie => list(&reply["credits"]["crew"])
                .filter(|person| person["job"] == "Director")
                .map(|person| text(&person["name"]))
                .collect(),
            Kind::Series => names(&reply["created_by"]),
        };
        let mut cast: Vec<String> = names(&reply["credits"]["cast"]);
        cast.truncate(6);
        let imdb = text(&reply["external_ids"]["imdb_id"]);
        Ok(Details {
            item,
            imdb: imdb.starts_with("tt").then_some(imdb),
            logo: self.logo(&reply),
            runtime: reply["runtime"]
                .as_u64()
                .or_else(|| reply["episode_run_time"][0].as_u64())
                .unwrap_or(0),
            genres: names(&reply["genres"]),
            cast,
            directors,
            seasons: list(&reply["seasons"])
                .filter(|season| season["episode_count"].as_u64() != Some(0))
                .filter_map(|season| season["season_number"].as_u64())
                .collect(),
        })
    }

    pub async fn season(&self, id: u64, season: u64) -> Result<Vec<Episode>, Error> {
        let reply = self.get(&format!("/tv/{id}/season/{season}"), &[]).await?;
        Ok(list(&reply["episodes"])
            .filter_map(|episode| {
                Some(Episode {
                    number: episode["episode_number"].as_u64()?,
                    name: text(&episode["name"]),
                    overview: text(&episode["overview"]),
                    image: image(&episode["still_path"], "w300"),
                })
            })
            .collect())
    }

    /// Logo v jazyce aplikace, jinak anglické, jinak jakékoli. SVG se přeskočí.
    fn logo(&self, reply: &Value) -> String {
        let language = &self.language[..2];
        let rank = |logo: &&Value| match logo["iso_639_1"].as_str() {
            Some(found) if found == language => 0,
            Some("en") => 1,
            _ => 2,
        };
        list(&reply["images"]["logos"])
            .filter(|logo| {
                logo["file_path"]
                    .as_str()
                    .is_some_and(|path| path.ends_with(".png"))
            })
            .min_by_key(rank)
            .map(|logo| image(&logo["file_path"], "w500"))
            .unwrap_or_default()
    }

    async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, Error> {
        let mut request = self
            .http
            .get(format!("{}{path}", self.base))
            .query(&[("language", self.language)])
            .query(query);
        // TMDB vydává krátký klíč do adresy a dlouhý token do hlavičky.
        request = if self.key.len() > 40 {
            request.bearer_auth(&self.key)
        } else {
            request.query(&[("api_key", &self.key)])
        };
        let response = request.send().await.map_err(|_| Error::Offline)?;
        match response.status().as_u16() {
            200 => response.json().await.map_err(|_| Error::Invalid),
            401 => Err(Error::Key),
            _ => Err(Error::Invalid),
        }
    }
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn image(path: &Value, size: &str) -> String {
    path.as_str()
        .map(|path| format!("https://image.tmdb.org/t/p/{size}{path}"))
        .unwrap_or_default()
}

fn english(reply: &Value, key: &str) -> String {
    list(&reply["translations"]["translations"])
        .find(|entry| entry["iso_639_1"] == "en")
        .map(|entry| text(&entry["data"][key]))
        .unwrap_or_default()
}

fn items(reply: &Value, kind: Option<Kind>) -> Vec<Item> {
    list(&reply["results"])
        .filter_map(|entry| item(entry, kind))
        .collect()
}

fn item(entry: &Value, kind: Option<Kind>) -> Option<Item> {
    let series = match (kind, entry["media_type"].as_str()) {
        (Some(kind), _) => kind == Kind::Series,
        (None, Some("movie")) => false,
        (None, Some("tv")) => true,
        _ => return None,
    };
    let (name, date) = if series {
        ("name", "first_air_date")
    } else {
        ("title", "release_date")
    };
    let rating = entry["vote_average"]
        .as_f64()
        .filter(|rating| *rating > 0.0);
    Some(Item {
        id: entry["id"].as_u64()?,
        series,
        name: text(&entry[name]),
        overview: text(&entry["overview"]),
        poster: image(&entry["poster_path"], "w342"),
        background: image(&entry["backdrop_path"], "w1280"),
        year: entry[date]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(4)
            .collect(),
        rating: rating
            .map(|rating| format!("{rating:.1}"))
            .unwrap_or_default(),
    })
}
