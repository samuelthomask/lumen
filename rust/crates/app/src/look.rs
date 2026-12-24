//! Vzhled: barvy, velikosti, animace a ovládání přehrávače. Ukládá se po jednotlivých volbách.

use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, TimerMode};

use crate::lumen::Lumen;
use crate::{Look, zoom};

/// Název, výchozí hodnota, nejmenší a největší povolená.
const CHOICES: [(&str, i32, i32, i32); 8] = [
    ("style", 0, 0, 3),
    ("accent", 1, 0, 7),
    ("ambient", 1, 0, 1),
    ("motion", 1, 0, 1),
    ("size", 100, 60, 160),
    ("hud-size", 100, 60, 160),
    ("hud-clear", 65, 0, 95),
    ("hud-hide", 1000, 500, 5000),
];

/// Velikost se změní až po posledním kliknutí, jinak by tlačítko ujíždělo pod myší.
const RESIZE_AFTER: Duration = Duration::from_millis(600);

/// Hodnoty musí jít v pořadí `CHOICES`.
fn look(value: impl Fn(usize) -> Option<i32>) -> Look {
    let get = |index: usize| {
        let (_, usual, least, most) = CHOICES[index];
        value(index).map_or(usual, |value| value.clamp(least, most))
    };
    Look {
        style: get(0),
        accent: get(1),
        ambient: get(2) != 0,
        motion: get(3) != 0,
        size: get(4),
        hud_size: get(5),
        hud_clear: get(6),
        hud_hide: get(7),
    }
}

impl Lumen {
    pub fn load_look(self: &Rc<Self>) {
        let look = look(|index| {
            let name = format!("look.{}", CHOICES[index].0);
            self.saved(self.store.borrow().setting(&name))
                .flatten()?
                .parse()
                .ok()
        });
        self.app(|app| app.set_look(look));
        self.resize_soon();
    }

    pub fn set_look(self: &Rc<Self>, name: &str, value: i32) {
        if CHOICES.iter().any(|choice| choice.0 == name) {
            let name = format!("look.{name}");
            self.saved(self.store.borrow().set_setting(&name, &value.to_string()));
            self.load_look();
        }
    }

    pub fn reset_look(self: &Rc<Self>) {
        for (name, usual, ..) in CHOICES {
            let name = format!("look.{name}");
            self.saved(self.store.borrow().set_setting(&name, &usual.to_string()));
        }
        self.load_look();
    }

    fn resize_soon(&self) {
        let ui = self.ui.clone();
        self.resize
            .start(TimerMode::SingleShot, RESIZE_AFTER, move || {
                if let Some(ui) = ui.upgrade() {
                    zoom::apply(&ui);
                }
            });
    }

    /// Přehrávač má vlastní velikost, po změně stránky se proto měřítko srovná.
    pub fn resize_now(&self) {
        if let Some(ui) = self.ui.upgrade() {
            zoom::apply(&ui);
        }
    }

    fn with_window(&self, f: impl FnOnce(&slint::winit_030::winit::window::Window)) {
        use slint::winit_030::WinitWindowAccessor;
        if let Some(ui) = self.ui.upgrade() {
            ui.window().with_winit_window(|window| f(window));
        }
    }

    pub fn drag_window(&self) {
        self.with_window(|window| {
            let _ = window.drag_window();
        });
    }

    pub fn minimize_window(&self) {
        self.with_window(|window| window.set_minimized(true));
    }

    pub fn maximize_window(&self) {
        self.with_window(|window| window.set_maximized(!window.is_maximized()));
    }

    pub fn show_cursor(&self, on: bool) {
        self.with_window(|window| window.set_cursor_visible(on));
    }
}

#[cfg(test)]
mod tests {
    use super::look;

    #[test]
    fn wrong_values_are_kept_in_range() {
        let usual = look(|_| None);
        assert_eq!((usual.size, usual.hud_clear, usual.motion), (100, 65, true));
        let wild = look(|_| Some(9999));
        assert_eq!((wild.style, wild.accent, wild.size), (3, 7, 160));
        let low = look(|_| Some(-5));
        assert_eq!((low.style, low.size, low.hud_hide), (0, 60, 500));
    }
}
