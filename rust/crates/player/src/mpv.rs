use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::ptr;

use libloading::Library;
use serde_json::Value;

#[derive(Debug, thiserror::Error)]
pub enum PlayerError {
    #[error("nepodařilo se načíst knihovnu mpv")]
    Library(#[source] libloading::Error),
    #[error("mpv se nepodařilo spustit")]
    Start,
    #[error("mpv: {0}")]
    Mpv(String),
}

/// Co se má přehrát.
#[derive(Debug, Clone, Default)]
pub struct Media {
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// Od které sekundy začít.
    pub start: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    Audio,
    Subtitle,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub id: i64,
    pub kind: TrackKind,
    pub title: String,
    pub lang: String,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Loaded,
    Ended,
    Failed(String),
    Position(f64),
    Duration(f64),
    Paused(bool),
    Buffering(bool),
    Tracks(Vec<Track>),
    Hdr(bool),
    /// Titulky se nepodařilo načíst.
    SubtitlesFailed,
}

type Handle = *mut c_void;

const FORMAT_STRING: c_int = 1;
const FORMAT_FLAG: c_int = 3;
const FORMAT_INT64: c_int = 4;
const FORMAT_DOUBLE: c_int = 5;

const EVENT_NONE: c_int = 0;
const EVENT_COMMAND_REPLY: c_int = 5;
const EVENT_END_FILE: c_int = 7;
const EVENT_FILE_LOADED: c_int = 8;
const EVENT_PROPERTY_CHANGE: c_int = 22;

const ADD_SUBTITLES: u64 = 1;

const END_EOF: c_int = 0;
const END_ERROR: c_int = 4;

#[repr(C)]
struct RawEvent {
    id: c_int,
    error: c_int,
    userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct RawProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct RawEndFile {
    reason: c_int,
    error: c_int,
}

struct Api {
    create: unsafe extern "C" fn() -> Handle,
    initialize: unsafe extern "C" fn(Handle) -> c_int,
    destroy: unsafe extern "C" fn(Handle),
    set_option: unsafe extern "C" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int,
    set_option_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    command: unsafe extern "C" fn(Handle, *mut *const c_char) -> c_int,
    command_async: unsafe extern "C" fn(Handle, u64, *mut *const c_char) -> c_int,
    set_property: unsafe extern "C" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int,
    get_property_string: unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char,
    free: unsafe extern "C" fn(*mut c_void),
    observe: unsafe extern "C" fn(Handle, u64, *const c_char, c_int) -> c_int,
    wait_event: unsafe extern "C" fn(Handle, c_double) -> *mut RawEvent,
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    _library: Library,
}

impl Api {
    fn load() -> Result<Self, PlayerError> {
        // Ve Windows jen ze složky aplikace, aby se nenačetla cizí knihovna odjinud.
        #[cfg(windows)]
        let library = {
            let path = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(|dir| dir.join("libmpv-2.dll")))
                .ok_or(PlayerError::Start)?;
            unsafe { Library::new(path) }
        };
        #[cfg(not(windows))]
        let library = unsafe { Library::new("libmpv.so.2") };
        let library = library.map_err(PlayerError::Library)?;

        macro_rules! symbol {
            ($name:literal) => {
                *unsafe { library.get($name) }.map_err(PlayerError::Library)?
            };
        }
        Ok(Self {
            create: symbol!(b"mpv_create\0"),
            initialize: symbol!(b"mpv_initialize\0"),
            destroy: symbol!(b"mpv_terminate_destroy\0"),
            set_option: symbol!(b"mpv_set_option\0"),
            set_option_string: symbol!(b"mpv_set_option_string\0"),
            command: symbol!(b"mpv_command\0"),
            command_async: symbol!(b"mpv_command_async\0"),
            set_property: symbol!(b"mpv_set_property\0"),
            get_property_string: symbol!(b"mpv_get_property_string\0"),
            free: symbol!(b"mpv_free\0"),
            observe: symbol!(b"mpv_observe_property\0"),
            wait_event: symbol!(b"mpv_wait_event\0"),
            error_string: symbol!(b"mpv_error_string\0"),
            _library: library,
        })
    }
}

/// Jedna instance mpv. Volá se jen z vlákna rozhraní.
pub struct Player {
    api: Api,
    handle: Handle,
}

impl Player {
    /// `wid` je okno, do kterého mpv kreslí. Bez něj běží bez obrazu a zvuku (testy).
    pub fn new(wid: Option<i64>) -> Result<Self, PlayerError> {
        let api = Api::load()?;
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err(PlayerError::Start);
        }
        let player = Self { api, handle };
        for (name, value) in [
            ("config", "no"),
            ("idle", "yes"),
            ("osc", "no"),
            ("ytdl", "no"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("input-cursor", "no"),
            ("terminal", "no"),
            ("hwdec", "auto"),
            ("target-colorspace-hint", "yes"),
            ("volume-max", "200"),
            ("network-timeout", "30"),
            ("subs-with-matching-audio", "no"),
        ] {
            player.option(name, value);
        }
        match wid {
            Some(mut wid) => {
                #[cfg(windows)]
                {
                    player.option("vo", "gpu-next");
                    player.option("gpu-context", "d3d11");
                }
                player.option("video-sync", "display-resample");
                let name = c"wid".as_ptr();
                let data = (&raw mut wid).cast();
                player.check(unsafe {
                    (player.api.set_option)(player.handle, name, FORMAT_INT64, data)
                })?;
            }
            None => {
                player.option("vo", "null");
                player.option("ao", "null");
            }
        }
        player.check(unsafe { (player.api.initialize)(player.handle) })?;
        for (name, format) in [
            (c"time-pos", FORMAT_DOUBLE),
            (c"duration", FORMAT_DOUBLE),
            (c"pause", FORMAT_FLAG),
            (c"paused-for-cache", FORMAT_FLAG),
            (c"track-list", FORMAT_STRING),
            (c"video-params", FORMAT_STRING),
        ] {
            player
                .check(unsafe { (player.api.observe)(player.handle, 0, name.as_ptr(), format) })?;
        }
        Ok(player)
    }

    pub fn load(&self, media: &Media) -> Result<(), PlayerError> {
        self.command(&["change-list", "http-header-fields", "clr", ""])?;
        self.set_str("user-agent", "Lumen")?;
        for (name, value) in &media.headers {
            if (name.clone() + value).contains(['\r', '\n']) {
                continue;
            }
            if name.eq_ignore_ascii_case("user-agent") {
                self.set_str("user-agent", value)?;
            } else {
                self.command(&[
                    "change-list",
                    "http-header-fields",
                    "append",
                    &format!("{name}: {value}"),
                ])?;
            }
        }
        let start = if media.start > 0.0 {
            format!("+{:.3}", media.start)
        } else {
            "none".into()
        };
        self.set_str("start", &start)?;
        self.set_flag("pause", false)?;
        self.command(&["loadfile", &media.url])
    }

    pub fn stop(&self) {
        let _ = self.command_async(0, &["stop"]);
    }

    pub fn seek(&self, seconds: f64) {
        let _ = self.command(&["seek", &format!("{seconds:.3}"), "absolute"]);
    }

    /// Vybere stopu, `None` ji vypne.
    pub fn select(&self, kind: TrackKind, id: Option<i64>) {
        let name = match kind {
            TrackKind::Audio => "aid",
            TrackKind::Subtitle => "sid",
        };
        let _ = self.set_str(name, &id.map_or("no".into(), |id| id.to_string()));
    }

    /// Přidá titulky ze souboru nebo adresy a rovnou je zapne.
    pub fn add_subtitles(&self, url: &str, title: &str, lang: &str) -> Result<(), PlayerError> {
        self.command_async(ADD_SUBTITLES, &["sub-add", url, "select", title, lang])
    }

    pub fn command(&self, args: &[&str]) -> Result<(), PlayerError> {
        self.run(args, |pointers| unsafe {
            (self.api.command)(self.handle, pointers)
        })
    }

    /// Nečeká na výsledek, takže síť nezdrží rozhraní.
    fn command_async(&self, id: u64, args: &[&str]) -> Result<(), PlayerError> {
        self.run(args, |pointers| unsafe {
            (self.api.command_async)(self.handle, id, pointers)
        })
    }

    fn run(
        &self,
        args: &[&str],
        call: impl FnOnce(*mut *const c_char) -> c_int,
    ) -> Result<(), PlayerError> {
        let args = args
            .iter()
            .map(|arg| c_string(arg))
            .collect::<Result<Vec<_>, _>>()?;
        let mut pointers: Vec<_> = args.iter().map(|arg| arg.as_ptr()).collect();
        pointers.push(ptr::null());
        self.check(call(pointers.as_mut_ptr()))
    }

    /// Hodnota vlastnosti mpv jako text, `None` když teď není k dispozici.
    pub fn get(&self, name: &str) -> Option<String> {
        let name = CString::new(name).ok()?;
        unsafe {
            let value = (self.api.get_property_string)(self.handle, name.as_ptr());
            if value.is_null() {
                return None;
            }
            let text = CStr::from_ptr(value).to_string_lossy().into_owned();
            (self.api.free)(value.cast());
            Some(text)
        }
    }

    pub fn set_str(&self, name: &str, value: &str) -> Result<(), PlayerError> {
        let value = c_string(value)?;
        let mut pointer = value.as_ptr();
        self.set(name, FORMAT_STRING, (&raw mut pointer).cast())
    }

    pub fn set_flag(&self, name: &str, value: bool) -> Result<(), PlayerError> {
        let mut value = c_int::from(value);
        self.set(name, FORMAT_FLAG, (&raw mut value).cast())
    }

    pub fn set_f64(&self, name: &str, mut value: f64) -> Result<(), PlayerError> {
        self.set(name, FORMAT_DOUBLE, (&raw mut value).cast())
    }

    /// Vybere všechny čekající události, nikdy neblokuje.
    pub fn poll(&self) -> Vec<Event> {
        let mut events = Vec::new();
        loop {
            let event = unsafe { &*(self.api.wait_event)(self.handle, 0.0) };
            match event.id {
                EVENT_NONE => return events,
                EVENT_FILE_LOADED => {
                    // Hlavičky patří jen serveru s videem, titulky mohou být odjinud.
                    let _ = self.command(&["change-list", "http-header-fields", "clr", ""]);
                    events.push(Event::Loaded);
                }
                EVENT_COMMAND_REPLY if event.userdata == ADD_SUBTITLES && event.error < 0 => {
                    events.push(Event::SubtitlesFailed);
                }
                EVENT_END_FILE => {
                    let end = unsafe { &*event.data.cast::<RawEndFile>() };
                    match end.reason {
                        END_EOF => events.push(Event::Ended),
                        END_ERROR => events.push(Event::Failed(self.message(end.error))),
                        _ => {}
                    }
                }
                EVENT_PROPERTY_CHANGE => {
                    let property = unsafe { &*event.data.cast::<RawProperty>() };
                    events.extend(unsafe { read_property(property) });
                }
                _ => {}
            }
        }
    }

    fn option(&self, name: &str, value: &str) {
        if let (Ok(name), Ok(value)) = (CString::new(name), CString::new(value)) {
            unsafe { (self.api.set_option_string)(self.handle, name.as_ptr(), value.as_ptr()) };
        }
    }

    fn set(&self, name: &str, format: c_int, data: *mut c_void) -> Result<(), PlayerError> {
        let name = c_string(name)?;
        self.check(unsafe { (self.api.set_property)(self.handle, name.as_ptr(), format, data) })
    }

    fn check(&self, code: c_int) -> Result<(), PlayerError> {
        if code < 0 {
            Err(PlayerError::Mpv(self.message(code)))
        } else {
            Ok(())
        }
    }

    fn message(&self, code: c_int) -> String {
        unsafe { CStr::from_ptr((self.api.error_string)(code)) }
            .to_string_lossy()
            .into_owned()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe { (self.api.destroy)(self.handle) };
    }
}

fn c_string(text: &str) -> Result<CString, PlayerError> {
    CString::new(text).map_err(|_| PlayerError::Mpv("neplatný text".into()))
}

unsafe fn read_property(property: &RawProperty) -> Option<Event> {
    let name = unsafe { CStr::from_ptr(property.name) }.to_str().ok()?;
    if property.data.is_null() {
        return None;
    }
    let number = || unsafe { *property.data.cast::<f64>() };
    let flag = || unsafe { *property.data.cast::<c_int>() } != 0;
    let json = || {
        let text = unsafe { CStr::from_ptr(*property.data.cast::<*const c_char>()) };
        serde_json::from_slice::<Value>(text.to_bytes()).ok()
    };
    match (name, property.format) {
        ("time-pos", FORMAT_DOUBLE) => Some(Event::Position(number())),
        ("duration", FORMAT_DOUBLE) => Some(Event::Duration(number())),
        ("pause", FORMAT_FLAG) => Some(Event::Paused(flag())),
        ("paused-for-cache", FORMAT_FLAG) => Some(Event::Buffering(flag())),
        ("track-list", FORMAT_STRING) => Some(Event::Tracks(tracks(&json()?))),
        ("video-params", FORMAT_STRING) => Some(Event::Hdr(is_hdr(&json()?))),
        _ => None,
    }
}

fn tracks(list: &Value) -> Vec<Track> {
    let text = |track: &Value, key: &str| track[key].as_str().unwrap_or_default().to_owned();
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|track| {
            let kind = match track["type"].as_str()? {
                "audio" => TrackKind::Audio,
                "sub" => TrackKind::Subtitle,
                _ => return None,
            };
            Some(Track {
                id: track["id"].as_i64()?,
                kind,
                title: text(track, "title"),
                lang: text(track, "lang"),
                selected: track["selected"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

/// Pozná HDR z vlastnosti mpv `video-params`.
pub fn is_hdr(params: &Value) -> bool {
    matches!(params["gamma"].as_str(), Some("pq" | "hlg"))
        || params["colormatrix"].as_str() == Some("dolbyvision")
        || params["sig-peak"].as_f64().is_some_and(|peak| peak > 1.5)
}
