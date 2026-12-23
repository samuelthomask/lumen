//! Přehrávání: spouští mpv, předává stav ovládání a pamatuje si pozici.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use lumen_addons::Subtitle;
use lumen_player::{Event, Media, Player, Track, TrackKind};
use lumen_store::{Progress, Title};
use slint::{ComponentHandle, ModelRc, Timer, TimerMode};

use crate::browse::{choice, model};
use crate::lumen::Lumen;
use crate::{Choice, Page};

const POLL: Duration = Duration::from_millis(100);
const SAVE_EVERY: Duration = Duration::from_secs(10);
/// Kratší koukání se neukládá, aby se seznam neplnil omylem spuštěnými tituly.
const WORTH_SAVING: f64 = 30.0;

/// Co přehrát a pod čím si pamatovat pozici. Video bez `title.id` se nepamatuje.
#[derive(Clone, Default)]
pub struct Request {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub title: Title,
    pub video: String,
    pub label: String,
    pub subtitles: Vec<Subtitle>,
}

pub struct Playback {
    // Pořadí je důležité: mpv musí skončit dřív než okno, do kterého kreslí.
    player: Option<Player>,
    #[cfg(windows)]
    window: Option<lumen_player::VideoWindow>,
    #[cfg(windows)]
    hdr: lumen_player::HdrSwitch,
    current: Option<Request>,
    turn: u64,
    position: f64,
    duration: f64,
    saved: Instant,
    tracks: Vec<Track>,
    hdr_video: bool,
    timer: Timer,
}

impl Playback {
    #[cfg_attr(not(windows), expect(unused_variables, reason = "HDR umí jen Windows"))]
    pub fn new(hdr_marker: PathBuf) -> Self {
        Self {
            player: None,
            #[cfg(windows)]
            window: None,
            #[cfg(windows)]
            hdr: lumen_player::HdrSwitch::new(hdr_marker),
            current: None,
            turn: 0,
            position: 0.0,
            duration: 0.0,
            saved: Instant::now(),
            tracks: Vec::new(),
            hdr_video: false,
            timer: Timer::default(),
        }
    }
}

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

impl Lumen {
    pub fn play(self: &Rc<Self>, request: Request) {
        if let Err(problem) = self.start_player(&request) {
            self.stop_playing();
            return self.toast(&problem, true);
        }
        let turn = {
            let mut playback = self.playback.borrow_mut();
            playback.current = Some(request.clone());
            playback.turn += 1;
            playback.position = 0.0;
            playback.duration = 0.0;
            playback.saved = Instant::now();
            playback.tracks.clear();
            playback.hdr_video = false;
            playback.turn
        };
        self.app(|app| {
            app.set_playing_name(request.title.name.as_str().into());
            app.set_playing_note(request.label.as_str().into());
            app.set_playing_info("".into());
            app.set_buffering(true);
            app.set_paused(false);
            app.set_position(0.0);
            app.set_duration(0.0);
            app.set_position_text(clock(0.0).into());
            app.set_duration_text("".into());
        });
        self.show_tracks();
        self.push(Page::Player);
        if let Some(ui) = self.ui.upgrade() {
            ui.invoke_focus_player();
        }
        #[cfg(windows)]
        lumen_player::keep_display_on(true);

        let lumen = Rc::downgrade(self);
        self.playback
            .borrow()
            .timer
            .start(TimerMode::Repeated, POLL, move || {
                if let Some(lumen) = lumen.upgrade() {
                    lumen.poll_player();
                }
            });
        self.load_subtitles(turn, &request);
    }

    fn start_player(self: &Rc<Self>, request: &Request) -> Result<(), String> {
        let Request { title, video, .. } = request;
        let start = self
            .saved(self.store.borrow().position(&title.kind, &title.id, video))
            .unwrap_or(0.0);
        let mut playback = self.playback.borrow_mut();
        let failed = |error: lumen_player::PlayerError| {
            format!("{}: {error}", self.t("Přehrávač", "Player"))
        };

        #[cfg(windows)]
        if playback.window.is_none() {
            let window = self
                .window_handle()
                .and_then(lumen_player::VideoWindow::attach);
            playback.window = Some(window.ok_or(self.t(
                "Okno pro video se nepodařilo vytvořit.",
                "The video window could not be created.",
            ))?);
        }
        if playback.player.is_none() {
            #[cfg(windows)]
            let window = playback.window.as_ref().map(lumen_player::VideoWindow::id);
            #[cfg(not(windows))]
            let window = None;
            let player = Player::new(window).map_err(failed)?;
            if self.czech.get() {
                let _ = player.set_str("alang", "cs,cze,ces");
                let _ = player.set_str("slang", "cs,cze,ces,sk,slo,slk");
            }
            playback.player = Some(player);
        }
        #[cfg(windows)]
        if let Some(window) = &playback.window {
            window.show();
        }
        let player = playback.player.as_ref().ok_or("")?;
        let volume = self.app(|app| app.get_volume());
        let _ = player.set_f64("volume", f64::from(volume));
        player
            .load(&Media {
                url: request.url.clone(),
                headers: request.headers.clone(),
                start,
            })
            .map_err(failed)
    }

    #[cfg(windows)]
    fn window_handle(&self) -> Option<isize> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let handle = self.ui.upgrade()?.window().window_handle();
        match handle.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(window) => Some(window.hwnd.get()),
            _ => None,
        }
    }

    pub fn play_link(self: &Rc<Self>, url: &str) {
        // Název souboru z adresy bez parametrů, ve kterých může být token.
        let name = url
            .split(['?', '#'])
            .next()
            .and_then(|path| path.rsplit('/').next())
            .unwrap_or_default();
        let title = Title {
            name: name.into(),
            ..Default::default()
        };
        self.play(Request {
            url: url.into(),
            title,
            ..Default::default()
        });
    }

    pub fn open_file(self: &Rc<Self>) {
        self.spawn(async move |lumen| {
            let videos = [
                "mkv", "mp4", "m4v", "avi", "mov", "webm", "ts", "m2ts", "wmv",
            ];
            let dialog = rfd::AsyncFileDialog::new().add_filter("Video", &videos);
            let Some(file) = lumen.background(dialog.pick_file()).await.flatten() else {
                return;
            };
            let title = Title {
                name: file.file_name(),
                ..Default::default()
            };
            let url = file.path().to_string_lossy().into_owned();
            lumen.play(Request {
                url,
                title,
                ..Default::default()
            });
        });
    }

    fn poll_player(self: &Rc<Self>) {
        let events = match &self.playback.borrow().player {
            Some(player) => player.poll(),
            None => return,
        };
        for event in events {
            if self.playback.borrow().current.is_none() {
                return;
            }
            match event {
                Event::Loaded => self.app(|app| app.set_buffering(false)),
                Event::Buffering(on) => self.app(|app| app.set_buffering(on)),
                Event::Paused(on) => {
                    self.app(|app| app.set_paused(on));
                    #[cfg(windows)]
                    lumen_player::keep_display_on(!on);
                }
                Event::Duration(duration) => {
                    self.playback.borrow_mut().duration = duration;
                    self.app(|app| {
                        app.set_duration(duration as f32);
                        app.set_duration_text(clock(duration).into());
                    });
                }
                Event::Position(position) => {
                    self.playback.borrow_mut().position = position;
                    self.app(|app| {
                        app.set_position(position as f32);
                        app.set_position_text(clock(position).into());
                    });
                }
                Event::Tracks(tracks) => {
                    self.playback.borrow_mut().tracks = tracks;
                    self.show_tracks();
                }
                Event::Hdr(on) => {
                    self.playback.borrow_mut().hdr_video = on;
                    self.update_hdr();
                }
                Event::SubtitlesFailed => {
                    self.toast(
                        self.t(
                            "Titulky se nepodařilo načíst.",
                            "Subtitles could not be loaded.",
                        ),
                        true,
                    );
                }
                Event::Ended => {
                    let title = self
                        .playback
                        .borrow()
                        .current
                        .as_ref()
                        .map(|current| current.title.clone());
                    // Dohrané video už mezi rozkoukané nepatří.
                    self.playback.borrow_mut().position = 0.0;
                    self.leave_player();
                    if let Some(title) = title {
                        self.saved(self.store.borrow().clear_progress(&title.kind, &title.id));
                        self.refresh_library();
                    }
                }
                Event::Failed(reason) => {
                    self.leave_player();
                    self.toast(
                        &format!(
                            "{}: {reason}",
                            self.t("Video nejde přehrát", "The video cannot be played")
                        ),
                        true,
                    );
                }
            }
        }
        if self.app(|app| !app.get_playing_info().is_empty()) {
            self.show_info();
        }
        if self.playback.borrow().saved.elapsed() >= SAVE_EVERY {
            self.save_position();
        }
    }

    fn save_position(self: &Rc<Self>) {
        let progress = {
            let mut playback = self.playback.borrow_mut();
            playback.saved = Instant::now();
            let Some(current) = &playback.current else {
                return;
            };
            if current.title.id.is_empty() || playback.position < WORTH_SAVING {
                return;
            }
            Progress {
                title: current.title.clone(),
                video: current.video.clone(),
                label: current.label.clone(),
                position: playback.position,
                duration: playback.duration,
            }
        };
        self.saved(self.store.borrow().save_progress(&progress));
    }

    /// Zastaví video, uloží pozici a vrátí obrazovku do původního stavu.
    pub fn stop_playing(self: &Rc<Self>) {
        self.save_position();
        {
            let mut playback = self.playback.borrow_mut();
            playback.timer.stop();
            playback.current = None;
            playback.turn += 1;
            playback.hdr_video = false;
            if let Some(player) = &playback.player {
                player.stop();
            }
            #[cfg(windows)]
            {
                playback.hdr.restore();
                if let Some(window) = &playback.window {
                    window.hide();
                }
                lumen_player::keep_display_on(false);
            }
        }
        if self.app(|app| app.get_fullscreen()) {
            self.toggle_fullscreen();
        }
    }

    pub fn leave_player(self: &Rc<Self>) {
        self.stop_playing();
        self.back();
    }

    // ---------- Ovládání ----------

    fn with_player(&self, f: impl FnOnce(&Player)) {
        if let Some(player) = &self.playback.borrow().player {
            f(player);
        }
    }

    pub fn toggle_pause(&self) {
        let paused = self.app(|app| app.get_paused());
        self.with_player(|player| drop(player.set_flag("pause", !paused)));
    }

    pub fn seek(&self, position: f64) {
        self.with_player(|player| player.seek(position));
    }

    pub fn skip(&self, seconds: f64) {
        let target = {
            let playback = self.playback.borrow();
            (playback.position + seconds).clamp(0.0, playback.duration.max(0.0))
        };
        self.seek(target);
    }

    pub fn set_volume(&self, volume: f32) {
        self.app(|app| {
            app.set_volume(volume);
            app.set_muted(false);
        });
        self.with_player(|player| {
            let _ = player.set_flag("mute", false);
            let _ = player.set_f64("volume", f64::from(volume));
        });
    }

    pub fn toggle_mute(&self) {
        let muted = !self.app(|app| app.get_muted());
        self.app(|app| app.set_muted(muted));
        self.with_player(|player| drop(player.set_flag("mute", muted)));
    }

    pub fn toggle_info(&self) {
        if self.app(|app| app.get_playing_info().is_empty()) {
            self.show_info();
        } else {
            self.app(|app| app.set_playing_info("".into()));
        }
    }

    /// Technický stav obrazu pro hledání chyb. Záměrně bez adresy videa.
    fn show_info(&self) {
        let mut lines = Vec::new();
        self.with_player(|player| {
            let get = |name| player.get(name).unwrap_or_else(|| "–".into());
            lines = vec![
                format!(
                    "Video: {} {}×{}",
                    get("video-codec"),
                    get("video-params/w"),
                    get("video-params/h")
                ),
                format!(
                    "HDR: {} → {}",
                    get("video-params/gamma"),
                    get("video-target-params/gamma")
                ),
                format!(
                    "Výstup: {} / {} ({})",
                    get("current-vo"),
                    get("current-gpu-context"),
                    get("vo-configured")
                ),
                format!("Dekodér: {}", get("hwdec-current")),
                format!(
                    "Displej: {} Hz, zahozeno {}",
                    get("display-fps"),
                    get("frame-drop-count")
                ),
            ];
        });
        if let Some(ui) = self.ui.upgrade() {
            let (size, scale) = (ui.window().size(), ui.window().scale_factor());
            lines.push(format!(
                "Okno: {}×{}, měřítko {scale:.2}",
                size.width, size.height
            ));
        }
        self.app(|app| app.set_playing_info(lines.join("\n").into()));
    }

    pub fn toggle_fullscreen(&self) {
        let on = !self.app(|app| app.get_fullscreen());
        self.app(|app| app.set_fullscreen(on));
        if let Some(ui) = self.ui.upgrade() {
            ui.window().set_fullscreen(on);
        }
        self.update_hdr();
    }

    fn update_hdr(&self) {
        #[cfg(windows)]
        if let Some(window) = self.window_handle() {
            let fullscreen = self.app(|app| app.get_fullscreen());
            let mut playback = self.playback.borrow_mut();
            let hdr_video = playback.hdr_video;
            playback.hdr.update(window, fullscreen, hdr_video);
        }
    }

    // ---------- Zvuk a titulky ----------

    /// Titulky z addonů se jen nabídnou; stáhnou se, až je uživatel vybere.
    fn load_subtitles(self: &Rc<Self>, turn: u64, request: &Request) {
        let kind = request.title.kind.clone();
        for addon in self.addons_for("subtitles", &kind, &request.video) {
            let (kind, video) = (kind.clone(), request.video.clone());
            self.spawn(async move |lumen| {
                let client = lumen.client.clone();
                let found = lumen
                    .background(async move { client.subtitles(&addon.url, &kind, &video).await })
                    .await;
                let Some(Ok(found)) = found else { return };
                {
                    let mut playback = lumen.playback.borrow_mut();
                    if playback.turn != turn {
                        return;
                    }
                    if let Some(current) = &mut playback.current {
                        current.subtitles.extend(found);
                    }
                }
                lumen.show_tracks();
            });
        }
    }

    fn show_tracks(&self) {
        let playback = self.playback.borrow();
        let tracks = |kind| {
            playback
                .tracks
                .iter()
                .filter(move |track| track.kind == kind)
        };
        let audio: Vec<_> = tracks(TrackKind::Audio)
            .map(|track| choice(track.id.to_string(), self.track_name(track), track.selected))
            .collect();

        let none = !tracks(TrackKind::Subtitle).any(|track| track.selected);
        let mut subtitles: Vec<Choice> = vec![choice("off", self.t("Vypnuto", "Off"), none)];
        subtitles.extend(tracks(TrackKind::Subtitle).map(|track| {
            choice(
                format!("t{}", track.id),
                self.track_name(track),
                track.selected,
            )
        }));
        let offered = playback
            .current
            .iter()
            .flat_map(|current| current.subtitles.iter().enumerate());
        // Titulky, které už mpv načetlo, jsou v nabídce jako stopa.
        let loaded =
            |index| tracks(TrackKind::Subtitle).any(|track| track.title == self.offer_name(index));
        let mut offered: Vec<_> = offered.filter(|(index, _)| !loaded(*index)).collect();
        // Čeština a slovenština první, zbytek podle jazyka.
        offered.sort_by_key(|(_, subtitle)| {
            let rank = match subtitle.lang.to_lowercase().as_str() {
                "cs" | "cze" | "ces" => 0,
                "sk" | "slo" | "slk" => 1,
                _ => 2,
            };
            (rank, subtitle.lang.clone())
        });
        subtitles.extend(offered.into_iter().map(|(index, subtitle)| {
            choice(
                format!("e{index}"),
                self.subtitle_name(index, subtitle),
                false,
            )
        }));
        self.app(|app| {
            app.set_audio_tracks(if audio.is_empty() {
                ModelRc::default()
            } else {
                model(audio)
            });
            app.set_subtitle_tracks(model(subtitles));
        });
    }

    fn language(&self, code: &str) -> String {
        match code.to_lowercase().as_str() {
            "cs" | "cze" | "ces" => self.t("Čeština", "Czech").into(),
            "sk" | "slo" | "slk" => self.t("Slovenština", "Slovak").into(),
            "en" | "eng" => self.t("Angličtina", "English").into(),
            _ => code.into(),
        }
    }

    fn track_name(&self, track: &Track) -> String {
        match (track.lang.as_str(), track.title.as_str()) {
            ("", "") => format!("{} {}", self.t("Stopa", "Track"), track.id),
            (lang, "") => self.language(lang),
            ("", title) => title.into(),
            (lang, title) => format!("{} · {title}", self.language(lang)),
        }
    }

    fn offer_name(&self, index: usize) -> String {
        format!("{} {}", self.t("doplněk", "addon"), index + 1)
    }

    fn subtitle_name(&self, index: usize, subtitle: &Subtitle) -> String {
        let language = if subtitle.lang.is_empty() {
            self.t("Titulky", "Subtitles").into()
        } else {
            self.language(&subtitle.lang)
        };
        format!("{language} · {}", self.offer_name(index))
    }

    pub fn choose_audio(&self, id: &str) {
        self.with_player(|player| player.select(TrackKind::Audio, id.parse().ok()));
    }

    pub fn choose_subtitles(self: &Rc<Self>, id: &str) {
        if let Some(index) = id
            .strip_prefix('e')
            .and_then(|index| index.parse::<usize>().ok())
        {
            let playback = self.playback.borrow();
            let subtitle = playback
                .current
                .as_ref()
                .and_then(|current| current.subtitles.get(index));
            if let (Some(player), Some(subtitle)) = (&playback.player, subtitle) {
                let name = self.offer_name(index);
                let _ = player.add_subtitles(&subtitle.url, &name, &subtitle.lang);
            }
            return;
        }
        let track = id.strip_prefix('t').and_then(|id| id.parse().ok());
        self.with_player(|player| player.select(TrackKind::Subtitle, track));
    }

    pub fn subtitles_from_file(self: &Rc<Self>) {
        let turn = self.playback.borrow().turn;
        self.spawn(async move |lumen| {
            let dialog = rfd::AsyncFileDialog::new()
                .add_filter("Titulky", &["srt", "vtt", "ass", "ssa", "sub"]);
            let Some(file) = lumen.background(dialog.pick_file()).await.flatten() else {
                return;
            };
            if lumen.playback.borrow().turn == turn {
                let path = file.path().to_string_lossy().into_owned();
                lumen
                    .with_player(|player| drop(player.add_subtitles(&path, &file.file_name(), "")));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::clock;

    #[test]
    fn formats_time() {
        assert_eq!(clock(5.9), "0:05");
        assert_eq!(clock(605.0), "10:05");
        assert_eq!(clock(3725.0), "1:02:05");
        assert_eq!(clock(-1.0), "0:00");
    }
}
