//! Domů, Objevit, Hledat a Knihovna.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use lumen_addons::Meta;
use lumen_catalog::{Item, Kind, List, Tmdb};
use lumen_store::Title;
use slint::{Image, ModelRc, SharedString, Timer, TimerMode, VecModel};

use crate::addons::Installed;
use crate::images::tint;
use crate::lumen::{Entry, Lumen};
use crate::{Choice, Hero, Page, Row, Tile};

const HEROES: usize = 6;
const ADDON_ROWS: usize = 12;
const ROW_LENGTH: usize = 30;
const TMDB_PAGE: usize = 20;

/// Při přejíždění přes řadu se jeviště nemá měnit s každým plakátem.
const PEEK_AFTER: Duration = Duration::from_millis(280);

#[derive(Default)]
pub struct Browse {
    /// Zvýší se při každém novém načtení; odpovědi na starší dotazy se zahodí.
    home: Cell<u64>,
    found: Cell<u64>,
    search: Cell<u64>,
    /// Zvýší se s každým filmem na jevišti.
    stage: Cell<u64>,
    /// Plakát, na kterém je myš, a čekání, jestli na něm zůstane.
    peeked: RefCell<SharedString>,
    peek: Timer,
    /// Jeviště už má film z aktuální nabídky.
    opened: Cell<bool>,
    rows: RefCell<Vec<Option<Row>>>,
    discover: RefCell<Discover>,
}

#[derive(Default)]
struct Discover {
    kind: String,
    catalogs: Vec<Catalog>,
    catalog: usize,
    genres: Vec<(String, String)>,
    genre: Option<String>,
    page: u32,
    count: usize,
    tiles: Rc<VecModel<Tile>>,
}

#[derive(Clone)]
enum Catalog {
    Tmdb(Kind, List),
    Addon {
        addon: Box<Installed>,
        kind: String,
        id: String,
        name: String,
        genres: Vec<String>,
        skip: bool,
    },
}

fn next(counter: &Cell<u64>) -> u64 {
    counter.set(counter.get() + 1);
    counter.get()
}

pub fn choice(id: impl Into<String>, name: impl Into<String>, on: bool) -> Choice {
    Choice {
        id: id.into().into(),
        name: name.into().into(),
        on,
    }
}

pub fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

/// Promítne nový seznam do stávajícího a změní jen to, co se liší.
/// Nový model by řádky vytvořil znovu, takže by blikly a znovu najely.
pub fn patch<T: Clone + PartialEq + 'static>(old: ModelRc<T>, new: Vec<T>) -> ModelRc<T> {
    use slint::Model;
    let Some(list) = old.as_any().downcast_ref::<VecModel<T>>() else {
        return model(new);
    };
    let (before, after) = (list.row_count(), new.len());
    let same = |a: usize, b: usize| list.row_data(a).as_ref() == new.get(b);
    let shorter = before.min(after);
    let start = (0..shorter).take_while(|i| same(*i, *i)).count();
    let end = (1..=shorter - start)
        .take_while(|i| same(before - i, after - i))
        .count();
    for (index, item) in new.iter().enumerate().take(after - end).skip(start) {
        if index < before - end {
            list.set_row_data(index, item.clone());
        } else {
            list.insert(index, item.clone());
        }
    }
    for _ in after..before {
        list.remove(after - end);
    }
    old
}

fn set_picture(hero: &mut Hero, image: Image) {
    if let Some(tint) = tint(&image) {
        (hero.tint, hero.tinted) = (tint, true);
    }
    hero.image = image;
    hero.loaded = true;
}

pub fn facts(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ")
}

impl Lumen {
    pub fn entry_from_item(&self, item: &Item) -> Entry {
        let kind = if item.series {
            Kind::Series
        } else {
            Kind::Movie
        };
        let rating = if item.rating.is_empty() {
            String::new()
        } else {
            format!("TMDB {}", item.rating)
        };
        Entry {
            title: Title {
                kind: kind.name().into(),
                id: format!("tmdb:{}", item.id),
                name: item.name.clone(),
                poster: item.poster.clone(),
                background: item.background.clone(),
            },
            overview: item.overview.clone(),
            facts: facts(&[&item.year, &rating]),
        }
    }

    pub fn entry_from_meta(&self, meta: Meta, kind: &str) -> Entry {
        let rating = if meta.imdb_rating.is_empty() {
            String::new()
        } else {
            format!("IMDb {}", meta.imdb_rating)
        };
        Entry {
            facts: facts(&[&meta.release_info, &meta.runtime, &rating]),
            overview: meta.description,
            title: Title {
                kind: if meta.kind.is_empty() {
                    kind.into()
                } else {
                    meta.kind
                },
                id: meta.id,
                name: meta.name,
                poster: meta.poster,
                background: meta.background,
            },
        }
    }

    /// Přidá dlaždice do seznamu a začne k nim stahovat obrázky.
    fn add_tiles(&self, tiles: &Rc<VecModel<Tile>>, entries: Vec<Entry>) {
        use slint::Model;
        let from = tiles.row_count();
        let mut urls = Vec::new();
        for entry in entries {
            let title = &entry.title;
            urls.push(if title.background.is_empty() {
                title.poster.clone()
            } else {
                title.background.clone()
            });
            let (name, note) = (title.name.as_str().into(), entry.facts.as_str().into());
            tiles.push(Tile {
                key: self.remember(entry),
                name,
                note,
                ..Default::default()
            });
        }
        self.images.fill(tiles, from, urls);
    }

    fn tiles(&self, entries: Vec<Entry>) -> ModelRc<Tile> {
        let tiles = Rc::new(VecModel::default());
        self.add_tiles(&tiles, entries);
        tiles.into()
    }

    /// Obnoví seznam. Když jsou v něm stejné tituly, dlaždice i obrázky zůstanou, jak jsou.
    fn refresh_tiles(
        &self,
        old: ModelRc<Tile>,
        entries: Vec<Entry>,
        done: &[f32],
    ) -> ModelRc<Tile> {
        use slint::Model;
        let notes: Vec<_> = entries.iter().map(|entry| entry.facts.clone()).collect();
        let keys: Vec<_> = entries
            .iter()
            .cloned()
            .map(|entry| self.remember(entry))
            .collect();
        let tiles = if old.iter().map(|tile| tile.key).eq(keys) {
            old
        } else {
            self.tiles(entries)
        };
        for (index, note) in notes.iter().enumerate() {
            if let Some(mut tile) = tiles.row_data(index) {
                let progress = done.get(index).copied().unwrap_or_default();
                if tile.progress != progress || tile.note != note.as_str() {
                    tile.progress = progress;
                    tile.note = note.as_str().into();
                    tiles.set_row_data(index, tile);
                }
            }
        }
        tiles
    }

    /// Po změně addonů, klíče nebo jazyka se všechno načte znovu.
    pub fn reload_catalogs(self: &Rc<Self>) {
        self.load_home();
        self.browse.discover.borrow_mut().kind.clear();
        if self.app(|app| app.get_page() == Page::Discover) {
            self.open_discover();
        }
    }

    // ---------- Domů ----------

    fn load_home(self: &Rc<Self>) {
        let turn = next(&self.browse.home);
        let mut catalogs: Vec<(String, Catalog)> = Vec::new();
        if self.tmdb.borrow().is_some() {
            catalogs.push((
                self.t("Populární filmy", "Popular movies").into(),
                Catalog::Tmdb(Kind::Movie, List::Popular),
            ));
            catalogs.push((
                self.t("Populární seriály", "Popular series").into(),
                Catalog::Tmdb(Kind::Series, List::Popular),
            ));
            catalogs.push((
                self.t("Nejlépe hodnocené filmy", "Top rated movies").into(),
                Catalog::Tmdb(Kind::Movie, List::TopRated),
            ));
        }
        let from_addons = self.addon_catalogs(None).into_iter().take(ADDON_ROWS);
        catalogs.extend(from_addons.map(|catalog| (self.catalog_name(&catalog, true), catalog)));

        // První místo patří rozkoukaným titulům.
        *self.browse.rows.borrow_mut() = vec![None; catalogs.len() + 1];
        self.app(|app| {
            app.set_heroes(ModelRc::default());
            app.set_home_empty(catalogs.is_empty());
            app.set_home_loading(!catalogs.is_empty());
        });
        self.refresh_continue();

        let trending = self.tmdb.borrow().is_some();
        if trending {
            self.spawn(async move |lumen| {
                let found = lumen
                    .load(Catalog::Tmdb(Kind::Movie, List::Trending), None, 1, 0)
                    .await;
                if lumen.browse.home.get() == turn {
                    lumen.show_heroes(found.unwrap_or_default());
                }
            });
        }
        let waiting = Rc::new(Cell::new(catalogs.len()));
        for (index, (title, catalog)) in catalogs.into_iter().enumerate() {
            let waiting = waiting.clone();
            self.spawn(async move |lumen| {
                let mut entries = lumen.load(catalog, None, 1, 0).await.unwrap_or_default();
                if lumen.browse.home.get() != turn {
                    return;
                }
                waiting.set(waiting.get() - 1);
                entries.truncate(ROW_LENGTH);
                if index == 0 && !trending {
                    lumen.show_heroes(entries.clone());
                }
                if !entries.is_empty() {
                    let row = Row {
                        title: title.into(),
                        tiles: lumen.tiles(entries),
                    };
                    lumen.browse.rows.borrow_mut()[index + 1] = Some(row);
                }
                lumen.show_rows();
                if waiting.get() == 0 {
                    lumen.app(|app| app.set_home_loading(false));
                }
            });
        }
    }

    fn show_rows(&self) {
        let rows = self
            .browse
            .rows
            .borrow()
            .iter()
            .flatten()
            .cloned()
            .collect();
        self.app(|app| app.set_rows(patch(app.get_rows(), rows)));
    }

    fn show_heroes(self: &Rc<Self>, entries: Vec<Entry>) {
        let entries: Vec<_> = entries
            .into_iter()
            .filter(|entry| !entry.title.background.is_empty())
            .take(HEROES)
            .collect();
        let urls: Vec<_> = entries
            .iter()
            .map(|entry| entry.title.background.clone())
            .collect();
        let heroes: Vec<_> = entries.into_iter().map(|entry| self.hero(entry)).collect();
        let heroes = Rc::new(VecModel::from(heroes));
        self.browse.opened.replace(false);
        self.app(|app| {
            app.set_heroes(heroes.clone().into());
        });
        for (index, url) in urls.into_iter().enumerate() {
            let heroes = heroes.clone();
            self.spawn(async move |lumen| {
                use slint::Model;
                if let Some(image) = lumen.images.large(&url).await
                    && let Some(mut hero) = heroes.row_data(index)
                {
                    set_picture(&mut hero, image);
                    heroes.set_row_data(index, hero.clone());
                    // První na jeviště přijde film, jehož obraz dorazí nejdřív.
                    if lumen.app(|app| app.get_page() != Page::Detail)
                        && !lumen.browse.opened.replace(true)
                    {
                        lumen.set_stage(hero);
                    }
                }
            });
        }
    }

    /// Prolne jeviště na další film.
    fn set_stage(&self, hero: Hero) {
        next(&self.browse.stage);
        self.app(|app| {
            let second = !app.get_stage_second();
            if second {
                app.set_stage_b(hero);
            } else {
                app.set_stage_a(hero);
            }
            app.set_stage_second(second);
        });
    }

    fn on_stage(&self) -> Hero {
        self.app(|app| {
            if app.get_stage_second() {
                app.get_stage_b()
            } else {
                app.get_stage_a()
            }
        })
    }

    /// Ukáže film hned s malým obrázkem z plakátu a velký doplní, až se stáhne.
    pub fn stage_entry(self: &Rc<Self>, entry: Entry, small: Option<Image>) {
        let url = if entry.title.background.is_empty() {
            entry.title.poster.clone()
        } else {
            entry.title.background.clone()
        };
        let mut hero = self.hero(entry);
        if self.on_stage().key == hero.key {
            return;
        }
        let shown = small.is_some();
        if let Some(image) = small {
            set_picture(&mut hero, image);
            self.set_stage(hero.clone());
        } else {
            next(&self.browse.stage);
        }
        let turn = self.browse.stage.get();
        self.spawn(async move |lumen| {
            let large = lumen.images.large(&url).await;
            if lumen.browse.stage.get() != turn {
                return;
            }
            let found = large.is_some();
            if let Some(image) = large {
                set_picture(&mut hero, image);
            }
            if !shown {
                lumen.set_stage(hero);
            } else if found {
                lumen.app(|app| {
                    if app.get_stage_second() {
                        app.set_stage_b(hero);
                    } else {
                        app.set_stage_a(hero);
                    }
                });
            }
        });
    }

    /// Myš najela na plakát nebo z něj odjela.
    pub fn peek(self: &Rc<Self>, tile: Tile, on: bool) {
        use slint::Model;
        if !on {
            // Sousední plakát se mohl ohlásit dřív, než tenhle odešel.
            if *self.browse.peeked.borrow() == tile.key {
                self.browse.peek.stop();
                self.app(|app| app.set_peeking(false));
            }
            return;
        }
        self.browse.peeked.replace(tile.key.clone());
        self.app(|app| app.set_peeking(true));
        if self.app(|app| app.get_heroes().row_count()) == 0 {
            return;
        }
        let lumen = Rc::downgrade(self);
        self.browse
            .peek
            .start(TimerMode::SingleShot, PEEK_AFTER, move || {
                let Some(lumen) = lumen.upgrade() else { return };
                let entry = lumen.entries.borrow().get(tile.key.as_str()).cloned();
                if let Some(entry) = entry
                    && lumen.app(|app| app.get_page() == Page::Home)
                {
                    lumen.stage_entry(entry, tile.loaded.then(|| tile.image.clone()));
                }
            });
    }

    pub fn show_hero(&self, index: i32) {
        use slint::Model;
        let hero = self.app(|app| app.get_heroes().row_data(index as usize));
        if let Some(hero) = hero
            && hero.loaded
            && hero.key != self.on_stage().key
        {
            self.set_stage(hero);
        }
    }

    pub fn first_hero(&self) {
        if !self.browse.opened.get() {
            self.next_hero();
        }
    }

    /// Další film nabídky. Po nakouknutí na plakát se vrátí na její začátek.
    pub fn next_hero(&self) {
        use slint::Model;
        let now = self.on_stage().key;
        let heroes: Vec<_> = self.app(|app| app.get_heroes().iter().collect());
        let place = heroes.iter().position(|hero| hero.key == now);
        let from = place.map_or(0, |place| place + 1);
        let found = (0..heroes.len())
            .map(|step| (from + step) % heroes.len())
            .find(|index| heroes[*index].loaded);
        if let Some(index) = found {
            self.browse.opened.set(true);
            self.show_hero(index as i32);
        }
    }

    pub fn hero(&self, entry: Entry) -> Hero {
        Hero {
            kind: self.kind_name(&entry.title.kind).to_uppercase().into(),
            name: entry.title.name.as_str().into(),
            facts: entry.facts.as_str().into(),
            overview: entry.overview.as_str().into(),
            key: self.remember(entry),
            ..Default::default()
        }
    }

    fn refresh_continue(self: &Rc<Self>) {
        let watching = self
            .saved(self.store.borrow().in_progress())
            .unwrap_or_default();
        let row = (!watching.is_empty()).then(|| {
            let progress: Vec<_> = watching
                .iter()
                .map(|entry| (entry.position / entry.duration.max(1.0)) as f32)
                .collect();
            let entries = watching
                .into_iter()
                .map(|entry| Entry {
                    title: entry.title,
                    facts: entry.label,
                    ..Default::default()
                })
                .collect();
            let old = self.browse.rows.borrow().first().cloned().flatten();
            let old = old.map(|row| row.tiles).unwrap_or_default();
            let tiles = self.refresh_tiles(old, entries, &progress);
            Row {
                title: self
                    .t("Pokračovat ve sledování", "Continue watching")
                    .into(),
                tiles,
            }
        });
        if let Some(first) = self.browse.rows.borrow_mut().first_mut() {
            *first = row;
        }
        self.show_rows();
    }

    pub fn refresh_library(self: &Rc<Self>) {
        self.refresh_continue();
        let titles = self
            .saved(self.store.borrow().library())
            .unwrap_or_default();
        let entries = titles.into_iter().map(|title| Entry {
            facts: self.kind_name(&title.kind),
            title,
            ..Default::default()
        });
        let old = self.app(|app| Some(app.get_library())).unwrap_or_default();
        let tiles = self.refresh_tiles(old, entries.collect(), &[]);
        self.app(|app| app.set_library(tiles));
    }

    // ---------- Objevit ----------

    pub fn open_discover(self: &Rc<Self>) {
        if self.browse.discover.borrow().kind.is_empty() {
            self.choose_kind("movie");
        }
    }

    pub fn choose_kind(self: &Rc<Self>, kind: &str) {
        let mut kinds = vec!["movie".to_owned(), "series".to_owned()];
        for catalog in self.addon_catalogs(None) {
            if let Catalog::Addon { kind, .. } = catalog
                && !kinds.contains(&kind)
            {
                kinds.push(kind);
            }
        }
        let choices = kinds
            .iter()
            .map(|entry| choice(entry, self.kind_name(entry), entry == kind))
            .collect();
        self.app(|app| app.set_kinds(patch(app.get_kinds(), choices)));

        let mut catalogs = Vec::new();
        if let (Some(kind), true) = (Kind::parse(kind), self.tmdb.borrow().is_some()) {
            catalogs.extend(
                [List::Popular, List::Trending, List::TopRated]
                    .map(|list| Catalog::Tmdb(kind, list)),
            );
        }
        catalogs.extend(self.addon_catalogs(Some(kind)));
        {
            let mut discover = self.browse.discover.borrow_mut();
            discover.kind = kind.to_owned();
            discover.catalogs = catalogs;
        }
        self.choose_catalog("0");
    }

    pub fn choose_catalog(self: &Rc<Self>, id: &str) {
        let index: usize = id.parse().unwrap_or(0);
        let (choices, chosen) = {
            let mut discover = self.browse.discover.borrow_mut();
            discover.catalog = index;
            discover.genre = None;
            discover.genres.clear();
            let names = discover.catalogs.iter().enumerate();
            let choices = names
                .map(|(i, catalog)| {
                    choice(i.to_string(), self.catalog_name(catalog, false), i == index)
                })
                .collect();
            (choices, discover.catalogs.get(index).cloned())
        };
        self.app(|app| app.set_catalogs(patch(app.get_catalogs(), choices)));
        self.show_genres();
        self.load_found(false);

        match chosen {
            Some(Catalog::Addon { genres, .. }) => {
                self.browse.discover.borrow_mut().genres = genres
                    .into_iter()
                    .map(|genre| (genre.clone(), genre))
                    .collect();
                self.show_genres();
            }
            Some(Catalog::Tmdb(kind, _)) => {
                let turn = self.browse.found.get();
                self.spawn(async move |lumen| {
                    let Some(tmdb) = lumen.tmdb.borrow().clone() else {
                        return;
                    };
                    let genres = lumen
                        .background(async move { tmdb.genres(kind).await })
                        .await;
                    if let Some(Ok(genres)) = genres
                        && lumen.browse.found.get() == turn
                    {
                        let genres = genres
                            .into_iter()
                            .map(|genre| (genre.id.to_string(), genre.name))
                            .collect();
                        lumen.browse.discover.borrow_mut().genres = genres;
                        lumen.show_genres();
                    }
                });
            }
            None => {}
        }
    }

    pub fn choose_genre(self: &Rc<Self>, id: &str) {
        {
            let mut discover = self.browse.discover.borrow_mut();
            // Druhé kliknutí žánr zase zruší.
            discover.genre = (discover.genre.as_deref() != Some(id)).then(|| id.to_owned());
        }
        self.show_genres();
        self.load_found(false);
    }

    fn show_genres(&self) {
        let discover = self.browse.discover.borrow();
        let on = |id: &str| discover.genre.as_deref() == Some(id);
        let choices = discover
            .genres
            .iter()
            .map(|(id, name)| choice(id, name, on(id)))
            .collect();
        self.app(|app| app.set_genres(patch(app.get_genres(), choices)));
    }

    pub fn load_found(self: &Rc<Self>, more: bool) {
        let turn = next(&self.browse.found);
        let (catalog, genre, page, count) = {
            let mut discover = self.browse.discover.borrow_mut();
            if more {
                discover.page += 1;
            } else {
                discover.page = 1;
                discover.count = 0;
                discover.tiles = Rc::default();
                let tiles = discover.tiles.clone();
                self.app(|app| app.set_found(tiles.into()));
            }
            (
                discover.catalogs.get(discover.catalog).cloned(),
                discover.genre.clone(),
                discover.page,
                discover.count,
            )
        };
        let Some(catalog) = catalog else {
            self.app(|app| {
                app.set_found_loading(false);
                app.set_found_more(false);
            });
            return;
        };
        self.app(|app| app.set_found_loading(true));
        self.spawn(async move |lumen| {
            let paged = matches!(
                &catalog,
                Catalog::Tmdb(..) | Catalog::Addon { skip: true, .. }
            );
            let whole_page = if matches!(catalog, Catalog::Tmdb(..)) {
                TMDB_PAGE
            } else {
                1
            };
            let result = lumen.load(catalog, genre, page, count).await;
            if lumen.browse.found.get() != turn {
                return;
            }
            if let Err(message) = &result {
                lumen.toast(message, true);
            }
            let entries = result.unwrap_or_default();
            let got = entries.len();
            let tiles = {
                let mut discover = lumen.browse.discover.borrow_mut();
                discover.count += got;
                discover.tiles.clone()
            };
            lumen.add_tiles(&tiles, entries);
            lumen.app(|app| {
                app.set_found_loading(false);
                app.set_found_more(paged && got >= whole_page);
            });
        });
    }

    // ---------- Hledat ----------

    pub fn search(self: &Rc<Self>, text: &str) {
        let text = text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        let lower = text.to_lowercase();
        if lower.starts_with("stremio://")
            || (lower.starts_with("http") && lower.contains("/manifest.json"))
        {
            return self.add_from_search(&text);
        }
        if lower.starts_with("http://") || lower.starts_with("https://") {
            return self.play_link(&text);
        }
        if lower.starts_with("magnet:") {
            let message = self.t(
                "Torrenty Lumen přímo nepřehrává.",
                "Lumen does not play torrents directly.",
            );
            return self.toast(message, true);
        }

        let turn = next(&self.browse.search);
        let tiles = Rc::new(VecModel::default());
        self.app(|app| {
            app.set_query(text.as_str().into());
            app.set_results(tiles.clone().into());
            app.set_searching(true);
        });
        self.go(Page::Search);

        let addons: Vec<_> = self
            .addons
            .borrow()
            .iter()
            .filter(|addon| addon.enabled)
            .flat_map(|addon| {
                let catalogs = addon
                    .manifest
                    .catalogs
                    .iter()
                    .filter(|catalog| catalog.supports("search"));
                catalogs
                    .map(|catalog| (addon.clone(), catalog.clone()))
                    .collect::<Vec<_>>()
            })
            .collect();
        self.spawn(async move |lumen| {
            let tmdb = lumen.tmdb.borrow().clone();
            if let Some(tmdb) = tmdb {
                let query = text.clone();
                let found = lumen
                    .background(async move { tmdb.search(&query).await })
                    .await;
                if lumen.browse.search.get() != turn {
                    return;
                }
                if let Some(Ok(items)) = found {
                    let entries = items
                        .iter()
                        .map(|item| lumen.entry_from_item(item))
                        .collect();
                    lumen.add_tiles(&tiles, entries);
                }
            }
            // Všechny addony hledají najednou, výsledky se přidají v jejich pořadí.
            let mut tasks = Vec::new();
            for (addon, catalog) in addons {
                let (client, query) = (lumen.client.clone(), text.clone());
                let kind = catalog.kind.clone();
                let work = async move {
                    client
                        .catalog(
                            &addon.url,
                            &catalog.kind,
                            &catalog.id,
                            &[("search", &query)],
                        )
                        .await
                };
                tasks.push((kind, lumen.start_background(work)));
            }
            for (kind, task) in tasks {
                let Ok(Ok(metas)) = task.await else { continue };
                if lumen.browse.search.get() != turn {
                    return;
                }
                let entries = metas
                    .into_iter()
                    .map(|meta| lumen.entry_from_meta(meta, &kind));
                let fresh = entries
                    .filter(|entry| !lumen.already_found(&tiles, entry))
                    .collect();
                lumen.add_tiles(&tiles, fresh);
            }
            if lumen.browse.search.get() == turn {
                lumen.app(|app| app.set_searching(false));
            }
        });
    }

    /// Stejný titul z TMDB a z addonu má jiné ID, proto se porovnává typ, název a rok.
    fn already_found(&self, tiles: &VecModel<Tile>, entry: &Entry) -> bool {
        use slint::Model;
        let year = |facts: &str| facts.chars().take(4).collect::<String>();
        let entries = self.entries.borrow();
        tiles
            .iter()
            .filter_map(|tile| entries.get(tile.key.as_str()))
            .any(|known| {
                known.title.kind == entry.title.kind
                    && (known.title.id == entry.title.id
                        || known.title.name.to_lowercase() == entry.title.name.to_lowercase()
                            && year(&known.facts) == year(&entry.facts))
            })
    }

    // ---------- Společné ----------

    /// Katalogy zapnutých addonů, které jdou otevřít bez dalšího zadání.
    fn addon_catalogs(&self, kind: Option<&str>) -> Vec<Catalog> {
        let addons = self.addons.borrow();
        addons
            .iter()
            .filter(|addon| addon.enabled)
            .flat_map(|addon| {
                addon
                    .manifest
                    .catalogs
                    .iter()
                    .map(move |catalog| (addon, catalog))
            })
            .filter(|(_, catalog)| {
                catalog.opens_directly() && kind.is_none_or(|kind| kind == catalog.kind)
            })
            .map(|(addon, catalog)| Catalog::Addon {
                addon: Box::new(addon.clone()),
                kind: catalog.kind.clone(),
                id: catalog.id.clone(),
                name: if catalog.name.is_empty() {
                    addon.manifest.name.clone()
                } else {
                    catalog.name.clone()
                },
                genres: catalog.genres().to_vec(),
                skip: catalog.supports("skip"),
            })
            .collect()
    }

    fn catalog_name(&self, catalog: &Catalog, with_kind: bool) -> String {
        match catalog {
            Catalog::Tmdb(_, List::Popular) => self.t("Populární", "Popular").into(),
            Catalog::Tmdb(_, List::Trending) => self.t("Trendy týdne", "Trending").into(),
            Catalog::Tmdb(_, List::TopRated) => self.t("Nejlépe hodnocené", "Top rated").into(),
            Catalog::Addon { name, kind, .. } if with_kind => {
                format!("{name} – {}", self.kind_name(kind))
            }
            Catalog::Addon { name, .. } => name.clone(),
        }
    }

    async fn load(
        &self,
        catalog: Catalog,
        genre: Option<String>,
        page: u32,
        skip: usize,
    ) -> Result<Vec<Entry>, String> {
        match catalog {
            Catalog::Tmdb(kind, list) => {
                let Some(tmdb) = self.tmdb.borrow().clone() else {
                    return Ok(Vec::new());
                };
                let genre = genre.and_then(|genre| genre.parse().ok());
                let found = self
                    .background(async move { tmdb_page(&tmdb, kind, list, genre, page).await })
                    .await;
                let items = found
                    .unwrap_or(Err(lumen_catalog::Error::Offline))
                    .map_err(|error| self.tmdb_error(error))?;
                Ok(items
                    .iter()
                    .map(|item| self.entry_from_item(item))
                    .collect())
            }
            Catalog::Addon {
                addon, kind, id, ..
            } => {
                let (client, wanted) = (self.client.clone(), kind.clone());
                let name = addon.manifest.name.clone();
                let work = async move {
                    let skip = skip.to_string();
                    let mut extra = Vec::new();
                    if let Some(genre) = &genre {
                        extra.push(("genre", genre.as_str()));
                    }
                    if skip != "0" {
                        extra.push(("skip", skip.as_str()));
                    }
                    client.catalog(&addon.url, &wanted, &id, &extra).await
                };
                let found = self
                    .background(work)
                    .await
                    .unwrap_or(Err(lumen_addons::Error::Offline));
                let metas =
                    found.map_err(|error| format!("{name}: {}", self.addon_error(error)))?;
                Ok(metas
                    .into_iter()
                    .map(|meta| self.entry_from_meta(meta, &kind))
                    .collect())
            }
        }
    }

    pub fn tmdb_error(&self, error: lumen_catalog::Error) -> String {
        match error {
            lumen_catalog::Error::Offline => self.t("TMDB neodpovídá", "TMDB does not answer"),
            lumen_catalog::Error::Key => {
                self.t("Klíč TMDB není platný", "The TMDB key is not valid")
            }
            lumen_catalog::Error::Invalid => self.t("TMDB vrátilo chybu", "TMDB returned an error"),
        }
        .into()
    }
}

async fn tmdb_page(
    tmdb: &Tmdb,
    kind: Kind,
    list: List,
    genre: Option<u64>,
    page: u32,
) -> Result<Vec<Item>, lumen_catalog::Error> {
    match genre {
        Some(genre) => tmdb.genre(kind, genre, page).await,
        None => tmdb.list(kind, list, page).await,
    }
}

#[cfg(test)]
mod tests {
    use slint::Model;

    use super::{model, patch};

    #[test]
    fn patched_list_matches_and_stays_the_same_model() {
        let lists: [&[i32]; 7] = [
            &[],
            &[1],
            &[1, 2, 3],
            &[1, 9, 2, 3],
            &[2, 3],
            &[3, 2, 1, 1],
            &[1, 1, 2],
        ];
        for old in lists {
            for new in lists {
                let before = model(old.to_vec());
                let after = patch(before.clone(), new.to_vec());
                assert!(before == after);
                assert_eq!(after.iter().collect::<Vec<_>>(), new, "{old:?}");
            }
        }
    }
}
