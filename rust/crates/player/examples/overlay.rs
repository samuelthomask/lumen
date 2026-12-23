//! Zkouška na skutečných Windows: je přes průhledné okno vidět video a leží ovládání nad ním?
//! Přečte barvy z obrazovky a skončí chybou, když nesedí.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    windows::run();
}

#[cfg(windows)]
mod windows {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    use lumen_player::{Event, Media, Player, VideoWindow};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use slint::{ComponentHandle, PhysicalPosition, Timer, TimerMode};
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, GetDC, GetPixel};

    slint::slint! {
        #[edition = "1.19"]
        export component Probe inherits Window {
            in property <bool> playing;
            preferred-width: 600px;
            preferred-height: 400px;
            background: playing ? transparent : #0000ff;
            Rectangle { x: 0; y: 0; width: 100px; height: 100px; background: #00ff00; }
        }
    }

    /// Barva obrazovky na místě v okně: (červená, zelená, modrá).
    fn color(window: isize, x: i32, y: i32) -> (u8, u8, u8) {
        let mut point = POINT { x, y };
        let value = unsafe {
            ClientToScreen(window as _, &mut point);
            GetPixel(GetDC(std::ptr::null_mut()), point.x, point.y)
        };
        (value as u8, (value >> 8) as u8, (value >> 16) as u8)
    }

    pub fn run() {
        // Stroj na GitHubu nemá grafickou kartu.
        unsafe { std::env::set_var("SLINT_WGPU_CPU", "1") };
        let mut settings = slint::wgpu_30::WGPUSettings::default();
        settings.backends = slint::wgpu_30::wgpu::Backends::DX12;
        slint::BackendSelector::new()
            .renderer_name("femtovg-wgpu".into())
            .require_wgpu_30(slint::wgpu_30::WGPUConfiguration::Automatic(settings))
            .select()
            .unwrap();
        let probe = Probe::new().unwrap();
        probe.show().unwrap();
        let state = Rc::new(RefCell::new(None));
        let mut step = 0;
        let timer = Timer::default();
        let weak = probe.as_weak();
        timer.start(TimerMode::Repeated, Duration::from_millis(250), move || {
            let probe = weak.unwrap();
            let handle = probe.window().window_handle();
            let RawWindowHandle::Win32(raw) = handle.window_handle().unwrap().as_raw() else {
                panic!("není Win32")
            };
            let window = raw.hwnd.get();
            step += 1;
            if step == 4 {
                let video = VideoWindow::attach(window).unwrap();
                let player = Player::new(Some(video.id())).unwrap();
                player
                    .load(&Media {
                        url: "av://lavfi:color=c=red:s=640x400".into(),
                        ..Default::default()
                    })
                    .unwrap();
                video.show();
                probe.set_playing(true);
                *state.borrow_mut() = Some((player, video));
            }
            if let Some((player, _)) = &*state.borrow() {
                for event in player.poll() {
                    if !matches!(event, Event::Position(_)) {
                        println!("{event:?}");
                    }
                }
            }
            if step == 40 {
                probe.window().set_position(PhysicalPosition::new(180, 140));
            }
            if step == 36 || step == 50 {
                let controls = color(window, 50, 50);
                let video = color(window, 300, 250);
                println!("::notice::krok {step}: ovládání {controls:?}, video {video:?}");
                let ok = controls.1 > 200
                    && controls.0 < 60
                    && video.0 > 200
                    && video.1 < 60
                    && video.2 < 60;
                if !ok {
                    println!("::error::barvy nesedí");
                    std::process::exit(1);
                }
            }
            if step > 50 {
                slint::quit_event_loop().unwrap();
            }
        });
        slint::run_event_loop().unwrap();
    }
}
