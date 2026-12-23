# Lumen v Rustu pro Windows: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Nativní Lumen pro Windows v Rustu, který používá addony vložené adresou.

> Stav: úkoly 1–7 hotové, instalátor čeká na ověření přehrávače uživatelem.

**Architecture:** Cargo workspace `rust/`: malé knihovny bez UI a aplikace ve Slintu. mpv kreslí do vlastního
okna přesně pod hlavním oknem; při přehrávání je pozadí hlavního okna průhledné.

**Tech Stack:** Rust 2024, Slint 1.19 (winit + femtovg), tokio, reqwest + rustls, rusqlite (bundled), libmpv přes `libloading`, `windows`.

**Spec:** `docs/superpowers/specs/2026-12-23-lumen-rust-windows-design.md`

## Global Constraints

- Žádný předinstalovaný, doporučený ani předvyplněný addon, žádný vlastní vyhledávač.
- Adresa addonu nesmí být v logu, chybě ani hlášce; na disku přes DPAPI.
- Časový limit addonu 15 s. Chyba jednoho addonu nezastaví ostatní.
- Zdroj jen s `infoHash` = nepodporovaný. Čeština výchozí.
- Nový kód GPL-3.0-or-later, nic se nekopíruje ze stremio-web.
- Testy nikdy nevolají skutečné addony.

## Review Focus

- Addon vrátí jeden vadný zdroj mezi dobrými: dobré se ukážou (`one_bad_item_does_not_drop_the_rest`).
- Adresa addonu má za `manifest.json` `?dotaz`: zachová se u všech dotazů (`query_is_kept`).
- Uživatel otevře jiný titul, než dorazí zdroje: staré výsledky se zahodí (generace v `app`).
- Chyba sítě obsahuje URL s klíčem: hláška ji neukáže (`errors_never_contain_the_url`).
- Okno se při přehrávání přesune, zmenší nebo minimalizuje: video ho následuje.

## Tasks

### Task 1: přehrávač a video pod průhledným oknem
**Files:** `rust/crates/player/src/{lib,mpv,window,hdr}.rs`
**Produces:** `Player::new(wid: Option<i64>) -> Result<Player, PlayerError>`, `load(&self, &Media)`, `command`, `set_flag/set_f64/set_str`, `poll(&self) -> Vec<Event>`; `VideoWindow::attach(main_hwnd: isize)`, `show`, `hide`; `HdrSwitch::update(hwnd, fullscreen, is_hdr)`, `recover_after_crash`.
- [ ] Test: libmpv přehraje vygenerované video s `vo=null`, hlásí délku, stopy a konec.
- [ ] Implementace, ověření Windows verze ve Wine.

### Task 2: protokol addonů
**Files:** `rust/crates/addons/src/{lib,url,types,client}.rs`
**Produces:** `AddonUrl::parse(&str)`, `AddonUrl::resource(resource, kind, id, extra)`, `Manifest::supports(resource, kind, id)`, `Client::{manifest,catalog,meta,streams,subtitles}`, `Error` bez URL.
- [ ] Testy z Review Focus a testy tvaru adres proti místnímu serveru; implementace.

### Task 3: řazení zdrojů
**Files:** `rust/crates/prefs/src/lib.rs`, `rust/parity/`
**Produces:** `detect_quality(&str) -> Option<u16>`, `is_czech(&str) -> bool`, `apply(&[String], &Prefs) -> (Vec<usize>, usize)`.
- [ ] Testy, implementace, porovnání s `web/src/common/streamPrefs.js` přes rust-anything.

### Task 4: úložiště
**Files:** `rust/crates/store/src/{lib,protect}.rs`
**Produces:** `Store::open(path)`, addony, knihovna, pozice, nastavení.
- [ ] Testy trvanlivosti a pořadí; adresa není v souboru čitelná (Windows).

### Task 5: katalog TMDB
**Files:** `rust/crates/catalog/src/lib.rs`
**Produces:** `Tmdb::{new, list, search, details, season, genres, find}`.
- [ ] Testy proti místnímu serveru.

### Task 6: aplikace
**Files:** `rust/crates/app/{build.rs, src/*.rs, ui/*.slint}`
- [ ] Doplňky a Detail, pak Domů, Objevit, Hledat, Knihovna, Přehrávač, Nastavení; snímky obrazovky a průchod s místním testovacím addonem.

### Task 7: sestavení pro Windows
**Files:** `.github/workflows/build-rust-windows.yml`
- [ ] Testy a sestavení na Windows, balíček zip s `libmpv-2.dll`; instalátor až po ověření přehrávače uživatelem.
