//! Zapne HDR ve Windows jen po dobu HDR videa na celé obrazovce a pak ho vrátí.

use std::fs;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::null_mut;

use windows_sys::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE,
    DISPLAYCONFIG_SOURCE_DEVICE_NAME, DisplayConfigGetDeviceInfo, DisplayConfigSetDeviceInfo,
    GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows_sys::Win32::Foundation::{HWND, LUID};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromWindow,
};

#[derive(Clone, Copy)]
struct Target {
    adapter: LUID,
    id: u32,
}

/// Drží si, jestli HDR zapnula tato aplikace. HDR zapnuté uživatelem nechává být.
pub struct HdrSwitch {
    marker: PathBuf,
    active: Option<Target>,
}

impl HdrSwitch {
    /// `marker` je soubor, který po pádu řekne, na kterém displeji HDR vypnout.
    pub fn new(marker: PathBuf) -> Self {
        let switch = Self {
            marker,
            active: None,
        };
        switch.recover_after_crash();
        switch
    }

    pub fn update(&mut self, window: isize, fullscreen: bool, hdr_video: bool) {
        match (fullscreen && hdr_video, self.active) {
            (true, None) => self.turn_on(window as HWND),
            (false, Some(_)) => self.restore(),
            _ => {}
        }
    }

    pub fn restore(&mut self) {
        if let Some(target) = self.active.take() {
            set(target, false);
            let _ = fs::remove_file(&self.marker);
        }
    }

    fn turn_on(&mut self, window: HWND) {
        let Some(target) = find_target(window) else {
            return;
        };
        if state(target) != Some((true, false)) {
            return;
        }
        // Nejdřív zapsat, teprve pak přepnout, aby se to po pádu dalo vrátit.
        let note = format!(
            "{} {} {}",
            target.adapter.LowPart, target.adapter.HighPart, target.id
        );
        if fs::write(&self.marker, note).is_err() {
            return;
        }
        if set(target, true) {
            self.active = Some(target);
        } else {
            let _ = fs::remove_file(&self.marker);
        }
    }

    fn recover_after_crash(&self) {
        let Ok(note) = fs::read_to_string(&self.marker) else {
            return;
        };
        let mut parts = note.split_whitespace();
        let mut next = || parts.next();
        let target = (|| {
            Some(Target {
                adapter: LUID {
                    LowPart: next()?.parse().ok()?,
                    HighPart: next()?.parse().ok()?,
                },
                id: next()?.parse().ok()?,
            })
        })();
        if let Some(target) = target
            && matches!(state(target), Some((_, true)))
        {
            set(target, false);
        }
        let _ = fs::remove_file(&self.marker);
    }
}

impl Drop for HdrSwitch {
    fn drop(&mut self) {
        self.restore();
    }
}

fn find_target(window: HWND) -> Option<Target> {
    unsafe {
        let mut monitor: MONITORINFOEXW = zeroed();
        monitor.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let handle = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(handle, (&raw mut monitor).cast()) == 0 {
            return None;
        }
        let (mut path_count, mut mode_count) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count) != 0
        {
            return None;
        }
        let mut paths = vec![zeroed::<DISPLAYCONFIG_PATH_INFO>(); path_count as usize];
        let mut modes = vec![zeroed::<DISPLAYCONFIG_MODE_INFO>(); mode_count as usize];
        let result = QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            null_mut(),
        );
        if result != 0 {
            return None;
        }
        paths.iter().take(path_count as usize).find_map(|path| {
            let mut name: DISPLAYCONFIG_SOURCE_DEVICE_NAME = zeroed();
            name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            name.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            name.header.adapterId = path.sourceInfo.adapterId;
            name.header.id = path.sourceInfo.id;
            let found = DisplayConfigGetDeviceInfo(&mut name.header) == 0
                && name.viewGdiDeviceName == monitor.szDevice;
            found.then_some(Target {
                adapter: path.targetInfo.adapterId,
                id: path.targetInfo.id,
            })
        })
    }
}

/// (displej HDR umí, HDR je zapnuté)
fn state(target: Target) -> Option<(bool, bool)> {
    unsafe {
        let mut info: DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO = zeroed();
        info.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
        info.header.size = size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32;
        info.header.adapterId = target.adapter;
        info.header.id = target.id;
        if DisplayConfigGetDeviceInfo(&mut info.header) != 0 {
            return None;
        }
        let bits = info.Anonymous.value;
        Some((bits & 1 != 0, bits & 2 != 0))
    }
}

fn set(target: Target, on: bool) -> bool {
    unsafe {
        let mut request: DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE = zeroed();
        request.header.r#type = DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE;
        request.header.size = size_of::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>() as u32;
        request.header.adapterId = target.adapter;
        request.header.id = target.id;
        request.Anonymous.value = u32::from(on);
        DisplayConfigSetDeviceInfo(&request.header) == 0
    }
}
