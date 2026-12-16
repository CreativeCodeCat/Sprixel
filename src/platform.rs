//! The platform layer: window, input events, timing and file dialogs.
//! This is the only module that uses the windowing library (`minifb`)
//! and the dialog library (`rfd`).

#[derive(Default)]
pub struct Input {
    /// Pointer position in logical UI units.
    pub mx: i32,
    pub my: i32,
    /// Pointer position in physical pixels, corrected for the cursor hotspot.
    pub pmx: i32,
    pub pmy: i32,
    /// Pointer position as reported by the window.
    pub raw_mx: i32,
    pub raw_my: i32,
    /// Left, right, middle.
    pub down: [bool; 3],
    pub pressed: [bool; 3],
    pub double: bool,
    pub wheel: f32,
    pub keys: Vec<Key>,
    pub chars: Vec<char>,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub space: bool,
    /// Set once a widget has claimed this frame's mouse press.
    pub used: bool,
}

impl Input {
    pub(crate) fn any_press(&self) -> bool {
        self.pressed.iter().any(|&p| p)
    }
}

pub use minifb::{CursorStyle, Key};

use crate::cursor::Hotspots;
use minifb::{InputCallback, KeyRepeat, MouseButton, MouseMode, ScaleMode, Window, WindowOptions};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

/// Collects typed characters for text fields.
struct CharSink(Rc<RefCell<Vec<char>>>);

impl InputCallback for CharSink {
    fn add_char(&mut self, uni_char: u32) {
        if let Some(ch) = char::from_u32(uni_char) {
            self.0.borrow_mut().push(ch);
        }
    }
}

/// The application window and its input state between frames.
pub struct Platform {
    window: Window,
    chars: Rc<RefCell<Vec<char>>>,
    start: Instant,
    last: Instant,
    prev_down: [bool; 3],
    last_click: Option<(f64, i32, i32)>,
    title: String,
    cursor: CursorStyle,
    /// Cursor hotspot offsets (see cursor.rs).
    pub hot: Hotspots,
}

impl Platform {
    pub fn new(w: usize, h: usize) -> Self {
        let mut window = Window::new(
            "Sprixel",
            w,
            h,
            WindowOptions { resize: true, scale_mode: ScaleMode::UpperLeft, ..WindowOptions::default() },
        )
        .expect("Could not create the Sprixel window");
        window.set_target_fps(60);
        window.set_key_repeat_delay(0.35);
        window.set_key_repeat_rate(0.04);
        let chars = Rc::new(RefCell::new(Vec::new()));
        window.set_input_callback(Box::new(CharSink(chars.clone())));
        let now = Instant::now();
        Self {
            window,
            chars,
            start: now,
            last: now,
            prev_down: [false; 3],
            last_click: None,
            title: String::new(),
            cursor: CursorStyle::Arrow,
            hot: Hotspots::detect(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.window.is_open()
    }

    /// Window size in physical pixels (at least 1×1).
    pub fn size(&self) -> (usize, usize) {
        let (w, h) = self.window.get_size();
        (w.max(1), h.max(1))
    }

    /// Reads this frame's input. `scale` is the UI scale used to convert
    /// physical pixels to UI units. Returns the input, seconds since start
    /// and milliseconds since the previous call.
    pub fn poll(&mut self, scale: f32) -> (Input, f64, f64) {
        let now = Instant::now();
        let dt_ms = now.duration_since(self.last).as_secs_f64() * 1000.0;
        self.last = now;
        let t = now.duration_since(self.start).as_secs_f64();
        let window = &self.window;

        let (raw_mx, raw_my) =
            window.get_mouse_pos(MouseMode::Pass).map(|(x, y)| (x as i32, y as i32)).unwrap_or((-1, -1));
        // Point where the visible cursor actually points (see cursor.rs).
        let (hx, hy) = self.hot.get(self.cursor);
        let (pmx, pmy) = (raw_mx + hx, raw_my + hy);
        let (mx, my) = ((pmx as f32 / scale).floor() as i32, (pmy as f32 / scale).floor() as i32);
        let down = [
            window.get_mouse_down(MouseButton::Left),
            window.get_mouse_down(MouseButton::Right),
            window.get_mouse_down(MouseButton::Middle),
        ];
        let pressed = [0, 1, 2].map(|i| down[i] && !self.prev_down[i]);
        self.prev_down = down;
        let mut double = false;
        if pressed[0] {
            match self.last_click {
                Some((lt, lx, ly)) if t - lt < 0.4 && (lx - mx).abs() < 5 && (ly - my).abs() < 5 => {
                    double = true;
                    self.last_click = None;
                }
                _ => self.last_click = Some((t, mx, my)),
            }
        }
        let key = |k| window.is_key_down(k);
        let input = Input {
            mx,
            my,
            pmx,
            pmy,
            raw_mx,
            raw_my,
            down,
            pressed,
            double,
            wheel: window.get_scroll_wheel().map(|(_, y)| y).unwrap_or(0.0),
            keys: window.get_keys_pressed(KeyRepeat::Yes),
            chars: std::mem::take(&mut *self.chars.borrow_mut()),
            ctrl: key(Key::LeftCtrl) || key(Key::RightCtrl),
            shift: key(Key::LeftShift) || key(Key::RightShift),
            alt: key(Key::LeftAlt) || key(Key::RightAlt),
            space: key(Key::Space),
            used: false,
        };
        (input, t, dt_ms)
    }

    pub fn present(&mut self, buf: &[u32], w: usize, h: usize) {
        self.window.update_with_buffer(buf, w, h).expect("Window update failed");
    }

    pub fn set_title(&mut self, title: &str) {
        if title != self.title {
            self.window.set_title(title);
            self.title = title.to_string();
        }
    }

    pub fn set_cursor(&mut self, cursor: CursorStyle) {
        if cursor != self.cursor {
            self.window.set_cursor_style(cursor);
            self.cursor = cursor;
        }
    }
}

/// Native "open file" dialog; `filters` are (name, extensions) pairs.
pub fn open_file_dialog(title: &str, filters: &[(&str, &[&str])]) -> Option<PathBuf> {
    let mut d = rfd::FileDialog::new().set_title(title);
    for (name, exts) in filters {
        d = d.add_filter(*name, exts);
    }
    d.pick_file()
}

/// Native "save file" dialog, suggesting `file_name`.
pub fn save_file_dialog(title: &str, filters: &[(&str, &[&str])], file_name: &str) -> Option<PathBuf> {
    let mut d = rfd::FileDialog::new().set_title(title);
    for (name, exts) in filters {
        d = d.add_filter(*name, exts);
    }
    d.set_file_name(file_name).save_file()
}
