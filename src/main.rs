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
mod effects;
mod fonts;
mod formats;
mod handles;
mod history;
mod icc;
mod icons;
mod layers;
mod palette;
mod platform;
mod plugins;
mod renderer;
mod scripting;
mod selection;
mod settings;
mod sheet;
mod tilemap;
mod timeline;
mod tools;
mod ui;
mod update;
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
    let px = ctx.cv.buffer().iter().map(|&c| [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]).collect();
    let img = doc::Image::from_pixels(ctx.cv.w as usize, ctx.cv.h as usize, px);
    if let Err(e) = formats::save_png(out, &img) {
        eprintln!("sprixel: {e}");
        std::process::exit(1);
    }
}

fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|a| a == "--convert") {
        std::process::exit(convert_command(&args[1..]));
    }
    if args.first().is_some_and(|a| a == "--screenshot") {
        let Some(out) = args.get(1) else {
            eprintln!("sprixel: --screenshot needs a file to write\n{USAGE}");
            std::process::exit(2);
        };
        screenshot(std::path::Path::new(out), args.get(2).map(std::path::Path::new));
        return;
    }
    match args.first().and_then(|a| a.to_str()) {
        Some("--help" | "-h") => {
            println!("{USAGE}");
            return;
        }
        Some("--version" | "-V") => {
            println!("sprixel {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some(opt) if opt.starts_with("--") => {
            eprintln!("sprixel: {opt} is not an option\n{USAGE}");
            std::process::exit(2);
        }
        _ => {}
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

/// How Sprixel is started, for `--help` and after a bad command line.
const USAGE: &str = "usage: sprixel [FILE]                                 open the editor, with FILE if given
       sprixel --convert FORMAT [OPTIONS] FILE...    convert, resize, script and export without a window
                                                     (sprixel --convert --help lists the options)
       sprixel --screenshot OUT.png [FILE]           render the editor to an image without a window
       sprixel --help | --version

Exit status: 0 on success, 1 when a file could not be read or written, 2 for a bad command line.";

/// How `--convert` explains itself, for `--help` and after a bad command line.
const CONVERT_USAGE: &str = "usage: sprixel --convert FORMAT [OPTIONS] FILE...

FORMAT is png, bmp, tga, jpg, pcx, gif (animated), sprixel (a project) or sheet (a sprite sheet PNG).
Each file is read, its scripts are run, it is resized, then it is written beside it or in --out.

  --out DIR          write into DIR instead of beside each file
  --script FILE.lua  run a Lua script on each sprite first; give it again for more, run in order
  --resize WxH       resize each sprite to W by H pixels (nearest neighbour)
  --scale N          scale each sprite by a whole number, 1 to 16
  --layout L         sheet layout: row, column, grid or packed (sheet only)
  --columns N        frames per row in the grid layout, 1 to 64 (sheet only)
  --padding N        empty margin around the sheet, 0 to 32 (sheet only)
  --spacing N        gap between frames, 0 to 32 (sheet only)
  --trim             crop each frame to its pixels (sheet only)
  --json             write NAME-sheet.json with the frames' places and durations (sheet only)
  --quiet            print only errors
  --help             print this and stop

Exit status: 0 when every file converted, 1 when one or more failed, 2 for a bad command line.";

/// The largest `--scale`.
const MAX_SCALE: usize = 16;

/// How each sprite is resized before it is written.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Resize {
    To(usize, usize),
    Scale(usize),
}

/// A `--convert` run, as read from the command line: what to write, where, and what to do to each file first.
#[derive(Debug)]
struct ConvertJob {
    format: String,
    out_dir: Option<std::path::PathBuf>,
    /// Each script's name and source, run in order on every sprite.
    scripts: Vec<(String, String)>,
    resize: Option<Resize>,
    sheet: sheet::SheetOptions,
    quiet: bool,
    files: Vec<std::path::PathBuf>,
}

/// Reads a `--convert` command line. An error is a message about the command line itself.
fn parse_convert(args: &[std::ffi::OsString]) -> Result<ConvertJob, String> {
    let mut args = args.iter();
    let format = match args.next().and_then(|f| f.to_str()).map(str::to_ascii_lowercase) {
        Some(f) if ["png", "bmp", "tga", "jpg", "jpeg", "pcx", "gif", "sprixel", "sheet"].contains(&f.as_str()) => f,
        Some(f) => return Err(format!("{} is not a format", f)),
        None => return Err("give a format".into()),
    };
    let mut job = ConvertJob {
        format,
        out_dir: None,
        scripts: Vec::new(),
        resize: None,
        sheet: sheet::SheetOptions::default(),
        quiet: false,
        files: Vec::new(),
    };
    let mut sheet_option = None;
    let number = |v: Option<&std::ffi::OsString>, opt: &str, lo: usize, hi: usize| -> Result<usize, String> {
        match v.and_then(|v| v.to_str()).and_then(|v| v.parse::<usize>().ok()) {
            Some(n) if (lo..=hi).contains(&n) => Ok(n),
            _ => Err(format!("{opt} needs a number from {lo} to {hi}")),
        }
    };
    while let Some(arg) = args.next() {
        match arg.to_str().unwrap_or("") {
            "--out" => job.out_dir = Some(args.next().ok_or("--out needs a folder")?.into()),
            "--script" => {
                let path = std::path::PathBuf::from(args.next().ok_or("--script needs a file")?);
                let source = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                job.scripts.push((scripting::script_label(&path), source));
            }
            "--resize" => {
                let text = args.next().and_then(|v| v.to_str()).unwrap_or("");
                let size = text.split_once(['x', 'X']).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                match size {
                    Some((w, h)) if (1..=app::MAX_SIDE).contains(&w) && (1..=app::MAX_SIDE).contains(&h) => {
                        job.resize = Some(Resize::To(w, h))
                    }
                    _ => return Err(format!("--resize needs WIDTHxHEIGHT, each 1 to {}", app::MAX_SIDE)),
                }
            }
            "--scale" => job.resize = Some(Resize::Scale(number(args.next(), "--scale", 1, MAX_SCALE)?)),
            "--layout" => {
                let name = args.next().and_then(|v| v.to_str()).unwrap_or("").to_ascii_lowercase();
                job.sheet.layout = sheet::Layout::ALL
                    .into_iter()
                    .find(|l| l.name() == name)
                    .ok_or("--layout needs row, column, grid or packed")?;
                sheet_option = Some("--layout");
            }
            "--columns" => {
                job.sheet.columns = number(args.next(), "--columns", 1, sheet::MAX_COLUMNS)?;
                sheet_option = Some("--columns");
            }
            "--padding" => {
                job.sheet.padding = number(args.next(), "--padding", 0, sheet::MAX_GAP)?;
                sheet_option = Some("--padding");
            }
            "--spacing" => {
                job.sheet.spacing = number(args.next(), "--spacing", 0, sheet::MAX_GAP)?;
                sheet_option = Some("--spacing");
            }
            "--trim" => {
                job.sheet.trim = true;
                sheet_option = Some("--trim");
            }
            "--json" => {
                job.sheet.json = true;
                sheet_option = Some("--json");
            }
            "--quiet" => job.quiet = true,
            opt if opt.starts_with("--") => return Err(format!("{opt} is not an option")),
            _ => job.files.push(arg.into()),
        }
    }
    if let (Some(opt), false) = (sheet_option, job.format == "sheet") {
        return Err(format!("{opt} is only for the sheet format"));
    }
    if job.files.is_empty() {
        return Err("give at least one file".into());
    }
    Ok(job)
}

/// Reads one file, runs the job's scripts on it and resizes it, then writes it. Returns how many files were
/// written, and what the scripts printed.
fn convert_one(job: &ConvertJob, file: &std::path::Path) -> Result<(usize, Vec<String>), String> {
    let (mut sprite, palette) = formats::load_with_palette(file)?;
    let mut palette = palette.unwrap_or_else(|| sprite.colours_used().into_iter().take(256).collect());
    let mut printed = Vec::new();
    if !job.scripts.is_empty() {
        let mut app = app::App::new();
        app.doc = sprite;
        app.palette = palette;
        for (name, source) in &job.scripts {
            let out = app.run_script(source, name).map_err(|e| format!("{name}: {e}"))?;
            if !out.is_empty() {
                printed.push(format!("{name}: {out}"));
            }
        }
        sprite = std::mem::replace(&mut app.doc, doc::Sprite::new(1, 1));
        palette = std::mem::take(&mut app.palette);
    }
    match job.resize {
        Some(Resize::To(w, h)) => sprite.map_cels(w, h, |c| c.scaled(w, h)),
        Some(Resize::Scale(n)) if n > 1 => {
            let (w, h) = (sprite.w * n, sprite.h * n);
            if w > app::MAX_SIDE || h > app::MAX_SIDE {
                return Err(format!("scaled by {n} it would be over {} pixels a side", app::MAX_SIDE));
            }
            sprite.map_cels(w, h, |c| c.scaled(w, h));
        }
        _ => {}
    }
    let written = formats::write_converted(file, &sprite, &palette, &job.format, job.out_dir.as_deref(), &job.sheet)?;
    Ok((written, printed))
}

/// What converting one file gives: how many files were written and the script output to print.
type Converted = Result<(usize, Vec<String>), String>;

/// Converts every file of `job` on as many threads as the machine has (at most one per file), and returns each
/// file's result in the order the files were given. A conversion shares nothing with the others but the job, and
/// each worker takes the next file from an atomic counter and writes into that file's own slot.
fn convert_all(job: &ConvertJob) -> Vec<Converted> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Mutex, PoisonError};
    let slots: Vec<Mutex<Option<Converted>>> = job.files.iter().map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get).min(slots.len());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(file) = job.files.get(i) else { break };
                let result = convert_one(job, file);
                *slots[i].lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
            });
        }
    });
    slots
        .into_iter()
        .map(|slot| {
            slot.into_inner().unwrap_or_else(PoisonError::into_inner).unwrap_or_else(|| Err("not converted".into()))
        })
        .collect()
}

/// `sprixel --convert FORMAT [OPTIONS] FILE...` (see `CONVERT_USAGE`): converts each file without opening a
/// window, printing a numbered line for each. Returns the exit status: 0 when every file converted, 1 when one
/// did not, 2 for a bad command line.
fn convert_command(args: &[std::ffi::OsString]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{CONVERT_USAGE}");
        return 0;
    }
    let job = match parse_convert(args) {
        Ok(job) => job,
        Err(e) => {
            eprintln!("sprixel: {e}\n{CONVERT_USAGE}");
            return 2;
        }
    };
    if let Some(dir) = &job.out_dir {
        if let Err(e) = std::fs::create_dir_all(dir) {
            eprintln!("sprixel: {}: {e}", dir.display());
            return 1;
        }
    }
    let total = job.files.len();
    let mut failed = 0;
    // The files convert on several threads, and their reports still come out in the order given.
    for (i, (file, result)) in job.files.iter().zip(convert_all(&job)).enumerate() {
        let tag = format!("[{}/{total}] {}", i + 1, file.display());
        match result {
            Ok((n, printed)) => {
                if !job.quiet {
                    println!("{tag}: wrote {n} file{}", if n == 1 { "" } else { "s" });
                    for line in printed {
                        println!("    {line}");
                    }
                }
            }
            Err(e) => {
                eprintln!("sprixel: {tag}: {e}");
                failed += 1;
            }
        }
    }
    if !job.quiet && total > 1 {
        println!("{} of {total} converted", total - failed);
    }
    i32::from(failed > 0)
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
        f.present(&mut editor.ctx.cv);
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
        app.load_plugins();
        app.shortcut_profile_dir = settings::shortcut_profiles_dir();
        app.refresh_shortcut_profiles();
        app.autosave = true;
        // Recovery files are named after the window, so windows don't share them.
        app.recovery_tag = format!("{}-{slot}", std::process::id());
        if first {
            for f in &self.startup {
                app.open_path(f);
            }
            app.check_recovery();
            // One check per launch, from the first window, and only if Preferences allows it.
            if app.check_updates {
                app.start_update_check(false);
            }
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

        f.present(&mut ctx.cv);
        f.set_title(&app.title());
        f.set_cursor(ctx.cursor);
        for r in app.window_requests.drain(..) {
            f.request(r);
        }
        app.maximized = f.is_maximized();
        app.fullscreen = f.is_fullscreen();
        if app.settings_dirty {
            app.settings_dirty = false;
            let saved = app.settings(f.size());
            // Drawing pace is shared by every window, so the latest saved choice applies to all of them.
            self.settings.vsync = saved.vsync;
            self.settings.frame_rate = saved.frame_rate;
            saved.save().ok();
        }
        if app.quit {
            f.exit();
        }
        if open_preview {
            self.pending_preview = Some(slot);
            f.request(platform::WindowRequest::OpenWindow);
        }
    }

    fn pacing(&self) -> platform::Pacing {
        platform::Pacing { frames_per_second: self.settings.frame_rate, vsync: self.settings.vsync }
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
        let Some(mut editor) = self.slots[slot].take() else { return };
        // A save or export still running must land on disk before the marker is read below.
        editor.app.finish_background();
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

#[cfg(test)]
mod tests {
    use super::{convert_all, convert_command, parse_convert};
    use std::ffi::OsString;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sprixel-cli-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn s(p: &std::path::Path) -> String {
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn a_script_and_a_scale_run_before_saving_a_project() {
        let dir = temp("project");
        let input = dir.join("art.png");
        crate::formats::save_image(&input, &crate::doc::Image::new(2, 2)).unwrap();
        let script = dir.join("dot.lua");
        std::fs::write(&script, "sprixel.set_pixel(1, 0, 255, 0, 0) print('dotted')").unwrap();
        let out = dir.join("out");
        let code = convert_command(&args(&[
            "sprixel",
            "--script",
            &s(&script),
            "--scale",
            "2",
            "--out",
            &s(&out),
            &s(&input),
        ]));
        assert_eq!(code, 0);
        let (sprite, _) = crate::formats::load_project(&out.join("art.sprixel")).unwrap();
        assert_eq!((sprite.w, sprite.h), (4, 4), "scaled after the script");
        assert_eq!(sprite.frames[0].cels[0].get(3, 1), [255, 0, 0, 255], "the dot is 2 by 2 now");
        assert_eq!(sprite.frames[0].cels[0].get(1, 1)[3], 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_sprite_sheet_and_its_json_are_written() {
        let dir = temp("sheet");
        let input = dir.join("walk.sprixel");
        let mut sprite = crate::doc::Sprite::new(3, 2);
        sprite.new_frame_after(0);
        crate::formats::save_project(&input, &sprite, &[]).unwrap();
        let code =
            convert_command(&args(&["sheet", "--layout", "row", "--spacing", "1", "--json", "--quiet", &s(&input)]));
        assert_eq!(code, 0);
        let sheet = crate::formats::load_image(&dir.join("walk-sheet.png")).unwrap();
        assert_eq!((sheet.w, sheet.h), (3 + 1 + 3, 2), "two frames in a row with a gap");
        let json = std::fs::read_to_string(dir.join("walk-sheet.json")).unwrap();
        assert!(json.contains("walk-sheet.png"), "the metadata names the image");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn bad_command_lines_and_failing_files_have_their_own_exit_status() {
        let dir = temp("errors");
        let input = dir.join("art.png");
        crate::formats::save_image(&input, &crate::doc::Image::new(2, 2)).unwrap();
        let i = s(&input);
        assert_eq!(convert_command(&args(&["--help"])), 0);
        for bad in [
            vec!["png", "--resize", "10", &i],
            vec!["png", "--resize", "0x5", &i],
            vec!["png", "--scale", "99", &i],
            vec!["png", "--script", "/no/such/script.lua", &i],
            vec!["png", "--json", &i],
            vec!["sheet", "--layout", "spiral", &i],
            vec!["png", "--frobnicate", &i],
        ] {
            assert_eq!(convert_command(&args(&bad)), 2, "{bad:?}");
        }
        let broken = dir.join("broken.lua");
        std::fs::write(&broken, "error('nope')").unwrap();
        let out = dir.join("out");
        assert_eq!(convert_command(&args(&["bmp", "--script", &s(&broken), "--out", &s(&out), &i])), 1);
        assert!(!out.join("art.bmp").exists(), "a file whose script fails is not written");
        let missing = s(&dir.join("missing.png"));
        assert_eq!(convert_command(&args(&["bmp", "--out", &s(&out), &i, &missing])), 1, "one of two failed");
        assert!(out.join("art.bmp").exists(), "the other was still written");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn convert_writes_each_file_in_the_chosen_folder_and_reports_bad_command_lines() {
        let dir = std::env::temp_dir().join(format!("sprixel-convert-{}", std::process::id()));
        let out = dir.join("out");
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("art.png");
        crate::formats::save_image(&input, &crate::doc::Image::new(2, 2)).unwrap();
        let input_s = input.to_string_lossy().into_owned();
        let out_s = out.to_string_lossy().into_owned();
        assert_eq!(convert_command(&args(&["bmp", "--out", &out_s, &input_s])), 0);
        assert!(out.join("art.bmp").exists());
        assert_eq!(convert_command(&args(&["xyz", &input_s])), 2, "an unknown format is a usage error");
        assert_eq!(convert_command(&args(&["png"])), 2, "no files is a usage error");
        assert_eq!(convert_command(&args(&["png", &input_s])), 1, "writing over the input is refused");
    }

    #[test]
    fn files_convert_on_several_threads_and_report_in_the_order_given() {
        let dir = temp("parallel");
        let out = dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let mut files = Vec::new();
        for i in 0..8u8 {
            let p = dir.join(format!("in{i}.png"));
            let mut img = crate::doc::Image::new(3, 3);
            img.set(0, 0, [i, 0, 0, 255]);
            crate::formats::save_image(&p, &img).unwrap();
            files.push(p);
        }
        // A file that is not a picture fails in its own place, and the others still convert.
        let broken = dir.join("broken.png");
        std::fs::write(&broken, b"not a picture").unwrap();
        files.insert(4, broken);

        let mut argv = vec![OsString::from("sprixel"), OsString::from("--out"), OsString::from(s(&out))];
        argv.extend(files.iter().map(|f| OsString::from(s(f))));
        let job = parse_convert(&argv).unwrap();
        let results = convert_all(&job);

        assert_eq!(results.len(), files.len(), "one result per file");
        assert!(results[4].is_err(), "the broken file is reported where it was given");
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 8);
        for i in 0..8u8 {
            let (sprite, _) = crate::formats::load_project(&out.join(format!("in{i}.sprixel"))).unwrap();
            assert_eq!(sprite.frames[0].cels[0].get(0, 0), [i, 0, 0, 255], "each file keeps its own pixel");
        }
    }
}
