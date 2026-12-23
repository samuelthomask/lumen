//! Zvětšuje celé rozhraní podle okna, aby bylo na velké obrazovce čitelné.

use slint::platform::WindowEvent;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit};
use slint::{ComponentHandle, Timer};

use crate::Main;

/// Okno, pro které je rozhraní navržené (v bodech).
const DESIGN: (f32, f32) = (1440.0, 810.0);
const LARGEST: f32 = 3.0;

fn zoom(width: f32, height: f32) -> f32 {
    (width / DESIGN.0)
        .min(height / DESIGN.1)
        .clamp(1.0, LARGEST)
}

pub fn follow_window(ui: &Main) {
    let weak = ui.as_weak();
    ui.window().on_winit_window_event(move |_, event| {
        if matches!(
            event,
            winit::event::WindowEvent::Resized(_)
                | winit::event::WindowEvent::ScaleFactorChanged { .. }
        ) {
            // Až poté, co si událost zpracuje Slint.
            let weak = weak.clone();
            Timer::single_shot(std::time::Duration::ZERO, move || {
                if let Some(ui) = weak.upgrade() {
                    apply(&ui);
                }
            });
        }
        EventResult::Propagate
    });
}

fn apply(ui: &Main) {
    let window = ui.window();
    let Some(system) = window.with_winit_window(|window| window.scale_factor() as f32) else {
        return;
    };
    let size = window.size();
    if size.width == 0 || size.height == 0 {
        return;
    }
    let zoom = zoom(size.width as f32 / system, size.height as f32 / system);
    let scale_factor = system * zoom;
    if (window.scale_factor() - scale_factor).abs() < 0.01 {
        return;
    }
    ui.set_zoom(zoom);
    let _ = window.dispatch_event_with_result(WindowEvent::ScaleFactorChanged { scale_factor });
    let _ = window.dispatch_event_with_result(WindowEvent::Resized {
        size: size.to_logical(scale_factor),
    });
}

#[cfg(test)]
mod tests {
    use super::zoom;

    #[test]
    fn grows_only_with_the_window() {
        assert_eq!(zoom(1280.0, 800.0), 1.0);
        assert_eq!(zoom(960.0, 600.0), 1.0);
        assert!((zoom(1920.0, 1080.0) - 1.333).abs() < 0.01);
        assert!((zoom(3840.0, 2160.0) - 2.667).abs() < 0.01);
        assert_eq!(zoom(3440.0, 810.0), 1.0);
    }
}
