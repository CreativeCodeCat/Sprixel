//! Sprixel: a pixel-art and animation editor with a custom software-rendered UI.

mod app;
mod color;
mod cursor;
mod doc;
mod gfx;
mod icons;
mod io;
mod settings;
mod ui;

use minifb::{CursorStyle, InputCallback, Key, KeyRepeat, MouseButton, MouseMode, ScaleMode, Window, WindowOptions};
use std::cell::RefCell;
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

/// `sprixel --screenshot OUT.png [FILE]`: renders one frame of the UI at
/// 1280×820 without opening a window (used for docs and visual checks).
fn screenshot(out: &std::path::Path, file: Option<&std::path::Path>) {
    let mut app = app::App::new();
    if let Some(f) = file {
        app.open_path(f);
    }
    let mut ctx = ui::Ctx::new(gfx::Canvas::new(1280, 820, gfx::Fonts::load()));
    ctx.inp.mx = -1;
    ctx.inp.my = -1;
    ctx.inp.pmx = -1;
    ctx.inp.pmy = -1;
    for _ in 0..2 {
        ui::draw(&mut app, &mut ctx);
    }
    let px = ctx.cv.buf.iter().map(|&c| [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]).collect();
    let img = doc::Image { w: ctx.cv.w as usize, h: ctx.cv.h as usize, px };
    if let Err(e) = io::save_png(out, &img) {
        eprintln!("sprixel: {e}");
        std::process::exit(1);
    }
}

fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|a| a == "--screenshot") {
        let out = args.get(1).expect("usage: sprixel --screenshot OUT.png [FILE]");
        screenshot(std::path::Path::new(out), args.get(2).map(std::path::Path::new));
        return;
    }
    let settings = settings::Settings::load();
    let (init_w, init_h) = settings.window;
    let mut window = Window::new(
        "Sprixel",
        init_w,
        init_h,
        WindowOptions { resize: true, scale_mode: ScaleMode::UpperLeft, ..WindowOptions::default() },
    )
    .expect("Could not create the Sprixel window");
    window.set_target_fps(60);
    window.set_key_repeat_delay(0.35);
    window.set_key_repeat_rate(0.04);
    let chars = Rc::new(RefCell::new(Vec::new()));
    window.set_input_callback(Box::new(CharSink(chars.clone())));

    let mut app = app::App::new();
    app.apply_settings(&settings);
    app.autosave = true;
    if let Some(path) = args.first() {
        app.open_path(std::path::Path::new(path));
    }
    app.check_recovery();
    let mut ctx = ui::Ctx::new(gfx::Canvas::new(init_w, init_h, gfx::Fonts::load()));
    ctx.hot = cursor::Hotspots::detect();

    let start = Instant::now();
    let mut last = start;
    let mut prev_down = [false; 3];
    let mut last_click: Option<(f64, i32, i32)> = None;
    let mut title = String::new();
    let mut cursor = CursorStyle::Arrow;

    while window.is_open() && !app.quit {
        let now = Instant::now();
        let dt_ms = now.duration_since(last).as_secs_f64() * 1000.0;
        last = now;
        let t = now.duration_since(start).as_secs_f64();

        let (w, h) = window.get_size();
        let (w, h) = (w.max(1), h.max(1));
        ctx.cv.resize(w, h);

        let (raw_mx, raw_my) =
            window.get_mouse_pos(MouseMode::Pass).map(|(x, y)| (x as i32, y as i32)).unwrap_or((-1, -1));
        // Point where the visible cursor actually points (see cursor.rs).
        let (hx, hy) = ctx.hot.get(cursor);
        let (pmx, pmy) = (raw_mx + hx, raw_my + hy);
        let scale = ctx.cv.scale;
        let (mx, my) = ((pmx as f32 / scale).floor() as i32, (pmy as f32 / scale).floor() as i32);
        let down = [
            window.get_mouse_down(MouseButton::Left),
            window.get_mouse_down(MouseButton::Right),
            window.get_mouse_down(MouseButton::Middle),
        ];
        let pressed = [0, 1, 2].map(|i| down[i] && !prev_down[i]);
        prev_down = down;
        let mut double = false;
        if pressed[0] {
            match last_click {
                Some((lt, lx, ly)) if t - lt < 0.4 && (lx - mx).abs() < 5 && (ly - my).abs() < 5 => {
                    double = true;
                    last_click = None;
                }
                _ => last_click = Some((t, mx, my)),
            }
        }
        let key = |k| window.is_key_down(k);
        ctx.inp = ui::Input {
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
            chars: std::mem::take(&mut *chars.borrow_mut()),
            ctrl: key(Key::LeftCtrl) || key(Key::RightCtrl),
            shift: key(Key::LeftShift) || key(Key::RightShift),
            alt: key(Key::LeftAlt) || key(Key::RightAlt),
            space: key(Key::Space),
            used: false,
        };
        ctx.time = t;

        app.handle_keys(&ctx.inp);
        app.tick(dt_ms);
        ui::draw(&mut app, &mut ctx);
        for cmd in std::mem::take(&mut ctx.cmds) {
            app.run(cmd);
        }

        window.update_with_buffer(&ctx.cv.buf, w, h).expect("Window update failed");

        let new_title = app.title();
        if new_title != title {
            window.set_title(&new_title);
            title = new_title;
        }
        if ctx.cursor != cursor {
            window.set_cursor_style(ctx.cursor);
            cursor = ctx.cursor;
        }
        if app.settings_dirty {
            app.settings_dirty = false;
            app.settings(window.get_size()).save().ok();
        }
    }

    // Unsaved work (including after closing the window with its title-bar
    // button, which can't be intercepted) is kept for recovery next time.
    if app.dirty {
        if let Err(e) = app.write_recovery() {
            eprintln!("sprixel: could not keep a recovery copy: {e}");
        }
    } else {
        app.clear_recovery();
    }
    if let Err(e) = app.settings(window.get_size()).save() {
        eprintln!("sprixel: could not save settings: {e}");
    }
}
