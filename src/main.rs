//! Sprixel: a pixel-art and animation editor with a custom software-rendered UI.

mod animation;
mod app;
mod brushes;
mod canvas;
mod core;
mod cursor;
mod doc;
mod formats;
mod history;
mod icons;
mod layers;
mod palette;
mod platform;
mod renderer;
mod selection;
mod settings;
mod tools;
mod ui;

/// `sprixel --screenshot OUT.png [FILE]`: renders one frame of the UI at
/// 1280×820 without opening a window (used for docs and visual checks).
fn screenshot(out: &std::path::Path, file: Option<&std::path::Path>) {
    let mut app = app::App::new();
    if let Some(f) = file {
        app.open_path(f);
    }
    let mut ctx = ui::Ctx::new(renderer::Canvas::new(1280, 820, renderer::Fonts::load()));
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
    let (init_w, init_h) = settings.window;
    let mut platform = platform::Platform::new(init_w, init_h);

    let mut app = app::App::new();
    app.themes = settings::load_themes();
    app.apply_settings(&settings);
    app.autosave = true;
    if let Some(path) = args.first() {
        app.open_path(std::path::Path::new(path));
    } else if settings.restore_session {
        // Reopen the tabs from last time, then return to the one that was active.
        for f in settings.open_files.iter().filter(|p| p.exists()) {
            app.open_path(f);
        }
        if let Some(last) = settings.last_file.as_ref().filter(|p| p.exists()) {
            app.open_path(last);
        }
    }
    app.check_recovery();
    let mut ctx = ui::Ctx::new(renderer::Canvas::new(init_w, init_h, renderer::Fonts::load()));
    ctx.hot = platform.hot;

    while platform.is_open() && !app.quit {
        let (w, h) = platform.size();
        ctx.cv.resize(w, h);
        let (input, t, dt_ms) = platform.poll(ctx.cv.scale);
        ctx.inp = input;
        ctx.time = t;

        app.handle_keys(&ctx.inp);
        app.tick(dt_ms);
        ui::draw(&mut app, &mut ctx);
        for cmd in std::mem::take(&mut ctx.cmds) {
            app.run(cmd);
        }

        platform.present(&ctx.cv.buf, w, h);
        platform.set_title(&app.title());
        platform.set_cursor(ctx.cursor);
        if app.settings_dirty {
            app.settings_dirty = false;
            app.settings(platform.size()).save().ok();
        }
    }

    // Unsaved work (including after closing the window with its title-bar
    // button, which can't be intercepted) is kept for recovery next time.
    if app.any_dirty() {
        if let Err(e) = app.write_recovery() {
            eprintln!("sprixel: could not keep a recovery copy: {e}");
        }
    } else {
        app.clear_recovery();
    }
    if let Err(e) = app.settings(platform.size()).save() {
        eprintln!("sprixel: could not save settings: {e}");
    }
}
