//! Sprixel: a pixel-art and animation editor with a custom software-rendered UI.

// Release builds for Windows are GUI programs: no console window opens with them.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod adjust;
mod align;
mod animation;
mod app;
mod brushes;
mod canvas;
mod core;
mod cursor;
mod doc;
mod fonts;
mod formats;
mod handles;
mod history;
mod icc;
mod icons;
mod layers;
mod palette;
mod platform;
mod renderer;
mod selection;
mod settings;
mod sheet;
mod tilemap;
mod timeline;
mod tools;
mod ui;
#[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
mod wayland_dnd;

/// `sprixel --screenshot OUT.png [FILE]`: renders one frame of the UI at
/// 1280×820 without opening a window (used for docs and visual checks).
fn screenshot(out: &std::path::Path, file: Option<&std::path::Path>) {
    let mut app = app::App::new();
    app.palette_presets = palette::load_presets();
    if let Some(f) = file {
        app.open_path(f);
    }
    let mut ctx = ui::Ctx::new(renderer::Canvas::new(1280, 820));
    ctx.inp.mx = -1;
    ctx.inp.my = -1;
    ctx.inp.pmx = -1;
    ctx.inp.pmy = -1;
    for _ in 0..2 {
        ui::draw(&mut app, &mut ctx);
    }
    let px = ctx.cv.buf.iter().map(|&c| [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]).collect();
    let img = doc::Image { w: ctx.cv.w as usize, h: ctx.cv.h as usize, px };
    if let Err(e) = formats::save_png(out, &img) {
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
    // The first window opens the file named on the command line, or else the
    // tabs from last time.
    let startup: Vec<std::path::PathBuf> = match args.first() {
        Some(path) => vec![path.into()],
        None if settings.restore_session => {
            settings.open_files.iter().chain(settings.last_file.iter()).filter(|p| p.exists()).cloned().collect()
        }
        None => Vec::new(),
    };
    let opts = platform::WindowOptions {
        size: settings.window,
        decorations: !settings.custom_title_bar,
        icon: Some(ui::logo_icon()),
    };
    let editors = Editors { settings, startup, slots: Vec::new(), pending_preview: None };
    if let Err(e) = platform::run(opts, editors) {
        eprintln!("sprixel: {e}");
        std::process::exit(1);
    }
}

/// One editor per window. Each window is an independent `App` (its own
/// tabs, undo history and layout); a window's slot is its index here.
struct Editors {
    settings: settings::Settings,
    /// Files the first window opens.
    startup: Vec<std::path::PathBuf>,
    /// `None` once a window has closed.
    slots: Vec<Option<Editor>>,
    /// The editor a preview window is being opened for, set just before the window is requested.
    pending_preview: Option<usize>,
}

struct Editor {
    app: app::App,
    ctx: ui::Ctx,
}

impl Editors {
    /// Whether `slot` is a preview window rather than an editor.
    fn is_preview(&self, slot: usize) -> bool {
        self.slots.get(slot).and_then(|e| e.as_ref()).is_some_and(|e| e.app.preview_source.is_some())
    }

    /// Draws a preview window: the sprite of the editor in slot `src`, played by the window in `slot`.
    /// The two are borrowed out of the slots separately, so the sprite is shown without being copied. The
    /// window closes when its source has gone.
    fn frame_preview(
        &mut self,
        slot: usize,
        src: usize,
        f: &mut platform::Frame,
        mut input: platform::Input,
        time: f64,
        dt_ms: f64,
    ) {
        let (lo, hi) = self.slots.split_at_mut(slot.max(src));
        let (own, source) =
            if slot < src { (lo[slot].as_mut(), hi[0].as_ref()) } else { (hi[0].as_mut(), lo[src].as_ref()) };
        let (Some(editor), Some(source)) = (own, source) else {
            f.exit();
            return;
        };
        let (w, h) = f.size();
        let ctx = &mut editor.ctx;
        ctx.cv.resize(w, h);
        ctx.cv.scale = source.app.ui_scale;
        input.mx = (input.pmx as f32 / ctx.cv.scale).floor() as i32;
        input.my = (input.pmy as f32 / ctx.cv.scale).floor() as i32;
        ctx.inp = input;
        ctx.time = time;
        editor.app.advance_preview_window(&source.app, dt_ms);
        ui::draw_preview_window(&mut editor.app, &source.app, &mut editor.ctx);
        f.present(&editor.ctx.cv.buf);
        f.set_title(&format!("Preview: {}", source.app.title()));
        f.set_cursor(editor.ctx.cursor);
    }
}

impl platform::Program for Editors {
    fn open_window(&mut self, first: bool) -> usize {
        let slot = self.slots.len();
        if let Some(src) = self.pending_preview.take() {
            // A preview window has no document of its own: it draws the sprite of its source window.
            let mut app = app::App::new();
            app.themes = settings::load_themes();
            app.apply_settings(&self.settings);
            app.preview_source = Some(src);
            let (w, h) = self.settings.window;
            self.slots.push(Some(Editor { app, ctx: ui::Ctx::new(renderer::Canvas::new(w, h)) }));
            return slot;
        }
        let mut app = app::App::new();
        app.themes = settings::load_themes();
        app.apply_settings(&self.settings);
        app.brush_presets = brushes::load_library();
        app.palette_presets = palette::load_presets();
        app.autosave = true;
        // Recovery files are named after the window, so windows don't share them.
        app.recovery_tag = format!("{}-{slot}", std::process::id());
        if first {
            for f in &self.startup {
                app.open_path(f);
            }
            app.check_recovery();
        }
        let (w, h) = self.settings.window;
        let ctx = ui::Ctx::new(renderer::Canvas::new(w, h));
        self.slots.push(Some(Editor { app, ctx }));
        slot
    }

    fn frame(&mut self, slot: usize, f: &mut platform::Frame, mut input: platform::Input, time: f64, dt_ms: f64) {
        if let Some(src) = self.slots[slot].as_ref().and_then(|e| e.app.preview_source) {
            self.frame_preview(slot, src, f, input, time, dt_ms);
            return;
        }
        let Some(editor) = self.slots[slot].as_mut() else { return };
        let (app, ctx) = (&mut editor.app, &mut editor.ctx);
        let (w, h) = f.size();
        ctx.cv.resize(w, h);
        let scale = ctx.cv.scale;
        input.mx = (input.pmx as f32 / scale).floor() as i32;
        input.my = (input.pmy as f32 / scale).floor() as i32;
        ctx.inp = input;
        ctx.time = time;

        let open_preview = std::mem::take(&mut app.open_preview_window);
        app.handle_keys(&ctx.inp);
        app.tick(dt_ms);
        ui::draw(app, ctx);
        for cmd in std::mem::take(&mut ctx.cmds) {
            app.run(cmd);
        }
        // Painting happens while drawing, after the start-of-frame sync, so sync the edits made this frame.
        app.end_frame();

        f.present(&ctx.cv.buf);
        f.set_title(&app.title());
        f.set_cursor(ctx.cursor);
        for r in app.window_requests.drain(..) {
            f.request(r);
        }
        app.maximized = f.is_maximized();
        app.fullscreen = f.is_fullscreen();
        if app.settings_dirty {
            app.settings_dirty = false;
            app.settings(f.size()).save().ok();
        }
        if app.quit {
            f.exit();
        }
        if open_preview {
            self.pending_preview = Some(slot);
            f.request(platform::WindowRequest::OpenWindow);
        }
    }

    fn close_requested(&mut self, slot: usize) -> bool {
        if self.is_preview(slot) {
            return true;
        }
        let Some(editor) = self.slots[slot].as_mut() else { return true };
        if editor.app.any_dirty() {
            // Same as File › Quit: asks about unsaved changes first.
            editor.app.run(app::Cmd::Quit);
            false
        } else {
            true
        }
    }

    fn window_closed(&mut self, slot: usize, size: (usize, usize)) {
        // A preview window keeps no recovery or settings of its own.
        if self.is_preview(slot) {
            self.slots[slot] = None;
            return;
        }
        let Some(editor) = self.slots[slot].take() else { return };
        let app = &editor.app;
        // Anything still unsaved (for example after a crash of the desktop
        // session) is kept for recovery next time.
        if app.any_dirty() {
            if let Err(e) = app.write_recovery() {
                eprintln!("sprixel: could not keep a recovery copy: {e}");
            }
        } else {
            app.clear_recovery();
        }
        if let Err(e) = app.settings(size).save() {
            eprintln!("sprixel: could not save settings: {e}");
        }
    }
}
