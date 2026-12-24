//! Okno pro mpv. Leží přesně pod hlavním oknem, které je při přehrávání průhledné.

use std::cell::Cell;
use std::ptr::{null, null_mut};
use std::rc::Rc;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BLACK_BRUSH, ClientToScreen, CreateRoundRectRgn, GetMonitorInfoW, GetStockObject,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, SetWindowRgn,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, IsIconic, IsZoomed,
    RegisterClassW, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow,
    WM_WINDOWPOSCHANGED, WNDCLASSW, WS_CLIPCHILDREN, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

/// Zaoblení hlavního okna v bodech, stejné jako `corner` v main.slint.
const CORNER: f32 = 24.0;

struct Shared {
    main: HWND,
    video: HWND,
    visible: Cell<bool>,
    /// Šířka, výška a zaoblení, na které je okno teď oříznuté.
    shape: Cell<(i32, i32, i32)>,
}

impl Shared {
    fn follow(&self) {
        if !self.visible.get() || unsafe { IsIconic(self.main) } != 0 {
            unsafe { ShowWindow(self.video, SW_HIDE) };
            return;
        }
        let mut area = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let mut origin = POINT { x: 0, y: 0 };
        unsafe {
            GetClientRect(self.main, &mut area);
            ClientToScreen(self.main, &mut origin);
            // Druhý parametr řadí okno s videem hned pod hlavní okno.
            SetWindowPos(
                self.video,
                self.main,
                origin.x,
                origin.y,
                area.right,
                area.bottom,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        self.round(origin, area.right, area.bottom);
    }

    /// Ořízne video podle rohů hlavního okna. Přes celou obrazovku je bez ořezu,
    /// aby ho Windows mohly posílat rovnou na monitor.
    fn round(&self, origin: POINT, width: i32, height: i32) {
        unsafe {
            let mut monitor: MONITORINFO = std::mem::zeroed();
            monitor.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(
                MonitorFromWindow(self.main, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            );
            let screen = monitor.rcMonitor;
            let full = (origin.x, origin.y, width, height)
                == (
                    screen.left,
                    screen.top,
                    screen.right - screen.left,
                    screen.bottom - screen.top,
                );
            let corner = if full || IsZoomed(self.main) != 0 {
                0
            } else {
                (CORNER * GetDpiForWindow(self.main) as f32 / 96.0) as i32
            };
            let shape = if corner == 0 {
                (0, 0, 0)
            } else {
                (width, height, corner)
            };
            if self.shape.replace(shape) == shape {
                return;
            }
            // Oblast po předání patří systému. Pravý a dolní okraj do ní nepatří.
            let region = if corner == 0 {
                null_mut()
            } else {
                CreateRoundRectRgn(0, 0, width + 1, height + 1, corner * 2, corner * 2)
            };
            SetWindowRgn(self.video, region, 1);
        }
    }
}

pub struct VideoWindow {
    shared: Rc<Shared>,
}

const SUBCLASS: usize = 1;

impl VideoWindow {
    /// `main` je HWND hlavního okna.
    pub fn attach(main: isize) -> Option<Self> {
        let main = main as HWND;
        let class: Vec<u16> = "LumenVideo\0".encode_utf16().collect();
        let video = unsafe {
            let instance = GetModuleHandleW(null());
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: instance,
                hbrBackground: GetStockObject(BLACK_BRUSH),
                lpszClassName: class.as_ptr(),
                style: 0,
                cbClsExtra: 0,
                cbWndExtra: 0,
                hIcon: null_mut(),
                hCursor: null_mut(),
                lpszMenuName: null(),
            });
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class.as_ptr(),
                null(),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                16,
                16,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        if video.is_null() {
            return None;
        }
        let shared = Rc::new(Shared {
            main,
            video,
            visible: Cell::new(false),
            shape: Cell::default(),
        });
        // `shared` žije déle než subclass: Drop ho nejdřív odpojí.
        unsafe {
            SetWindowSubclass(
                main,
                Some(on_message),
                SUBCLASS,
                Rc::as_ptr(&shared) as usize,
            )
        };
        Some(Self { shared })
    }

    /// Hodnota pro volbu mpv `wid`.
    pub fn id(&self) -> i64 {
        self.shared.video as i64
    }

    pub fn show(&self) {
        self.shared.visible.set(true);
        self.shared.follow();
    }

    pub fn hide(&self) {
        self.shared.visible.set(false);
        self.shared.follow();
    }
}

impl Drop for VideoWindow {
    fn drop(&mut self) {
        unsafe {
            RemoveWindowSubclass(self.shared.main, Some(on_message), SUBCLASS);
            DestroyWindow(self.shared.video);
        }
    }
}

unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    let result = unsafe { DefSubclassProc(window, message, wparam, lparam) };
    if message == WM_WINDOWPOSCHANGED {
        unsafe { &*(data as *const Shared) }.follow();
    }
    result
}

/// Při přehrávání nenechá zhasnout obrazovku.
pub fn keep_display_on(on: bool) {
    let flags = if on {
        ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    unsafe { SetThreadExecutionState(flags) };
}
