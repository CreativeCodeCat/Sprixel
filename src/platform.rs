//! The platform layer: the window, input events, timing and file dialogs.
//! This is the only module that uses the windowing libraries (`winit` and
//! `softbuffer`) and the dialog library (`rfd`).
//!
//! `winit` owns the event loop, so the editor implements [`Program`] and
//! [`run`] calls it once per window per frame (about 60 times a second) with
//! the input gathered since that window's previous frame.

pub use crate::cursor::CursorStyle;

use crate::core::Rect;
use crate::renderer::Canvas;
use std::collections::HashSet;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod gpu;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, Force, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::{CursorIcon, Fullscreen, Icon, ResizeDirection, Window, WindowId};

/// Every key that can be part of a shortcut, with the name shown and saved for it.
const KEY_NAMES: &[(&str, Key)] = &[
    ("A", Key::A),
    ("B", Key::B),
    ("C", Key::C),
    ("D", Key::D),
    ("E", Key::E),
    ("F", Key::F),
    ("G", Key::G),
    ("H", Key::H),
    ("I", Key::I),
    ("J", Key::J),
    ("K", Key::K),
    ("L", Key::L),
    ("M", Key::M),
    ("N", Key::N),
    ("O", Key::O),
    ("P", Key::P),
    ("Q", Key::Q),
    ("R", Key::R),
    ("S", Key::S),
    ("T", Key::T),
    ("U", Key::U),
    ("V", Key::V),
    ("W", Key::W),
    ("X", Key::X),
    ("Y", Key::Y),
    ("Z", Key::Z),
    ("0", Key::Key0),
    ("1", Key::Key1),
    ("2", Key::Key2),
    ("3", Key::Key3),
    ("4", Key::Key4),
    ("5", Key::Key5),
    ("6", Key::Key6),
    ("7", Key::Key7),
    ("8", Key::Key8),
    ("9", Key::Key9),
    ("F1", Key::F1),
    ("F2", Key::F2),
    ("F3", Key::F3),
    ("F11", Key::F11),
    ("Tab", Key::Tab),
    ("Enter", Key::Enter),
    ("Escape", Key::Escape),
    ("Space", Key::Space),
    ("Backspace", Key::Backspace),
    ("Delete", Key::Delete),
    ("Home", Key::Home),
    ("End", Key::End),
    ("PageUp", Key::PageUp),
    ("PageDown", Key::PageDown),
    ("Left", Key::Left),
    ("Right", Key::Right),
    ("Up", Key::Up),
    ("Down", Key::Down),
    ("Comma", Key::Comma),
    ("Period", Key::Period),
    ("Equal", Key::Equal),
    ("Minus", Key::Minus),
    ("LeftBracket", Key::LeftBracket),
    ("RightBracket", Key::RightBracket),
    ("Backquote", Key::Backquote),
];

impl Key {
    /// The name a shortcut shows and saves this key as.
    pub fn name(self) -> Option<&'static str> {
        KEY_NAMES.iter().find(|(_, k)| *k == self).map(|(n, _)| *n)
    }
}

/// A key with the modifiers held with it: a shortcut such as Ctrl+Shift+Z.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Chord {
    pub key: Key,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Chord {
    /// A chord with the given key and modifiers.
    pub const fn new(key: Key, ctrl: bool, shift: bool, alt: bool) -> Chord {
        Chord { key, ctrl, shift, alt }
    }

    /// The chord as shown and saved: modifiers in the order Ctrl, Alt, Shift, then the key, joined by `+`.
    pub fn text(self) -> String {
        let mut out = String::new();
        if self.ctrl {
            out.push_str("Ctrl+");
        }
        if self.alt {
            out.push_str("Alt+");
        }
        if self.shift {
            out.push_str("Shift+");
        }
        out.push_str(self.key.name().unwrap_or("?"));
        out
    }

    /// The chord as a person reads it in a menu or the shortcut list: punctuation keys by their mark.
    pub fn label(self) -> String {
        let key = match self.key {
            Key::Equal => "=",
            Key::Minus => "-",
            Key::Comma => ",",
            Key::Period => ".",
            Key::LeftBracket => "[",
            Key::RightBracket => "]",
            Key::Backquote => "`",
            k => k.name().unwrap_or("?"),
        };
        let mut out = String::new();
        for (on, m) in [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+")] {
            if on {
                out.push_str(m);
            }
        }
        out.push_str(key);
        out
    }

    /// Reads a chord written as `text` makes it. None for anything else, including a key with no name.
    pub fn parse(text: &str) -> Option<Chord> {
        let mut chord = Chord::new(Key::A, false, false, false);
        let mut parts: Vec<&str> = text.trim().split('+').collect();
        let key = parts.pop()?;
        for modifier in parts {
            match modifier {
                "Ctrl" => chord.ctrl = true,
                "Alt" => chord.alt = true,
                "Shift" => chord.shift = true,
                _ => return None,
            }
        }
        chord.key = KEY_NAMES.iter().find(|(n, _)| *n == key)?.1;
        Some(chord)
    }
}

/// How many mouse buttons are tracked: left, right, middle, back and forward (3 and 4, the side buttons).
pub const BUTTONS: usize = 5;

/// One frame's input.
#[derive(Default)]
pub struct Input {
    /// Pointer position in logical UI units (set by the program, which knows
    /// the UI scale).
    pub mx: i32,
    pub my: i32,
    /// Pointer position in physical pixels.
    pub pmx: i32,
    pub pmy: i32,
    /// Held buttons, by index: 0 left, 1 right, 2 middle, 3 back, 4 forward.
    pub down: [bool; BUTTONS],
    /// Buttons pressed since the last frame (even if already released), by the same index.
    pub pressed: [bool; BUTTONS],
    pub double: bool,
    pub wheel: f32,
    /// Keys pressed since the last frame, including key repeats.
    pub keys: Vec<Key>,
    /// Text typed since the last frame.
    pub chars: Vec<char>,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub space: bool,
    /// Whether the key left of 1 (backquote) is held: Quick preview plays while it is.
    pub preview_key: bool,
    /// Set once a widget has claimed this frame's mouse press.
    pub used: bool,
    /// How hard a pen or finger presses, from 0 to 1, while it touches the window. None for a mouse,
    /// and for a touch whose system reports no pressure.
    pub contact_pressure: Option<f32>,
    /// What two fingers did since the last frame, when two are on the window.
    pub touch: Option<TouchGesture>,
    /// Files dropped on the window since the last frame.
    pub dropped: Vec<std::path::PathBuf>,
    /// Where they were dropped, in physical pixels, when the window system says (Wayland does). The
    /// pointer can't be trusted for this: during a drag it may be reported as having left the window.
    pub drop_at: Option<(i32, i32)>,
    /// The pen over this window, when a tablet reports one (Wayland only).
    pub pen: Option<PenInput>,
}

/// What a pen on a tablet is doing over the window: which end it is using, how it leans and turns.
/// winit reports none of this, so only the Wayland tablet protocol fills it in.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
#[cfg_attr(not(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android")))), allow(dead_code))]
pub struct PenInput {
    /// The eraser end is the one in use.
    pub eraser: bool,
    /// How far the pen leans, in degrees, to the right and down.
    pub tilt: (f32, f32),
    /// The pen's turn about its own axis, in degrees, when the tablet reports it.
    pub rotation: Option<f32>,
    /// How hard the tip presses, from 0 to 1, while it touches the tablet; None otherwise.
    pub pressure: Option<f32>,
    /// Whether the barrel button is held.
    pub barrel: bool,
    /// Whether the second barrel button is held.
    pub barrel2: bool,
}

/// What two fingers did since the last frame: where they are, how far the pair moved and how far apart they spread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchGesture {
    /// The midpoint between the two fingers, in physical pixels.
    pub centre: (i32, i32),
    /// How far the midpoint moved, in physical pixels.
    pub pan: (f32, f32),
    /// How much further apart (above 1) or closer (below 1) the fingers are than last frame.
    pub zoom: f32,
}

/// One frame of a two-finger gesture. `prev` is the midpoint and spread of the last frame's pair (None when the
/// pair is new). Returns the gesture, once there is a last frame to compare with, and the state for the next frame.
fn two_finger_step(
    prev: Option<(f32, f32, f32)>,
    a: (f64, f64),
    b: (f64, f64),
) -> (Option<TouchGesture>, Option<(f32, f32, f32)>) {
    let (cx, cy) = (((a.0 + b.0) / 2.0) as f32, ((a.1 + b.1) / 2.0) as f32);
    let spread = (((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt() as f32).max(1.0);
    let gesture = prev.map(|(px, py, pspread)| TouchGesture {
        centre: (cx as i32, cy as i32),
        pan: (cx - px, cy - py),
        zoom: spread / pspread,
    });
    (gesture, Some((cx, cy, spread)))
}

impl Input {
    pub(crate) fn any_press(&self) -> bool {
        self.pressed.iter().any(|&p| p)
    }
}

/// Keys the editor uses, by position on the keyboard (so shortcuts stay in
/// the same place on any layout).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    Key0,
    Key1,
    Key2,
    Key3,
    Key4,
    Key5,
    Key6,
    Key7,
    Key8,
    Key9,
    NumPad0,
    NumPad1,
    NumPadPlus,
    NumPadMinus,
    NumPadEnter,
    F1,
    F2,
    F3,
    F11,
    Escape,
    Enter,
    Tab,
    Backspace,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Left,
    Right,
    Up,
    Down,
    Comma,
    Period,
    Equal,
    Minus,
    LeftBracket,
    RightBracket,
    /// The key left of 1.
    Backquote,
    Space,
    LeftCtrl,
    RightCtrl,
    LeftShift,
    RightShift,
    LeftAlt,
    RightAlt,
}

fn map_key(code: KeyCode) -> Option<Key> {
    use KeyCode as C;
    Some(match code {
        C::KeyA => Key::A,
        C::KeyB => Key::B,
        C::KeyC => Key::C,
        C::KeyD => Key::D,
        C::KeyE => Key::E,
        C::KeyF => Key::F,
        C::KeyG => Key::G,
        C::KeyH => Key::H,
        C::KeyI => Key::I,
        C::KeyJ => Key::J,
        C::KeyK => Key::K,
        C::KeyL => Key::L,
        C::KeyM => Key::M,
        C::KeyN => Key::N,
        C::KeyO => Key::O,
        C::KeyP => Key::P,
        C::KeyQ => Key::Q,
        C::KeyR => Key::R,
        C::KeyS => Key::S,
        C::KeyT => Key::T,
        C::KeyU => Key::U,
        C::KeyV => Key::V,
        C::KeyW => Key::W,
        C::KeyX => Key::X,
        C::KeyY => Key::Y,
        C::KeyZ => Key::Z,
        C::Digit0 => Key::Key0,
        C::Digit1 => Key::Key1,
        C::Digit2 => Key::Key2,
        C::Digit3 => Key::Key3,
        C::Digit4 => Key::Key4,
        C::Digit5 => Key::Key5,
        C::Digit6 => Key::Key6,
        C::Digit7 => Key::Key7,
        C::Digit8 => Key::Key8,
        C::Digit9 => Key::Key9,
        C::Numpad0 => Key::NumPad0,
        C::Numpad1 => Key::NumPad1,
        C::NumpadAdd => Key::NumPadPlus,
        C::NumpadSubtract => Key::NumPadMinus,
        C::NumpadEnter => Key::NumPadEnter,
        C::F1 => Key::F1,
        C::F2 => Key::F2,
        C::F3 => Key::F3,
        C::F11 => Key::F11,
        C::Escape => Key::Escape,
        C::Enter => Key::Enter,
        C::Tab => Key::Tab,
        C::Backspace => Key::Backspace,
        C::Delete => Key::Delete,
        C::Home => Key::Home,
        C::End => Key::End,
        C::PageUp => Key::PageUp,
        C::PageDown => Key::PageDown,
        C::ArrowLeft => Key::Left,
        C::ArrowRight => Key::Right,
        C::ArrowUp => Key::Up,
        C::ArrowDown => Key::Down,
        C::Comma => Key::Comma,
        C::Backquote => Key::Backquote,
        C::Period => Key::Period,
        C::Equal => Key::Equal,
        C::Minus => Key::Minus,
        C::BracketLeft => Key::LeftBracket,
        C::BracketRight => Key::RightBracket,
        C::Space => Key::Space,
        C::ControlLeft => Key::LeftCtrl,
        C::ControlRight => Key::RightCtrl,
        C::ShiftLeft => Key::LeftShift,
        C::ShiftRight => Key::RightShift,
        C::AltLeft => Key::LeftAlt,
        C::AltRight => Key::RightAlt,
        _ => return None,
    })
}

fn cursor_icon(style: CursorStyle) -> CursorIcon {
    match style {
        CursorStyle::Arrow => CursorIcon::Default,
        CursorStyle::Ibeam => CursorIcon::Text,
        CursorStyle::Crosshair => CursorIcon::Crosshair,
        CursorStyle::ClosedHand => CursorIcon::Grabbing,
        CursorStyle::OpenHand => CursorIcon::Grab,
        CursorStyle::ResizeLeftRight => CursorIcon::EwResize,
        CursorStyle::ResizeUpDown => CursorIcon::NsResize,
        CursorStyle::ResizeAll => CursorIcon::Move,
        CursorStyle::ResizeNwSe => CursorIcon::NwseResize,
        CursorStyle::ResizeNeSw => CursorIcon::NeswResize,
    }
}

/// A window edge or corner, for resizing a window without system decorations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    North,
    South,
    East,
    West,
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
}

/// Something the editor asks its window to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowRequest {
    Minimize,
    ToggleMaximize,
    ToggleFullscreen,
    /// Start moving the window with the pressed mouse button.
    DragMove,
    /// Start resizing the window from an edge with the pressed mouse button.
    DragResize(Edge),
    /// Show or hide the system title bar and borders.
    SetDecorations(bool),
    /// Open another editor window.
    OpenWindow,
}

/// What [`Program::frame`] can do with its window.
pub struct Frame<'a> {
    window: &'a Arc<Window>,
    presenter: &'a mut Option<Presenter>,
    title: &'a mut String,
    cursor: &'a mut CursorStyle,
    requests: &'a mut Vec<WindowRequest>,
    exit: &'a mut bool,
}

impl Frame<'_> {
    /// Window size in physical pixels (at least 1×1).
    pub fn size(&self) -> (usize, usize) {
        let s = self.window.inner_size();
        (s.width.max(1) as usize, s.height.max(1) as usize)
    }

    /// Shows the frame drawn on `cv` in the window: on the GPU when there is one, else from the framebuffer.
    pub fn present(&mut self, cv: &mut Canvas) {
        let (w, h) = self.size();
        if (cv.w as usize, cv.h as usize) != (w, h) {
            return;
        }
        if self.window.inner_size().width == 0 || self.window.inner_size().height == 0 {
            return;
        }
        if let Some(Presenter::Gpu(gpu)) = self.presenter {
            if gpu.present(self.window, cv) {
                return;
            }
            eprintln!("sprixel: switching to software presentation");
            // Release the GPU surface before attaching a software surface to the window.
            *self.presenter = None;
        }
        if self.presenter.is_none() {
            match Presenter::software(self.window.clone()) {
                Ok(presenter) => *self.presenter = Some(presenter),
                Err(_) => return,
            }
        }
        let Some(Presenter::Software { surface, .. }) = self.presenter else { return };
        let (Some(nw), Some(nh)) = (NonZeroU32::new(w as u32), NonZeroU32::new(h as u32)) else { return };
        if surface.resize(nw, nh).is_err() {
            return;
        }
        let Ok(mut buffer) = surface.buffer_mut() else { return };
        let buf = cv.buffer();
        if buffer.age() == 0 {
            buffer.copy_from_slice(buf);
        } else if let Some(rect) = changed_rect(buf, &buffer, w, h) {
            for y in rect.y as usize..rect.bottom() as usize {
                let start = y * w + rect.x as usize;
                let end = start + rect.w as usize;
                buffer[start..end].copy_from_slice(&buf[start..end]);
            }
        }
        // Present the whole window so external expose events also repaint it.
        self.window.pre_present_notify();
        let _ = buffer.present();
    }

    pub fn set_title(&mut self, title: &str) {
        if *self.title != title {
            self.window.set_title(title);
            *self.title = title.to_string();
        }
    }

    pub fn set_cursor(&mut self, cursor: CursorStyle) {
        if *self.cursor != cursor {
            self.window.set_cursor(cursor_icon(cursor));
            *self.cursor = cursor;
        }
    }

    pub fn is_maximized(&self) -> bool {
        self.window.is_maximized()
    }

    pub fn is_fullscreen(&self) -> bool {
        self.window.fullscreen().is_some()
    }

    /// Asks the platform to do something with this window after the frame.
    pub fn request(&mut self, r: WindowRequest) {
        self.requests.push(r);
    }

    /// Closes this window after the frame.
    pub fn exit(&mut self) {
        *self.exit = true;
    }
}

/// The smallest rectangle containing every changed pixel. The dimensions
/// describe the current framebuffer; a missing previous frame needs a full upload.
fn changed_rect(current: &[u32], previous: &[u32], w: usize, h: usize) -> Option<Rect> {
    if current.len() != previous.len() {
        return Some(Rect::new(0, 0, w as i32, h as i32));
    }
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    for (y, (row, old)) in current.chunks_exact(w).zip(previous.chunks_exact(w)).enumerate() {
        if row == old {
            continue;
        }
        let first = row.iter().zip(old).position(|(a, b)| a != b).unwrap_or(0);
        let last = row.iter().zip(old).rposition(|(a, b)| a != b).unwrap_or(w - 1);
        left = left.min(first);
        top = top.min(y);
        right = right.max(last + 1);
        bottom = y + 1;
    }
    (right > left && bottom > top)
        .then(|| Rect::new(left as i32, top as i32, (right - left) as i32, (bottom - top) as i32))
}

#[cfg(test)]
mod damage_tests {
    use super::*;

    #[test]
    fn first_and_unchanged_frames() {
        let pixels = [0; 12];
        assert_eq!(changed_rect(&pixels, &[], 4, 3), Some(Rect::new(0, 0, 4, 3)));
        assert_eq!(changed_rect(&pixels, &pixels, 4, 3), None);
    }

    #[test]
    fn damage_spans_changed_pixels_across_rows() {
        let previous = [0; 20];
        let mut current = previous;
        current[7] = 1;
        current[16] = 2;
        assert_eq!(changed_rect(&current, &previous, 5, 4), Some(Rect::new(1, 1, 2, 3)));
        current[19] = 3;
        assert_eq!(changed_rect(&current, &previous, 5, 4), Some(Rect::new(1, 1, 4, 3)));
        assert_eq!(changed_rect(&previous, &current, 5, 4), Some(Rect::new(1, 1, 4, 3)));
    }

    #[test]
    fn single_pixel_at_bottom_right() {
        let previous = [0; 6];
        let mut current = previous;
        current[5] = 1;
        assert_eq!(changed_rect(&current, &previous, 3, 2), Some(Rect::new(2, 1, 1, 1)));
    }
}

/// The program behind the windows. Each window has its own state, which the
/// program keeps in a slot number of its choosing.
pub trait Program {
    /// Creates the state for a new window and returns its slot. `first` is
    /// true for the window opened at startup.
    fn open_window(&mut self, first: bool) -> usize;
    /// One frame for the window in `slot`.
    fn frame(&mut self, slot: usize, f: &mut Frame, input: Input, time: f64, dt_ms: f64);
    /// The user asked to close the window; return true to close it now.
    fn close_requested(&mut self, slot: usize) -> bool;
    /// The window in `slot` has closed; `size` is its last size.
    fn window_closed(&mut self, slot: usize, size: (usize, usize));
    /// How often the windows are drawn and whether presentation waits for the display. Read on every wake-up,
    /// so a change in Preferences takes effect straight away.
    fn pacing(&self) -> Pacing {
        Pacing::default()
    }
}

/// How often windows are drawn. `frames_per_second` of 0 draws as often as the loop allows. `vsync` makes
/// presentation wait for the display's refresh, where the presentation path supports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pacing {
    pub frames_per_second: u32,
    pub vsync: bool,
}

impl Default for Pacing {
    fn default() -> Self {
        Self { frames_per_second: 60, vsync: true }
    }
}

impl Pacing {
    /// The time between frames, or None when drawing is not capped.
    pub fn interval(self) -> Option<Duration> {
        (self.frames_per_second > 0).then(|| Duration::from_secs_f64(1.0 / f64::from(self.frames_per_second)))
    }
}

pub struct WindowOptions {
    pub size: (usize, usize),
    /// System title bar and borders.
    pub decorations: bool,
    /// Window icon as RGBA pixels with its width and height.
    pub icon: Option<(Vec<u8>, u32, u32)>,
}

const DOUBLE_CLICK: f64 = 0.4;

/// Mouse and keyboard state gathered for one window between its frames.
#[derive(Default)]
struct Gathered {
    mouse: (i32, i32),
    down: [bool; BUTTONS],
    pressed: [bool; BUTTONS],
    double: bool,
    wheel: f32,
    keys: Vec<Key>,
    chars: Vec<char>,
    held: HashSet<Key>,
    mods: ModifiersState,
    last_click: Option<(f64, i32, i32)>,
    contact: Option<f32>,
    /// The fingers on the window, by touch id, in the order they went down.
    touches: Vec<(u64, (f64, f64))>,
    /// The pair of fingers' midpoint and spread at the last frame, for a two-finger gesture.
    pinch: Option<(f32, f32, f32)>,
    pen: Option<PenInput>,
    dropped: Vec<std::path::PathBuf>,
    drop_at: Option<(i32, i32)>,
}

/// The pressure of a touch as 0 to 1. A system that reports no pressure gives 0 (or an unusable
/// value), and that is read as no pressure data, so the stroke is not made thinner.
fn contact_pressure(force: Option<Force>) -> Option<f32> {
    let v = force?.normalized() as f32;
    (v.is_finite() && v > 0.0).then(|| v.min(1.0))
}

impl Gathered {
    fn touch_started(&mut self, id: u64, at: (f64, f64), force: Option<Force>) {
        self.touches.push((id, at));
        if self.touches.len() == 1 {
            self.mouse = (at.0 as i32, at.1 as i32);
            self.contact = contact_pressure(force);
            self.down[0] = true;
            self.pressed[0] = true;
        } else {
            // A second finger cancels a pending first-finger press as well as ending an active stroke.
            self.down[0] = false;
            self.pressed[0] = false;
        }
    }

    fn event(&mut self, event: WindowEvent, start: Instant) {
        match event {
            WindowEvent::CursorMoved { position, .. } => self.mouse = (position.x as i32, position.y as i32),
            WindowEvent::CursorLeft { .. } => self.mouse = (-1, -1),
            // A finger or pen on the window acts as the left button. Systems that also send mouse
            // events for it set the same button state twice, which is harmless.
            WindowEvent::Touch(touch) => {
                let at = (touch.location.x, touch.location.y);
                let primary = self.touches.first().is_none_or(|t| t.0 == touch.id);
                match touch.phase {
                    TouchPhase::Started => {
                        self.touch_started(touch.id, at, touch.force);
                    }
                    TouchPhase::Moved => {
                        if let Some(t) = self.touches.iter_mut().find(|t| t.0 == touch.id) {
                            t.1 = at;
                        }
                        if primary {
                            self.mouse = (at.0 as i32, at.1 as i32);
                            self.contact = contact_pressure(touch.force);
                        }
                    }
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        self.touches.retain(|t| t.0 != touch.id);
                        if self.touches.is_empty() {
                            self.down[0] = false;
                            self.contact = None;
                        }
                    }
                }
            }
            WindowEvent::DroppedFile(path) => self.dropped.push(path),
            WindowEvent::MouseInput { state, button, .. } => {
                let i = match button {
                    MouseButton::Left => 0,
                    MouseButton::Right => 1,
                    MouseButton::Middle => 2,
                    MouseButton::Back => 3,
                    MouseButton::Forward => 4,
                    _ => return,
                };
                let pressed = state == ElementState::Pressed;
                self.down[i] = pressed;
                if pressed {
                    self.pressed[i] = true;
                    if i == 0 {
                        let t = start.elapsed().as_secs_f64();
                        let (mx, my) = self.mouse;
                        match self.last_click {
                            Some((lt, lx, ly))
                                if t - lt < DOUBLE_CLICK && (lx - mx).abs() < 5 && (ly - my).abs() < 5 =>
                            {
                                self.double = true;
                                self.last_click = None;
                            }
                            _ => self.last_click = Some((t, mx, my)),
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.wheel += match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => (p.y / 40.0) as f32,
                };
            }
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::KeyboardInput { event, .. } => {
                let key = match event.physical_key {
                    PhysicalKey::Code(code) => map_key(code),
                    _ => None,
                };
                if event.state == ElementState::Pressed {
                    if let Some(k) = key {
                        self.keys.push(k);
                        self.held.insert(k);
                    }
                    // Typed text, but not shortcut letters.
                    if !self.mods.control_key() && !self.mods.alt_key() {
                        if let Some(text) = &event.text {
                            self.chars.extend(text.chars().filter(|c| !c.is_control()));
                        }
                    }
                } else if let Some(k) = key {
                    self.held.remove(&k);
                }
            }
            WindowEvent::Focused(false) => {
                // Releases that happen elsewhere never reach us.
                self.held.clear();
                self.down = [false; BUTTONS];
                self.pressed = [false; BUTTONS];
                self.double = false;
                self.wheel = 0.0;
                self.keys.clear();
                self.chars.clear();
                self.contact = None;
                self.touches.clear();
                self.pinch = None;
                self.mods = ModifiersState::empty();
            }
            _ => {}
        }
    }

    /// Takes this frame's input, clearing the one-off events.
    fn take_frame(&mut self) -> Input {
        let (touch, pinch) = match self.touches.as_slice() {
            [a, b, ..] => two_finger_step(self.pinch, a.1, b.1),
            _ => (None, None),
        };
        self.pinch = pinch;
        Input {
            touch,
            mx: self.mouse.0,
            my: self.mouse.1,
            pmx: self.mouse.0,
            pmy: self.mouse.1,
            down: self.down,
            pressed: std::mem::take(&mut self.pressed),
            double: std::mem::take(&mut self.double),
            wheel: std::mem::take(&mut self.wheel),
            keys: std::mem::take(&mut self.keys),
            chars: std::mem::take(&mut self.chars),
            ctrl: self.mods.control_key(),
            shift: self.mods.shift_key(),
            alt: self.mods.alt_key(),
            space: self.held.contains(&Key::Space),
            preview_key: self.held.contains(&Key::Backquote),
            used: false,
            dropped: std::mem::take(&mut self.dropped),
            drop_at: self.drop_at.take(),
            contact_pressure: self.contact.or(self.pen.and_then(|p| p.pressure)),
            pen: self.pen,
        }
    }
}

/// One presentation backend per window. The software context lives as long as its surface.
enum Presenter {
    Gpu(Box<gpu::Gpu>),
    Software { surface: softbuffer::Surface<Arc<Window>, Arc<Window>>, _context: softbuffer::Context<Arc<Window>> },
}

impl Presenter {
    /// Presentation waits for the display's refresh when `on`. The software path has no such setting, so it
    /// is left as it is.
    fn set_vsync(&mut self, on: bool) {
        if let Presenter::Gpu(gpu) = self {
            gpu.set_vsync(on);
        }
    }

    fn software(window: Arc<Window>) -> Result<Self, String> {
        let context = softbuffer::Context::new(window.clone()).map_err(|e| e.to_string())?;
        let surface = softbuffer::Surface::new(&context, window).map_err(|e| e.to_string())?;
        Ok(Self::Software { surface, _context: context })
    }

    fn new(window: Arc<Window>) -> Result<Self, String> {
        let mode = std::env::var("SPRIXEL_RENDERER").unwrap_or_default();
        if mode != "software" {
            match gpu::Gpu::new(window.clone(), mode == "gpu") {
                Ok(gpu) => return Ok(Self::Gpu(Box::new(gpu))),
                Err(e) => eprintln!("sprixel: GPU unavailable, using software: {e}"),
            }
        }
        Self::software(window)
    }
}

/// One open window and what it needs to draw.
struct Win {
    slot: usize,
    window: Arc<Window>,
    /// The window's `wl_surface` under Wayland, to tell which window files were dropped on; 0 otherwise.
    #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
    wl_surface: usize,
    presenter: Option<Presenter>,
    title: String,
    cursor: CursorStyle,
    input: Gathered,
    exit: bool,
}

struct Runner<P: Program> {
    program: P,
    opts: WindowOptions,
    wins: Vec<Win>,
    started: bool,
    start: Instant,
    last: Instant,
    error: Option<String>,
    /// Drag and drop under Wayland, which winit doesn't handle there.
    #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
    drop_target: Option<crate::wayland_dnd::DropTarget>,
    /// Pen tablets under Wayland: tilt, rotation, pressure and the eraser end.
    #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
    pen_target: Option<pen_tablet::PenTarget>,
}

impl<P: Program> Runner<P> {
    fn open(&mut self, el: &ActiveEventLoop, first: bool) {
        let slot = self.program.open_window(first);
        match self.create_window(el, slot) {
            Ok(win) => {
                #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
                if self.drop_target.is_none() {
                    self.drop_target = wayland_drop_target(&win.window);
                }
                #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
                if self.pen_target.is_none() {
                    self.pen_target = pen_tablet::PenTarget::for_window(&win.window);
                }
                self.wins.push(win);
            }
            Err(e) => {
                self.error.get_or_insert(format!("could not create a window: {e}"));
                el.exit();
            }
        }
    }

    fn create_window(&self, el: &ActiveEventLoop, slot: usize) -> Result<Win, String> {
        let (w, h) = self.opts.size;
        let mut attrs = Window::default_attributes()
            .with_title("Sprixel")
            .with_inner_size(PhysicalSize::new(w as u32, h as u32))
            .with_min_inner_size(PhysicalSize::new(480u32, 360u32))
            .with_decorations(self.opts.decorations);
        if let Some((rgba, iw, ih)) = &self.opts.icon {
            attrs = attrs.with_window_icon(Icon::from_rgba(rgba.clone(), *iw, *ih).ok());
        }
        let window = Arc::new(el.create_window(attrs).map_err(|e| e.to_string())?);
        #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
        let wl_surface = wayland_surface(&window);
        let presenter = Presenter::new(window.clone())?;
        Ok(Win {
            slot,
            window,
            #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
            wl_surface,
            presenter: Some(presenter),
            title: String::new(),
            cursor: CursorStyle::Arrow,
            input: Gathered { mouse: (-1, -1), ..Default::default() },
            exit: false,
        })
    }

    fn close(&mut self, el: &ActiveEventLoop, idx: usize) {
        let w = self.wins.remove(idx);
        let size = w.window.inner_size();
        self.program.window_closed(w.slot, (size.width as usize, size.height as usize));
        if self.wins.is_empty() {
            el.exit();
        }
    }

    fn frame(&mut self, el: &ActiveEventLoop, idx: usize) {
        let now = Instant::now();
        let dt_ms = now.duration_since(self.last).as_secs_f64() * 1000.0;
        self.last = now;
        let t = now.duration_since(self.start).as_secs_f64();

        let open_new;
        {
            let win = &mut self.wins[idx];
            let input = win.input.take_frame();
            let mut requests = Vec::new();
            let mut frame = Frame {
                window: &win.window,
                presenter: &mut win.presenter,
                title: &mut win.title,
                cursor: &mut win.cursor,
                requests: &mut requests,
                exit: &mut win.exit,
            };
            self.program.frame(win.slot, &mut frame, input, t, dt_ms);

            let mut wants_new = false;
            for r in requests {
                let window = &win.window;
                match r {
                    WindowRequest::OpenWindow => wants_new = true,
                    WindowRequest::Minimize => window.set_minimized(true),
                    WindowRequest::ToggleMaximize => window.set_maximized(!window.is_maximized()),
                    WindowRequest::ToggleFullscreen => {
                        let full = window.fullscreen().is_some();
                        window.set_fullscreen((!full).then_some(Fullscreen::Borderless(None)));
                    }
                    WindowRequest::DragMove => {
                        // A button released before the request arrives makes this fail harmlessly.
                        let _ = window.drag_window();
                        // The window manager now owns the drag and won't report the release.
                        win.input.down = [false; BUTTONS];
                    }
                    WindowRequest::DragResize(edge) => {
                        let dir = match edge {
                            Edge::North => ResizeDirection::North,
                            Edge::South => ResizeDirection::South,
                            Edge::East => ResizeDirection::East,
                            Edge::West => ResizeDirection::West,
                            Edge::NorthEast => ResizeDirection::NorthEast,
                            Edge::NorthWest => ResizeDirection::NorthWest,
                            Edge::SouthEast => ResizeDirection::SouthEast,
                            Edge::SouthWest => ResizeDirection::SouthWest,
                        };
                        let _ = window.drag_resize_window(dir);
                        win.input.down = [false; BUTTONS];
                    }
                    WindowRequest::SetDecorations(on) => window.set_decorations(on),
                }
            }
            open_new = wants_new;
        }
        if open_new {
            self.open(el, false);
        }
        if self.wins[idx].exit {
            self.close(el, idx);
        }
    }
}

impl<P: Program> ApplicationHandler for Runner<P> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if !self.started {
            self.started = true;
            self.open(el, true);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(idx) = self.wins.iter().position(|w| w.window.id() == id) else { return };
        match event {
            WindowEvent::CloseRequested => {
                let slot = self.wins[idx].slot;
                if self.program.close_requested(slot) {
                    self.close(el, idx);
                }
            }
            WindowEvent::RedrawRequested => self.frame(el, idx),
            other => {
                let start = self.start;
                self.wins[idx].input.event(other, start);
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.wins.is_empty() {
            el.exit();
            return;
        }
        // Files dropped under Wayland, with where they were dropped, so the UI can tell what they landed on.
        #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
        if let Some(target) = &mut self.drop_target {
            for d in target.poll() {
                if let Some(w) = self.wins.iter_mut().find(|w| w.wl_surface == d.surface) {
                    let s = w.window.scale_factor();
                    w.input.drop_at = Some(((d.x * s) as i32, (d.y * s) as i32));
                    w.input.dropped.extend(d.paths);
                    w.window.request_redraw();
                }
            }
        }
        // The pen over each window, when a tablet reports a change.
        #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
        if let Some(pen) = &mut self.pen_target {
            if let Some(report) = pen.poll() {
                for w in &mut self.wins {
                    let now = report.filter(|r| r.surface == w.wl_surface).map(|r| r.pen);
                    if w.input.pen != now {
                        w.input.pen = now;
                        w.window.request_redraw();
                    }
                }
            }
        }
        // Presentation follows the program's VSync setting, checked on every wake-up.
        let pacing = self.program.pacing();
        for w in &mut self.wins {
            if let Some(presenter) = &mut w.presenter {
                presenter.set_vsync(pacing.vsync);
            }
        }
        match pacing.interval() {
            Some(frame) => {
                let next = self.last + frame;
                if Instant::now() >= next {
                    for w in &self.wins {
                        w.window.request_redraw();
                    }
                    el.set_control_flow(ControlFlow::Wait);
                } else {
                    el.set_control_flow(ControlFlow::WaitUntil(next));
                }
            }
            // Unlimited: draw again as soon as the loop is free. With VSync on, presenting still waits for the display.
            None => {
                for w in &self.wins {
                    w.window.request_redraw();
                }
                el.set_control_flow(ControlFlow::Poll);
            }
        }
    }

    fn exiting(&mut self, _el: &ActiveEventLoop) {
        // Windows still open when the loop stops get their closing call too.
        for w in std::mem::take(&mut self.wins) {
            let size = w.window.inner_size();
            self.program.window_closed(w.slot, (size.width as usize, size.height as usize));
        }
    }
}

/// Pen tablets under Wayland. winit reports the pen's position and touch but not its tilt, rotation,
/// pressure or eraser end, so this listens for the tablet protocol on winit's own connection, as
/// `wayland_dnd` does for drops. If the compositor offers no tablets, the pen works as the mouse does.
#[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
mod pen_tablet {
    use super::PenInput;
    use std::collections::HashSet;
    use wayland_client::backend::Backend;
    use wayland_client::protocol::wl_registry::{self, WlRegistry};
    use wayland_client::protocol::wl_seat::WlSeat;
    use wayland_client::{event_created_child, Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
    use wayland_protocols::wp::tablet::zv2::client::zwp_tablet_manager_v2::ZwpTabletManagerV2;
    use wayland_protocols::wp::tablet::zv2::client::zwp_tablet_pad_dial_v2::ZwpTabletPadDialV2;
    use wayland_protocols::wp::tablet::zv2::client::zwp_tablet_pad_group_v2::{self, ZwpTabletPadGroupV2};
    use wayland_protocols::wp::tablet::zv2::client::zwp_tablet_pad_ring_v2::ZwpTabletPadRingV2;
    use wayland_protocols::wp::tablet::zv2::client::zwp_tablet_pad_strip_v2::ZwpTabletPadStripV2;
    use wayland_protocols::wp::tablet::zv2::client::zwp_tablet_pad_v2::{self, ZwpTabletPadV2};
    use wayland_protocols::wp::tablet::zv2::client::zwp_tablet_seat_v2::{self, ZwpTabletSeatV2};
    use wayland_protocols::wp::tablet::zv2::client::zwp_tablet_tool_v2::{self, ZwpTabletToolV2};
    use wayland_protocols::wp::tablet::zv2::client::zwp_tablet_v2::ZwpTabletV2;

    /// The pen over one of our surfaces, at the last frame the tablet sent.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Report {
        /// The `wl_surface` pointer of the window the pen is over.
        pub surface: usize,
        pub pen: PenInput,
    }

    /// A tool in proximity, with its values as the events since its last frame gave them.
    #[derive(Clone, Copy)]
    struct Near {
        tool: u32,
        surface: usize,
        touching: bool,
        pressure: f32,
        tilt: (f32, f32),
        rotation: Option<f32>,
        /// The barrel buttons held: bit 0 for BTN_STYLUS, bit 1 for BTN_STYLUS2.
        barrel: u8,
    }

    #[derive(Default)]
    struct State {
        manager: Option<ZwpTabletManagerV2>,
        seats: Vec<WlSeat>,
        tablet_seats: Vec<ZwpTabletSeatV2>,
        /// Protocol ids of the tools that are erasers, which the tablet announces by type.
        erasers: HashSet<u32>,
        near: Option<Near>,
        /// The latest frame's report, until the program takes it.
        report: Option<Option<Report>>,
    }

    impl State {
        /// A tablet seat for every seat, once the tablet manager is known.
        fn make_tablet_seats(&mut self, qh: &QueueHandle<State>) {
            let Some(manager) = &self.manager else { return };
            while self.tablet_seats.len() < self.seats.len() {
                let seat = &self.seats[self.tablet_seats.len()];
                self.tablet_seats.push(manager.get_tablet_seat(seat, qh, ()));
            }
        }
    }

    /// Listens for pen tablets on the Wayland connection of a window.
    pub struct PenTarget {
        conn: Connection,
        queue: EventQueue<State>,
        state: State,
    }

    impl PenTarget {
        /// Listens for the tablet of the window's Wayland display, if it is a Wayland window and the
        /// compositor offers the tablet protocol.
        pub fn for_window(window: &winit::window::Window) -> Option<Self> {
            use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
            match window.display_handle().map(|h| h.as_raw()) {
                // Safety: the display is winit's, and the event loop that owns it outlives the runner.
                Ok(RawDisplayHandle::Wayland(d)) => unsafe { Self::new(d.display.as_ptr()) },
                _ => None,
            }
        }

        /// # Safety
        /// `display` must be winit's live `wl_display`, and it must outlive the returned value.
        unsafe fn new(display: *mut std::ffi::c_void) -> Option<Self> {
            let backend = unsafe { Backend::from_foreign_display(display.cast()) };
            let conn = Connection::from_backend(backend);
            let mut queue = conn.new_event_queue();
            let qh = queue.handle();
            conn.display().get_registry(&qh, ());
            let mut state = State::default();
            queue.roundtrip(&mut state).ok()?;
            state.manager.is_some().then_some(Self { conn, queue, state })
        }

        /// The pen report since the last call, when a tablet has sent one. Some(None) means the pen
        /// has left the tablet's range.
        pub fn poll(&mut self) -> Option<Option<Report>> {
            if self.queue.dispatch_pending(&mut self.state).is_err() {
                return None;
            }
            let _ = self.conn.flush();
            self.state.report.take()
        }
    }

    impl Dispatch<WlRegistry, ()> for State {
        fn event(
            state: &mut Self,
            registry: &WlRegistry,
            event: wl_registry::Event,
            _: &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global { name, interface, version } = event {
                match interface.as_str() {
                    "zwp_tablet_manager_v2" if state.manager.is_none() => {
                        state.manager = Some(registry.bind(name, version.min(2), qh, ()));
                    }
                    "wl_seat" => state.seats.push(registry.bind(name, 1, qh, ())),
                    _ => return,
                }
                state.make_tablet_seats(qh);
            }
        }
    }

    impl Dispatch<ZwpTabletSeatV2, ()> for State {
        fn event(
            _: &mut Self,
            _: &ZwpTabletSeatV2,
            _: zwp_tablet_seat_v2::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }

        event_created_child!(State, ZwpTabletSeatV2, [
            zwp_tablet_seat_v2::EVT_TABLET_ADDED_OPCODE => (ZwpTabletV2, ()),
            zwp_tablet_seat_v2::EVT_TOOL_ADDED_OPCODE => (ZwpTabletToolV2, ()),
            zwp_tablet_seat_v2::EVT_PAD_ADDED_OPCODE => (ZwpTabletPadV2, ()),
        ]);
    }

    impl Dispatch<ZwpTabletPadV2, ()> for State {
        fn event(
            _: &mut Self,
            _: &ZwpTabletPadV2,
            _: zwp_tablet_pad_v2::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }

        event_created_child!(State, ZwpTabletPadV2, [
            zwp_tablet_pad_v2::EVT_GROUP_OPCODE => (ZwpTabletPadGroupV2, ()),
        ]);
    }

    impl Dispatch<ZwpTabletPadGroupV2, ()> for State {
        fn event(
            _: &mut Self,
            _: &ZwpTabletPadGroupV2,
            _: zwp_tablet_pad_group_v2::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }

        event_created_child!(State, ZwpTabletPadGroupV2, [
            zwp_tablet_pad_group_v2::EVT_RING_OPCODE => (ZwpTabletPadRingV2, ()),
            zwp_tablet_pad_group_v2::EVT_STRIP_OPCODE => (ZwpTabletPadStripV2, ()),
            zwp_tablet_pad_group_v2::EVT_DIAL_OPCODE => (ZwpTabletPadDialV2, ()),
        ]);
    }

    impl Dispatch<ZwpTabletToolV2, ()> for State {
        fn event(
            state: &mut Self,
            tool: &ZwpTabletToolV2,
            event: zwp_tablet_tool_v2::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            use zwp_tablet_tool_v2::{ButtonState, Event, Type};
            let id = tool.id().protocol_id();
            match event {
                Event::Type { tool_type } => {
                    if tool_type == WEnum::Value(Type::Eraser) {
                        state.erasers.insert(id);
                    }
                }
                Event::ProximityIn { surface, .. } => {
                    state.near = Some(Near {
                        tool: id,
                        surface: surface.id().as_ptr() as usize,
                        touching: false,
                        pressure: 0.0,
                        tilt: (0.0, 0.0),
                        rotation: None,
                        barrel: 0,
                    });
                }
                Event::ProximityOut => {
                    if state.near.is_some_and(|n| n.tool == id) {
                        state.near = None;
                    }
                }
                Event::Down { .. } | Event::Up => {
                    if let Some(n) = state.near.as_mut().filter(|n| n.tool == id) {
                        n.touching = matches!(event, Event::Down { .. });
                    }
                }
                Event::Pressure { pressure } => {
                    if let Some(n) = state.near.as_mut().filter(|n| n.tool == id) {
                        n.pressure = pressure as f32 / 65535.0;
                    }
                }
                Event::Tilt { tilt_x, tilt_y } => {
                    if let Some(n) = state.near.as_mut().filter(|n| n.tool == id) {
                        n.tilt = (tilt_x as f32, tilt_y as f32);
                    }
                }
                Event::Button { button, state: button_state, .. } => {
                    // Linux input codes: 0x14b is the barrel button, 0x14c the second one.
                    let bit = match button {
                        0x14b => 1,
                        0x14c => 2,
                        _ => 0,
                    };
                    let pressed = button_state == WEnum::Value(ButtonState::Pressed);
                    if let Some(n) = state.near.as_mut().filter(|n| n.tool == id).filter(|_| bit != 0) {
                        if pressed {
                            n.barrel |= bit;
                        } else {
                            n.barrel &= !bit;
                        }
                    }
                }
                Event::Rotation { degrees } => {
                    if let Some(n) = state.near.as_mut().filter(|n| n.tool == id) {
                        n.rotation = Some(degrees as f32);
                    }
                }
                Event::Frame { .. } => {
                    state.report = Some(state.near.map(|n| Report {
                        surface: n.surface,
                        pen: PenInput {
                            eraser: state.erasers.contains(&n.tool),
                            tilt: n.tilt,
                            rotation: n.rotation,
                            pressure: (n.touching && n.pressure > 0.0).then_some(n.pressure.min(1.0)),
                            barrel: n.barrel & 1 != 0,
                            barrel2: n.barrel & 2 != 0,
                        },
                    }));
                }
                _ => {}
            }
        }
    }

    /// Events from these objects don't change the pen state, so they are ignored.
    macro_rules! ignore {
        ($($t:ty),*) => {$(
            impl Dispatch<$t, ()> for State {
                fn event(_: &mut Self, _: &$t, _: <$t as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
            }
        )*};
    }
    ignore!(WlSeat, ZwpTabletManagerV2, ZwpTabletV2, ZwpTabletPadRingV2, ZwpTabletPadStripV2, ZwpTabletPadDialV2);
}

/// The `wl_surface` pointer of a window under Wayland, or 0.
#[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
fn wayland_surface(window: &Window) -> usize {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Wayland(w)) => w.surface.as_ptr() as usize,
        _ => 0,
    }
}

/// Listens for dropped files on the Wayland connection `window` belongs to, if it is a Wayland window.
#[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
fn wayland_drop_target(window: &Window) -> Option<crate::wayland_dnd::DropTarget> {
    use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
    match window.display_handle().map(|h| h.as_raw()) {
        // Safety: the display is winit's, and the event loop that owns it outlives the runner.
        Ok(RawDisplayHandle::Wayland(d)) => unsafe { crate::wayland_dnd::DropTarget::new(d.display.as_ptr()) },
        _ => None,
    }
}

/// Opens the first window and runs `program` until every window is closed.
pub fn run(opts: WindowOptions, program: impl Program) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    let now = Instant::now();
    let mut runner = Runner {
        program,
        opts,
        wins: Vec::new(),
        started: false,
        start: now,
        last: now,
        error: None,
        #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
        drop_target: None,
        #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
        pen_target: None,
    };
    event_loop.run_app(&mut runner).map_err(|e| e.to_string())?;
    runner.error.map_or(Ok(()), Err)
}

/// The folder the last file dialog ended in, where the next one starts. Kept for the session.
static LAST_FOLDER: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);
/// Whether dialogs use Sprixel's own file selector instead of the system's. Set from the preferences.
static SPRIXEL_DIALOGS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Makes the dialogs opened from now on Sprixel's own file selector (true) or the system's (false).
pub fn use_sprixel_file_dialogs(on: bool) {
    SPRIXEL_DIALOGS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// A file dialog, polled by the program for the files chosen: the system's, which runs on a thread
/// of its own, or Sprixel's, which the UI draws over the window until it closes.
pub enum FileDialog {
    /// The system dialog's reply: the files chosen, none when it was cancelled. The window keeps
    /// drawing and answering the system while it is open; a dialog that blocked the main thread
    /// would make the desktop report the program as not responding.
    Native(std::sync::mpsc::Receiver<Vec<PathBuf>>),
    /// Sprixel's own selector.
    Sprixel(Box<FileSelector>),
}

impl FileDialog {
    /// None while the dialog is still open; then the files chosen (empty when it was cancelled).
    pub fn poll_all(&mut self) -> Option<Vec<PathBuf>> {
        match self {
            FileDialog::Native(reply) => match reply.try_recv() {
                Ok(paths) => Some(paths),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Vec::new()),
            },
            FileDialog::Sprixel(selector) => selector.done.take(),
        }
    }

    /// A dialog that has already closed with `path`, for tests.
    #[cfg(test)]
    pub fn closed(path: Option<PathBuf>) -> Self {
        let (tx, reply) = std::sync::mpsc::channel();
        let _ = tx.send(path.into_iter().collect());
        FileDialog::Native(reply)
    }
}

/// Open file dialog; `filters` are (name, extensions) pairs.
pub fn open_file_dialog(title: &str, filters: &[(&str, &[&str])]) -> FileDialog {
    file_dialog(title, filters, None, false)
}

/// Open files dialog, where several files can be chosen at once.
pub fn open_files_dialog(title: &str, filters: &[(&str, &[&str])]) -> FileDialog {
    file_dialog(title, filters, None, true)
}

/// Save file dialog, suggesting `file_name`.
pub fn save_file_dialog(title: &str, filters: &[(&str, &[&str])], file_name: &str) -> FileDialog {
    file_dialog(title, filters, Some(file_name), false)
}

fn file_dialog(title: &str, filters: &[(&str, &[&str])], save_as: Option<&str>, many: bool) -> FileDialog {
    if SPRIXEL_DIALOGS.load(std::sync::atomic::Ordering::Relaxed) {
        return FileDialog::Sprixel(Box::new(FileSelector::new(title, filters, save_as, many)));
    }
    let title = title.to_string();
    let filters: Vec<(String, Vec<String>)> =
        filters.iter().map(|(n, e)| (n.to_string(), e.iter().map(|x| x.to_string()).collect())).collect();
    let save_as = save_as.map(str::to_string);
    let (tx, reply) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut d = rfd::AsyncFileDialog::new().set_title(&title);
        for (name, exts) in &filters {
            d = d.add_filter(name, exts);
        }
        let paths = match save_as {
            Some(name) => block_on(d.set_file_name(&name).save_file()).map(|h| vec![h.path().to_path_buf()]),
            None if many => block_on(d.pick_files()).map(|hs| hs.iter().map(|h| h.path().to_path_buf()).collect()),
            None => block_on(d.pick_file()).map(|h| vec![h.path().to_path_buf()]),
        };
        let _ = tx.send(paths.unwrap_or_default());
    });
    FileDialog::Native(reply)
}

/// One file or folder in a [`FileSelector`]'s list.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

/// Sprixel's own file dialog for Open and Save. It browses folders, shows the files that match the
/// filter in use, and remembers where it was. The UI draws it and changes it through these methods;
/// `done` is set when it closes.
pub struct FileSelector {
    pub title: String,
    /// The filters the caller gave, as (name, extensions).
    filters: Vec<(String, Vec<String>)>,
    /// The filter in use: an index into `filters`, or `filters.len()` for all files.
    filter: usize,
    /// Whether this is a save dialog, which has a name field.
    pub save: bool,
    /// The name the name field starts with.
    pub suggested: String,
    /// Whether several files can be chosen at once.
    pub many: bool,
    pub dir: PathBuf,
    /// Folders first, then the files that match the filter, each sorted by name. Hidden names are left out.
    pub entries: Vec<Entry>,
    /// Why the folder could not be read, when it could not.
    pub error: Option<String>,
    /// The highlighted entry.
    pub choice: usize,
    /// The first entry shown at the top of the list.
    pub first: usize,
    /// The files marked when several can be chosen.
    pub marked: Vec<PathBuf>,
    /// The file a save last found already there: the next save to it replaces it.
    pub replace: Option<PathBuf>,
    /// The files chosen, set when the dialog closes: none when it was cancelled.
    pub done: Option<Vec<PathBuf>>,
}

impl FileSelector {
    /// A selector that starts in the folder the last dialog used, or in the home folder.
    pub fn new(title: &str, filters: &[(&str, &[&str])], save_as: Option<&str>, many: bool) -> Self {
        let remembered = LAST_FOLDER.lock().ok().and_then(|d| d.clone()).filter(|d| d.is_dir());
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
        let dir = remembered.or(home).unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let filters = filters.iter().map(|(n, e)| (n.to_string(), e.iter().map(|x| x.to_string()).collect())).collect();
        let mut selector = Self {
            title: title.to_string(),
            filters,
            filter: 0,
            save: save_as.is_some(),
            suggested: save_as.unwrap_or_default().to_string(),
            many,
            dir,
            entries: Vec::new(),
            error: None,
            choice: 0,
            first: 0,
            marked: Vec::new(),
            replace: None,
            done: None,
        };
        selector.reload();
        selector
    }

    /// The name of the filter in use, for its button.
    pub fn filter_name(&self) -> &str {
        self.filters.get(self.filter).map_or("All files", |(n, _)| n.as_str())
    }

    /// The extensions of the filter in use; None for all files.
    fn extensions(&self) -> Option<&[String]> {
        self.filters.get(self.filter).map(|(_, e)| e.as_slice())
    }

    /// Whether a file at `path` is shown under the filter in use.
    fn matches(&self, path: &Path) -> bool {
        let Some(exts) = self.extensions() else { return true };
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        exts.iter().any(|e| e.eq_ignore_ascii_case(&ext))
    }

    /// Reads the folder again. A folder that cannot be read leaves the list empty and says why.
    pub fn reload(&mut self) {
        self.entries.clear();
        self.error = None;
        let read = match std::fs::read_dir(&self.dir) {
            Ok(read) => read,
            Err(e) => {
                self.error = Some(format!("This folder can't be opened: {e}"));
                return;
            }
        };
        for item in read.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            let path = item.path();
            if name.starts_with('.') {
                continue;
            }
            let is_dir = path.is_dir();
            if is_dir || self.matches(&path) {
                self.entries.push(Entry { name, path, is_dir });
            }
        }
        self.entries
            .sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        self.choice = self.choice.min(self.entries.len().saturating_sub(1));
    }

    /// Opens `dir`, with its first entry highlighted.
    pub fn go_to(&mut self, dir: PathBuf) {
        self.dir = dir;
        self.choice = 0;
        self.first = 0;
        self.reload();
    }

    /// Opens the folder above this one, if there is one.
    pub fn up(&mut self) {
        if let Some(parent) = self.dir.parent().map(Path::to_path_buf) {
            self.go_to(parent);
        }
    }

    /// Moves to the next filter, after the last one comes all files.
    pub fn cycle_filter(&mut self) {
        self.filter = (self.filter + 1) % (self.filters.len() + 1);
        self.choice = 0;
        self.first = 0;
        self.reload();
    }

    /// Marks or unmarks the file at `path`.
    pub fn toggle_mark(&mut self, path: &Path) {
        match self.marked.iter().position(|p| p == path) {
            Some(i) => {
                self.marked.remove(i);
            }
            None => self.marked.push(path.to_path_buf()),
        }
    }

    /// Whether the file at `path` is marked.
    pub fn is_marked(&self, path: &Path) -> bool {
        self.marked.iter().any(|p| p == path)
    }

    /// Scrolls the list so that the highlighted entry shows, with `rows` rows on screen.
    pub fn show_choice(&mut self, rows: usize) {
        if self.choice < self.first {
            self.first = self.choice;
        } else if self.choice >= self.first + rows {
            self.first = self.choice + 1 - rows;
        }
    }

    /// Ends the dialog with `paths`, and remembers this folder for the next dialog.
    fn finish(&mut self, paths: Vec<PathBuf>) {
        if let Ok(mut last) = LAST_FOLDER.lock() {
            *last = Some(self.dir.clone());
        }
        self.done = Some(paths);
    }

    /// Ends the dialog without a file.
    pub fn cancel(&mut self) {
        self.done = Some(Vec::new());
    }

    /// Opens the marked files, or else the highlighted file. Returns false when no file is chosen.
    pub fn open(&mut self) -> bool {
        let mut paths = self.marked.clone();
        if paths.is_empty() {
            match self.entries.get(self.choice) {
                Some(e) if !e.is_dir => paths.push(e.path.clone()),
                _ => return false,
            }
        }
        self.finish(paths);
        true
    }

    /// The path a save under `name` writes: in this folder, with the filter's extension when `name`
    /// has none. Errors with a message when the name can't be used.
    pub fn save_path(&self, name: &str) -> Result<PathBuf, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Type a file name".into());
        }
        if name.contains(['/', '\\']) {
            return Err("A file name can't contain / or \\".into());
        }
        let mut path = self.dir.join(name);
        if path.extension().is_none() {
            if let Some(ext) = self.extensions().and_then(|e| e.first()) {
                path.set_extension(ext);
            }
        }
        Ok(path)
    }

    /// Saves under `name` in this folder. A file that is already there is not replaced by the first
    /// save: that returns a message, and the next save to the same file replaces it. Returns the
    /// message to show when the dialog stays open, or None when it has closed.
    pub fn save(&mut self, name: &str) -> Option<String> {
        let path = match self.save_path(name) {
            Ok(path) => path,
            Err(message) => return Some(message),
        };
        if path.is_dir() {
            return Some(format!("{} is a folder", path.display()));
        }
        if path.exists() && self.replace.as_ref() != Some(&path) {
            let shown = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            self.replace = Some(path);
            return Some(format!("{shown} already exists. Save again to replace it"));
        }
        self.finish(vec![path]);
        None
    }
}

/// Runs `future` to completion on this thread, sleeping while it waits.
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    struct Unpark(std::thread::Thread);
    impl std::task::Wake for Unpark {
        fn wake(self: std::sync::Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = std::task::Waker::from(std::sync::Arc::new(Unpark(std::thread::current())));
    let mut cx = std::task::Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        if let std::task::Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            return out;
        }
        std::thread::park();
    }
}

/// Opens a file in the system's default app, without waiting for it.
pub fn open_with_default_app(path: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]).arg(path);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path);
        c
    };
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod chord_tests {
    use super::*;

    #[test]
    fn a_chord_is_written_and_read_back_in_the_same_form() {
        let undo = Chord::new(Key::Z, true, true, false);
        assert_eq!(undo.text(), "Ctrl+Shift+Z");
        assert_eq!(Chord::parse("Ctrl+Shift+Z"), Some(undo));
        assert_eq!(Chord::parse("Alt+Delete"), Some(Chord::new(Key::Delete, false, false, true)));
        assert_eq!(Chord::parse("F11").map(|c| c.text()), Some("F11".to_string()));
        assert_eq!(Chord::parse("Ctrl+Shift+Comma").map(|c| c.text()), Some("Ctrl+Shift+Comma".to_string()));
    }

    #[test]
    fn a_chord_is_labelled_with_its_punctuation_mark() {
        assert_eq!(Chord::new(Key::Equal, false, false, false).label(), "=");
        assert_eq!(Chord::new(Key::Comma, true, false, false).label(), "Ctrl+,");
        assert_eq!(Chord::new(Key::RightBracket, true, false, false).label(), "Ctrl+]");
        assert_eq!(Chord::new(Key::Z, true, true, false).label(), "Ctrl+Shift+Z");
        assert_eq!(Chord::new(Key::Delete, false, false, true).label(), "Alt+Delete");
    }

    #[test]
    fn a_chord_that_is_not_a_known_key_or_modifier_is_refused() {
        assert_eq!(Chord::parse("Hyper+Z"), None);
        assert_eq!(Chord::parse("Ctrl+Pause"), None);
        assert_eq!(Chord::parse(""), None);
        assert_eq!(Chord::parse("Ctrl+"), None);
    }
}

#[cfg(test)]
mod pressure_tests {
    use super::*;

    #[test]
    fn a_touch_pressure_is_scaled_to_0_1_and_missing_pressure_is_none() {
        assert_eq!(contact_pressure(None), None, "a mouse or a system with no pressure");
        assert_eq!(contact_pressure(Some(Force::Normalized(0.0))), None, "zero means no pressure data");
        assert_eq!(contact_pressure(Some(Force::Normalized(0.5))), Some(0.5));
        let calibrated = Force::Calibrated { force: 2.0, max_possible_force: 4.0, altitude_angle: None };
        assert_eq!(contact_pressure(Some(calibrated)), Some(0.5));
        assert_eq!(contact_pressure(Some(Force::Normalized(1.5))), Some(1.0), "clamped to 1");
        let no_maximum = Force::Calibrated { force: 1.0, max_possible_force: 0.0, altitude_angle: None };
        assert_eq!(contact_pressure(Some(no_maximum)), None, "no maximum means no scale");
    }
}

#[cfg(test)]
mod touch_gesture_tests {
    use super::*;

    #[test]
    fn a_second_finger_cancels_a_first_touch_press_before_the_next_frame() {
        let mut input = Gathered::default();
        input.touch_started(1, (12.0, 14.0), None);
        assert!(input.pressed[0]);
        input.touch_started(2, (30.0, 14.0), None);
        let frame = input.take_frame();
        assert!(!frame.pressed[0], "a quick two-finger gesture must not start a stray dot");
        assert!(!frame.down[0]);
        assert!(frame.touch.is_none(), "the new pair has no movement until a later frame");
    }

    #[test]
    fn losing_focus_clears_active_touches_and_pinch_history() {
        let mut input = Gathered::default();
        input.touch_started(1, (10.0, 10.0), None);
        input.touch_started(2, (30.0, 10.0), None);
        input.take_frame();
        assert!(input.pinch.is_some());
        input.pressed[0] = true;
        input.double = true;
        input.wheel = 2.0;
        input.keys.push(Key::A);
        input.chars.push('a');
        input.event(WindowEvent::Focused(false), Instant::now());
        assert!(input.touches.is_empty());
        assert_eq!(input.pinch, None);
        assert!(!input.down[0]);
        assert_eq!(input.pressed, [false; BUTTONS]);
        assert!(!input.double);
        assert_eq!(input.wheel, 0.0);
        assert!(input.keys.is_empty());
        assert!(input.chars.is_empty());
        assert_eq!(input.contact, None);
    }

    #[test]
    fn two_fingers_pan_and_pinch_from_frame_to_frame() {
        // The first frame of a pair has nothing to compare with.
        let (g, state) = two_finger_step(None, (0.0, 0.0), (100.0, 0.0));
        assert_eq!(g, None);
        // Spreading from 100 to 200 px apart about the same midpoint zooms by 2.
        let (g, state) = two_finger_step(state, (-50.0, 0.0), (150.0, 0.0));
        let g = g.expect("a gesture once there is a last frame");
        assert!((g.zoom - 2.0).abs() < 1e-4);
        assert_eq!(g.pan, (0.0, 0.0));
        // Both fingers moving right by 10 pans by 10, with the spread unchanged.
        let (g, state) = two_finger_step(state, (-40.0, 0.0), (160.0, 0.0));
        let g = g.unwrap();
        assert_eq!(g.pan, (10.0, 0.0));
        assert!((g.zoom - 1.0).abs() < 1e-4);
        // Pinching in to half the spread zooms by one half, about the midpoint.
        let (g, _) = two_finger_step(state, (30.0, 0.0), (130.0, 0.0));
        let g = g.unwrap();
        assert!((g.zoom - 0.5).abs() < 1e-4);
        assert_eq!(g.centre, (80, 0));
    }

    #[test]
    fn two_fingers_on_one_spot_do_not_divide_by_zero() {
        let (_, state) = two_finger_step(None, (5.0, 5.0), (5.0, 5.0));
        let (g, _) = two_finger_step(state, (5.0, 5.0), (5.0, 5.0));
        assert!(g.unwrap().zoom.is_finite());
    }
}

#[cfg(test)]
mod pacing_tests {
    use super::*;

    #[test]
    fn the_default_is_sixty_frames_with_vsync() {
        let p = Pacing::default();
        assert_eq!((p.frames_per_second, p.vsync), (60, true));
        let frame = p.interval().unwrap().as_secs_f64();
        assert!((frame - 1.0 / 60.0).abs() < 1e-9);
    }

    #[test]
    fn a_frame_rate_of_zero_is_not_capped() {
        assert_eq!(Pacing { frames_per_second: 0, vsync: false }.interval(), None);
        let fast = Pacing { frames_per_second: 120, vsync: true }.interval().unwrap();
        assert!((fast.as_secs_f64() - 1.0 / 120.0).abs() < 1e-9);
    }

    /// A folder under the system's temporary folder, made for one test and removed at its end.
    struct TempFolder(PathBuf);

    impl TempFolder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sprixel-selector-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("sub")).unwrap();
            for file in ["a.png", "c.PNG", "b.txt", ".hidden.png"] {
                std::fs::write(dir.join(file), b"x").unwrap();
            }
            Self(dir)
        }
    }

    impl Drop for TempFolder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn names(sel: &FileSelector) -> Vec<&str> {
        sel.entries.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn the_selector_lists_folders_then_the_files_of_the_filter() {
        let folder = TempFolder::new("list");
        let png: &[(&str, &[&str])] = &[("PNG image", &["png"])];
        let mut sel = FileSelector::new("Open", png, None, false);
        sel.go_to(folder.0.clone());
        assert_eq!(names(&sel), ["sub", "a.png", "c.PNG"], "folders first, matching files only, no hidden files");
        assert_eq!(sel.filter_name(), "PNG image");
        sel.cycle_filter();
        assert_eq!(sel.filter_name(), "All files", "after the last filter comes all files");
        assert_eq!(names(&sel), ["sub", "a.png", "b.txt", "c.PNG"]);
        sel.cycle_filter();
        assert_eq!(sel.filter_name(), "PNG image", "the filters wrap round");
    }

    #[test]
    fn a_folder_that_cannot_be_read_says_so() {
        let folder = TempFolder::new("missing");
        let mut sel = FileSelector::new("Open", &[], None, false);
        sel.go_to(folder.0.join("nothing-here"));
        assert!(sel.entries.is_empty());
        assert!(sel.error.as_deref().is_some_and(|e| e.starts_with("This folder can't be opened")));
    }

    #[test]
    fn open_chooses_the_highlighted_file_or_the_marked_ones_and_cancel_chooses_none() {
        let folder = TempFolder::new("open");
        let png: &[(&str, &[&str])] = &[("PNG image", &["png"])];
        let mut sel = FileSelector::new("Open", png, None, true);
        sel.go_to(folder.0.clone());
        assert!(!sel.open(), "the highlighted entry is a folder, so nothing is chosen");
        sel.choice = 1;
        assert!(sel.open());
        assert_eq!(sel.done, Some(vec![folder.0.join("a.png")]));

        let mut sel = FileSelector::new("Open", png, None, true);
        sel.go_to(folder.0.clone());
        sel.toggle_mark(&folder.0.join("a.png"));
        sel.toggle_mark(&folder.0.join("c.PNG"));
        sel.toggle_mark(&folder.0.join("a.png"));
        assert!(sel.open());
        assert_eq!(sel.done, Some(vec![folder.0.join("c.PNG")]), "marking again unmarks");

        let mut sel = FileSelector::new("Open", png, None, false);
        sel.go_to(folder.0.clone());
        sel.cancel();
        assert_eq!(sel.done, Some(Vec::new()));
    }

    #[test]
    fn save_adds_the_filter_extension_and_asks_before_replacing() {
        let folder = TempFolder::new("save");
        let sprixel: &[(&str, &[&str])] = &[("Sprixel project", &["sprixel"])];
        let mut sel = FileSelector::new("Save As", sprixel, Some("untitled.sprixel"), false);
        sel.go_to(folder.0.clone());
        assert_eq!(sel.suggested, "untitled.sprixel");
        assert!(sel.save("  ").is_some_and(|m| m.contains("Type a file name")));
        assert!(sel.save("sub/x").is_some_and(|m| m.contains("can't contain")));
        assert_eq!(sel.save_path("castle").unwrap(), folder.0.join("castle.sprixel"));
        assert_eq!(sel.save_path("castle.png").unwrap(), folder.0.join("castle.png"), "a given extension is kept");

        let mut sel = FileSelector::new("Export Image", &[("PNG image", &["png"])], Some("a.png"), false);
        sel.go_to(folder.0.clone());
        let message = sel.save("a.png").expect("the file exists, so the first save asks");
        assert!(message.contains("already exists"));
        assert!(sel.done.is_none());
        assert_eq!(sel.save("a.png"), None, "the second save replaces it");
        assert_eq!(sel.done, Some(vec![folder.0.join("a.png")]));
    }

    #[test]
    fn a_dialog_reports_its_files_once_when_it_closes() {
        let mut dialog = FileDialog::Sprixel(Box::new(FileSelector::new("Open", &[], None, false)));
        assert_eq!(dialog.poll_all(), None);
        if let FileDialog::Sprixel(sel) = &mut dialog {
            sel.done = Some(vec![PathBuf::from("/x/y.png")]);
        }
        assert_eq!(dialog.poll_all(), Some(vec![PathBuf::from("/x/y.png")]));
        assert_eq!(dialog.poll_all(), None, "the files are handed over once");
    }
}
