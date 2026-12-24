//! Stránka titulu: popis, díly a zdroje z addonů.

use std::rc::Rc;

use lumen_addons::{Error, Meta, Source, Stream};
use lumen_catalog::{Details, Kind};
use lumen_prefs::Prefs;
use lumen_store::{Store, Title};
use slint::{ModelRc, SharedString};

use crate::browse::{choice, facts, model, patch};
use crate::images::tint;
use crate::lumen::{Entry, Lumen};
use crate::playback::Request;
use crate::{Episode, Hero, Page, SourceRow};

#[derive(Default)]
pub struct Detail {
    /// Zvýší se s každým otevřeným titulem; odpovědi pro starší se zahodí.
    turn: u64,
    /// Totéž pro hledání zdrojů, které začíná znovu i s každým dílem.
    search: u64,
    pub entry: Entry,
    seasons: Seasons,
    season: u64,
    episodes: Vec<Part>,
    /// ID filmu nebo dílu, pro který se hledají zdroje.
    video: String,
    label: String,
    streams: Vec<(String, Stream)>,
    problems: Vec<String>,
    waiting: usize,
    prefs: Prefs,
}

#[derive(Default)]
enum Seasons {
    #[default]
    None,
    /// Díly se dočítají po sezónách. `base` je začátek ID dílu.
    Tmdb {
        id: u64,
        base: String,
        numbers: Vec<u64>,
    },
    Addon(Vec<Part>),
}

#[derive(Clone, Default)]
struct Part {
    id: String,
    season: u64,
    number: u64,
    name: String,
    overview: String,
}

impl Detail {
    pub fn new(store: &Store) -> Self {
        let defaults = Prefs::default();
        let qualities = store.setting("qualities").ok().flatten();
        let prefs = Prefs {
            czech_only: store.setting("czech_only").ok().flatten().as_deref() == Some("1"),
            qualities: qualities
                .map(|list| {
                    list.split(',')
                        .filter_map(|quality| quality.parse().ok())
                        .collect()
                })
                .unwrap_or(defaults.qualities),
        };
        Self {
            prefs,
            ..Default::default()
        }
    }
}

enum Found {
    Tmdb(Kind, u64, Box<Details>),
    Addon(Box<Meta>),
    Nothing,
}

impl Lumen {
    pub fn open(self: &Rc<Self>, key: &str) {
        let Some(entry) = self.entries.borrow().get(key).cloned() else {
            return;
        };
        let turn = {
            let mut detail = self.detail.borrow_mut();
            let (turn, search, prefs) = (detail.turn + 1, detail.search + 1, detail.prefs.clone());
            *detail = Detail {
                turn,
                search,
                prefs,
                entry: entry.clone(),
                ..Default::default()
            };
            turn
        };
        self.app(|app| {
            app.set_title(self.hero(entry.clone()));
            app.set_has_logo(false);
            app.set_genres_text(SharedString::new());
            app.set_cast_text(SharedString::new());
            app.set_directors_text(SharedString::new());
            app.set_seasons(ModelRc::default());
            app.set_episodes(ModelRc::default());
            app.set_title_loading(true);
        });
        self.show_in_library();
        self.show_sources();
        self.load_background(turn, &entry.title);
        self.push(Page::Detail);
        self.focus_detail();

        self.spawn(async move |lumen| {
            let found = lumen.find_title(&entry.title).await;
            if lumen.detail.borrow().turn != turn {
                return;
            }
            lumen.app(|app| app.set_title_loading(false));
            match found {
                Found::Tmdb(kind, id, details) => lumen.show_details(kind, id, *details),
                Found::Addon(meta) => lumen.show_meta(*meta),
                Found::Nothing if entry.title.kind == "series" => {
                    lumen.toast(
                        lumen.t(
                            "Díly se nepodařilo načíst.",
                            "Episodes could not be loaded.",
                        ),
                        true,
                    );
                }
                Found::Nothing => lumen.choose_video(entry.title.id.clone(), String::new()),
            }
        });
    }

    /// Popis z TMDB, a když ho nemá, z prvního addonu, který titul zná.
    async fn find_title(&self, title: &Title) -> Found {
        let tmdb = self.tmdb.borrow().clone();
        if let (Some(tmdb), Some(kind)) = (tmdb, Kind::parse(&title.kind)) {
            let id = title.id.clone();
            let work = async move {
                let (kind, id) = match id.strip_prefix("tmdb:") {
                    Some(id) => (kind, id.parse().ok()?),
                    None if id.starts_with("tt") => tmdb.find(&id).await.ok()??,
                    None => return None,
                };
                Some((kind, id, tmdb.details(kind, id).await.ok()?))
            };
            if let Some((kind, id, details)) = self.background(work).await.flatten() {
                return Found::Tmdb(kind, id, Box::new(details));
            }
        }
        for addon in self.addons_for("meta", &title.kind, &title.id) {
            let (client, kind, id) = (self.client.clone(), title.kind.clone(), title.id.clone());
            let work = async move { client.meta(&addon.url, &kind, &id).await };
            if let Some(Ok(meta)) = self.background(work).await {
                return Found::Addon(Box::new(meta));
            }
        }
        Found::Nothing
    }

    fn show_details(self: &Rc<Self>, kind: Kind, id: u64, details: Details) {
        let mut entry = self.entry_from_item(&details.item);
        // Addony i knihovna znají titul pod IMDb ID.
        if let Some(imdb) = &details.imdb {
            entry.title.id.clone_from(imdb);
        }
        let runtime = if details.runtime > 0 {
            format!("{} min", details.runtime)
        } else {
            String::new()
        };
        let rating = if details.item.rating.is_empty() {
            String::new()
        } else {
            format!("TMDB {}", details.item.rating)
        };
        entry.facts = facts(&[&details.item.year, &runtime, &rating]);
        self.show_entry(
            &entry,
            &details.genres,
            &details.cast,
            &details.directors,
            &details.logo,
        );

        let base = entry.title.id.clone();
        match kind {
            Kind::Movie => self.choose_video(base, String::new()),
            Kind::Series => self.show_seasons(Seasons::Tmdb {
                id,
                base,
                numbers: details.seasons,
            }),
        }
    }

    fn show_meta(self: &Rc<Self>, meta: Meta) {
        let (genres, cast, directors) = (
            meta.genres.clone(),
            meta.cast.clone(),
            meta.director.clone(),
        );
        let (logo, videos) = (meta.logo.clone(), meta.videos.clone());
        let kind = self.detail.borrow().entry.title.kind.clone();
        let entry = self.entry_from_meta(meta, &kind);
        self.show_entry(&entry, &genres, &cast, &directors, &logo);

        if videos.is_empty() || kind == "movie" {
            return self.choose_video(entry.title.id, String::new());
        }
        let mut parts: Vec<_> = videos
            .into_iter()
            .map(|video| Part {
                id: video.id,
                season: video.season.into(),
                number: video.episode.into(),
                name: video.title,
                overview: video.overview,
            })
            .collect();
        parts.sort_by_key(|part| (part.season, part.number));
        self.show_seasons(Seasons::Addon(parts));
    }

    fn show_entry(
        self: &Rc<Self>,
        entry: &Entry,
        genres: &[String],
        cast: &[String],
        directors: &[String],
        logo: &str,
    ) {
        let (turn, same_background) = {
            let mut detail = self.detail.borrow_mut();
            let same = detail.entry.title.background == entry.title.background;
            detail.entry = entry.clone();
            (detail.turn, same)
        };
        self.app(|app| {
            let old: Hero = app.get_title();
            app.set_title(Hero {
                image: old.image,
                loaded: old.loaded,
                tint: old.tint,
                tinted: old.tinted,
                ..self.hero(entry.clone())
            });
            app.set_genres_text(genres.join(", ").into());
            app.set_cast_text(cast.join(", ").into());
            app.set_directors_text(directors.join(", ").into());
        });
        self.show_in_library();
        if !same_background {
            self.load_background(turn, &entry.title);
        }
        if !logo.is_empty() {
            let logo = logo.to_owned();
            self.spawn(async move |lumen| {
                if let Some(image) = lumen.images.large(&logo).await
                    && lumen.detail.borrow().turn == turn
                {
                    lumen.app(|app| {
                        app.set_logo(image);
                        app.set_has_logo(true);
                    });
                }
            });
        }
    }

    fn load_background(self: &Rc<Self>, turn: u64, title: &Title) {
        let url = if title.background.is_empty() {
            title.poster.clone()
        } else {
            title.background.clone()
        };
        if url.is_empty() {
            return;
        }
        self.spawn(async move |lumen| {
            if let Some(image) = lumen.images.large(&url).await
                && lumen.detail.borrow().turn == turn
            {
                let tint = tint(&image);
                lumen.app(|app| {
                    app.set_title(Hero {
                        tint: tint.unwrap_or_default(),
                        tinted: tint.is_some(),
                        image,
                        loaded: true,
                        ..app.get_title()
                    })
                });
            }
        });
    }

    // ---------- Knihovna ----------

    fn show_in_library(self: &Rc<Self>) {
        let title = self.detail.borrow().entry.title.clone();
        let known = self
            .saved(self.store.borrow().in_library(&title.kind, &title.id))
            .unwrap_or(false);
        self.app(|app| app.set_in_library(known));
    }

    pub fn toggle_library(self: &Rc<Self>) {
        let title = self.detail.borrow().entry.title.clone();
        let result = {
            let store = self.store.borrow();
            if self.app(|app| app.get_in_library()) {
                store.remove_from_library(&title.kind, &title.id)
            } else {
                store.add_to_library(&title)
            }
        };
        self.saved(result);
        self.show_in_library();
    }

    // ---------- Díly ----------

    fn show_seasons(self: &Rc<Self>, seasons: Seasons) {
        let mut numbers = match &seasons {
            Seasons::None => Vec::new(),
            Seasons::Tmdb { numbers, .. } => numbers.clone(),
            Seasons::Addon(parts) => parts.iter().map(|part| part.season).collect(),
        };
        numbers.sort_unstable();
        numbers.dedup();
        // Speciály (sezóna 0) patří na konec.
        numbers.sort_by_key(|number| *number == 0);

        let title = self.detail.borrow().entry.title.clone();
        let watching = self
            .saved(self.store.borrow().in_progress())
            .unwrap_or_default();
        let last = watching
            .into_iter()
            .find(|entry| entry.title.id == title.id && entry.title.kind == title.kind);
        let last_season = last.and_then(|entry| match &seasons {
            Seasons::Addon(parts) => parts
                .iter()
                .find(|part| part.id == entry.video)
                .map(|part| part.season),
            _ => entry.video.rsplit(':').nth(1)?.parse().ok(),
        });
        let season = last_season
            .filter(|season| numbers.contains(season))
            .or(numbers.first().copied());

        self.detail.borrow_mut().seasons = seasons;
        let names = numbers.iter().map(|number| {
            let name = match number {
                0 => self.t("Speciály", "Specials").to_owned(),
                number => format!("{} {number}", self.t("Sezóna", "Season")),
            };
            choice(number.to_string(), name, Some(*number) == season)
        });
        self.app(|app| app.set_seasons(model(names.collect())));
        if let Some(season) = season {
            self.choose_season(&season.to_string());
        }
    }

    pub fn choose_season(self: &Rc<Self>, id: &str) {
        let Ok(season) = id.parse::<u64>() else {
            return;
        };
        self.app(|app| {
            use slint::Model;
            let seasons = app
                .get_seasons()
                .iter()
                .map(|entry| crate::Choice {
                    on: entry.id == id,
                    ..entry
                })
                .collect();
            app.set_seasons(patch(app.get_seasons(), seasons));
            app.set_episodes(ModelRc::default());
        });
        let (turn, remote) = {
            let mut detail = self.detail.borrow_mut();
            detail.season = season;
            match &detail.seasons {
                Seasons::None => return,
                Seasons::Tmdb { id, base, .. } => (detail.turn, Some((*id, base.clone()))),
                Seasons::Addon(parts) => {
                    detail.episodes = parts
                        .iter()
                        .filter(|part| part.season == season)
                        .cloned()
                        .collect();
                    (detail.turn, None)
                }
            }
        };
        let Some((id, base)) = remote else {
            return self.season_ready();
        };
        self.spawn(async move |lumen| {
            let Some(tmdb) = lumen.tmdb.borrow().clone() else {
                return;
            };
            let result = lumen
                .background(async move { tmdb.season(id, season).await })
                .await;
            {
                let mut detail = lumen.detail.borrow_mut();
                // Mezitím mohl uživatel otevřít jiný titul nebo jinou sezónu.
                if detail.turn != turn || detail.season != season {
                    return;
                }
                let episodes = match result {
                    Some(Ok(episodes)) => episodes,
                    _ => {
                        drop(detail);
                        return lumen.toast(
                            lumen.t(
                                "Díly se nepodařilo načíst.",
                                "Episodes could not be loaded.",
                            ),
                            true,
                        );
                    }
                };
                detail.episodes = episodes
                    .into_iter()
                    .map(|episode| Part {
                        id: format!("{base}:{season}:{}", episode.number),
                        season,
                        number: episode.number,
                        name: episode.name,
                        overview: episode.overview,
                    })
                    .collect();
            }
            lumen.season_ready();
        });
    }

    /// Ukáže díly a poprvé rovnou vybere rozkoukaný, nebo první.
    fn season_ready(self: &Rc<Self>) {
        self.show_episodes();
        let first = {
            let detail = self.detail.borrow();
            if !detail.video.is_empty() {
                return;
            }
            let title = &detail.entry.title;
            let store = self.store.borrow();
            let started = |part: &&Part| {
                store
                    .position(&title.kind, &title.id, &part.id)
                    .unwrap_or(0.0)
                    > 0.0
            };
            detail
                .episodes
                .iter()
                .find(started)
                .or(detail.episodes.first())
                .map(|part| part.id.clone())
        };
        if let Some(id) = first {
            self.choose_episode(&id);
        }
    }

    fn show_episodes(&self) {
        let detail = self.detail.borrow();
        let rows = detail.episodes.iter().map(|part| Episode {
            id: part.id.as_str().into(),
            title: format!("{}. {}", part.number, part.name).into(),
            overview: part.overview.replace('\n', " ").into(),
            current: part.id == detail.video,
        });
        self.app(|app| app.set_episodes(patch(app.get_episodes(), rows.collect())));
    }

    pub fn choose_episode(self: &Rc<Self>, id: &str) {
        let label = {
            let detail = self.detail.borrow();
            let Some(part) = detail.episodes.iter().find(|part| part.id == id) else {
                return;
            };
            format!("S{} E{} · {}", part.season, part.number, part.name)
        };
        self.choose_video(id.to_owned(), label);
        self.show_episodes();
    }

    // ---------- Zdroje ----------

    fn choose_video(self: &Rc<Self>, video: String, label: String) {
        let kind = self.detail.borrow().entry.title.kind.clone();
        let addons = self.addons_for("stream", &kind, &video);
        let search = {
            let mut detail = self.detail.borrow_mut();
            detail.search += 1;
            detail.streams.clear();
            detail.problems.clear();
            detail.waiting = addons.len();
            detail.label = label;
            detail.video.clone_from(&video);
            detail.search
        };
        self.show_sources();
        for addon in addons {
            let (kind, video) = (kind.clone(), video.clone());
            self.spawn(async move |lumen| {
                let (client, url) = (lumen.client.clone(), addon.url.clone());
                let result = lumen
                    .background(async move { client.streams(&url, &kind, &video).await })
                    .await;
                {
                    let mut detail = lumen.detail.borrow_mut();
                    if detail.search != search {
                        return;
                    }
                    detail.waiting -= 1;
                    let name = addon.manifest.name;
                    match result.unwrap_or(Err(Error::Offline)) {
                        Ok(streams) => detail
                            .streams
                            .extend(streams.into_iter().map(|stream| (name.clone(), stream))),
                        Err(error) => detail
                            .problems
                            .push(format!("{name}: {}", lumen.addon_error(error))),
                    }
                }
                lumen.show_sources();
            });
        }
    }

    fn show_sources(&self) {
        let detail = self.detail.borrow();
        let texts: Vec<_> = detail
            .streams
            .iter()
            .map(|(_, stream)| stream.text())
            .collect();
        let (order, hidden) = lumen_prefs::apply(&texts, &detail.prefs);
        let rows: Vec<_> = order
            .into_iter()
            .map(|index| {
                let (addon, stream) = &detail.streams[index];
                let source = stream.source();
                let quality = match lumen_prefs::detect_quality(&texts[index]) {
                    Some(2160) => "4K".to_owned(),
                    Some(quality) => format!("{quality}p"),
                    None => "–".to_owned(),
                };
                SourceRow {
                    index: index as i32,
                    name: stream.name.replace('\n', " ").into(),
                    details: stream.details().into(),
                    addon: addon.as_str().into(),
                    quality: quality.into(),
                    playable: matches!(source, Source::Direct { .. }),
                    browser: matches!(source, Source::Browser(_)),
                }
            })
            .collect();

        let done = detail.waiting == 0 && !detail.video.is_empty();
        let mut notes = Vec::new();
        if done && detail.streams.is_empty() && detail.problems.is_empty() {
            let asked = self
                .addons_for("stream", &detail.entry.title.kind, &detail.video)
                .len();
            notes.push(if asked == 0 {
                self.t(
                    "Žádný tvůj doplněk zdroje pro tento titul nenabízí.",
                    "None of your addons offers sources for this title.",
                )
                .into()
            } else {
                self.t(
                    "Doplňky k tomuto titulu nic nemají.",
                    "Your addons have nothing for this title.",
                )
                .to_owned()
            });
        }
        if hidden > 0 {
            notes.push(format!(
                "{}: {hidden}",
                self.t("Skryto filtrem", "Hidden by the filter")
            ));
        }
        notes.extend(detail.problems.iter().cloned());
        self.app(|app| {
            app.set_sources(patch(app.get_sources(), rows));
            app.set_sources_note(notes.join("\n").into());
            app.set_sources_loading(detail.waiting > 0);
        });
    }

    pub fn show_filters(&self) {
        let prefs = &self.detail.borrow().prefs;
        let on = |quality| prefs.qualities.contains(&quality);
        let filters = vec![
            choice("2160", "4K", on(2160)),
            choice("1080", "Full HD", on(1080)),
            choice("0", self.t("Nižší", "Lower"), on(0)),
            choice("cz", self.t("Jen CZ", "Czech only"), prefs.czech_only),
        ];
        self.app(|app| app.set_filters(patch(app.get_filters(), filters)));
    }

    pub fn toggle_filter(self: &Rc<Self>, id: &str) {
        let (qualities, czech_only) = {
            let prefs = &mut self.detail.borrow_mut().prefs;
            match id.parse::<u16>() {
                Ok(quality) if prefs.qualities.contains(&quality) => {
                    prefs.qualities.retain(|entry| *entry != quality)
                }
                Ok(quality) => prefs.qualities.push(quality),
                Err(_) => prefs.czech_only = !prefs.czech_only,
            }
            let qualities: Vec<_> = prefs.qualities.iter().map(u16::to_string).collect();
            (qualities.join(","), prefs.czech_only)
        };
        self.saved(self.store.borrow().set_setting("qualities", &qualities));
        self.saved(
            self.store
                .borrow()
                .set_setting("czech_only", if czech_only { "1" } else { "0" }),
        );
        self.show_filters();
        self.show_sources();
    }

    pub fn play_source(self: &Rc<Self>, index: i32) {
        let request = {
            let detail = self.detail.borrow();
            let Some((_, stream)) = detail.streams.get(index as usize) else {
                return;
            };
            match stream.source() {
                Source::Direct { url, headers } => Ok(Request {
                    url,
                    headers,
                    title: detail.entry.title.clone(),
                    video: detail.video.clone(),
                    label: detail.label.clone(),
                    subtitles: stream.subtitles.clone(),
                }),
                other => Err(other),
            }
        };
        match request {
            Ok(request) => self.play(request),
            Err(Source::Browser(url)) => self.open_browser(&url),
            Err(_) => self.toast(
                self.t(
                    "Tenhle zdroj nemá přímý odkaz, takže nejde přehrát.",
                    "This source has no direct link, so it cannot be played.",
                ),
                true,
            ),
        }
    }
}
