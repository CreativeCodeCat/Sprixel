//! Persistent settings, the recent-files list, and crash-recovery files.
//!
//! Settings live in `$XDG_CONFIG_HOME/sprixel/settings.lua` (default
//! `~/.config/sprixel/`), a Lua script that returns a table of the settings. An older
//! `settings.conf` is read once and replaced by `settings.lua` at startup. The history (recent files,
//! files open in tabs, the last file) lives beside the recovery files in
//! `$XDG_STATE_HOME/sprixel/history.json`. The recovery copy of unsaved work
//! is kept there too. On Windows all use `%APPDATA%\Sprixel`.

use crate::app::{App, Modal, ModalKind};
use crate::core::rgba_to_u32;
use crate::core::Rgba;
use crate::doc::Sprite;
use crate::formats;
use crate::palette::{hex, parse_hex};
use crate::ui::{Theme, WorkspaceLayout};
use std::path::{Path, PathBuf};

pub const MAX_RECENT: usize = 8;

/// Runs a settings script and returns the `key = value` lines of the table it returns, the same
/// form as `Settings::to_text`. The script gets no file, process or package access, and is
/// stopped if it runs for too long.
pub fn lua_to_text(script: &str) -> Result<String, String> {
    use mlua::{HookTriggers, Lua, LuaOptions, StdLib, Value};
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::new()).map_err(|e| e.to_string())?;
    let globals = lua.globals();
    for name in ["dofile", "loadfile", "load", "require"] {
        globals.raw_set(name, Value::Nil).map_err(|e| e.to_string())?;
    }
    lua.set_hook(HookTriggers::default().every_nth_instruction(10_000_000), |_, _| {
        Err(mlua::Error::runtime("the script ran for too long"))
    })
    .map_err(|e| e.to_string())?;
    let table: mlua::Table = lua.load(script).eval().map_err(|e| e.to_string())?;
    let mut out = String::new();
    for pair in table.pairs::<String, Value>() {
        let (key, value) = pair.map_err(|e| e.to_string())?;
        add_setting(&mut out, &key, value, true)?;
    }
    Ok(out)
}

/// Adds the lines for one setting. At the top, a table without list items is a group whose keys are
/// the setting names. Anywhere else a table is a list, with one line per item.
fn add_setting(out: &mut String, key: &str, value: mlua::Value, top: bool) -> Result<(), String> {
    use mlua::Value;
    match value {
        Value::Table(t) if top && t.raw_len() == 0 => {
            for pair in t.pairs::<String, Value>() {
                let (name, v) = pair.map_err(|e| e.to_string())?;
                add_setting(out, &name, v, false)?;
            }
        }
        Value::Table(list) => {
            for item in list.sequence_values::<Value>() {
                out.push_str(&format!("{key} = {}\n", lua_scalar(item.map_err(|e| e.to_string())?, key)?));
            }
        }
        other => out.push_str(&format!("{key} = {}\n", lua_scalar(other, key)?)),
    }
    Ok(())
}

/// The group a setting is listed under in settings.lua. Unknown keys go under "other".
fn category(key: &str) -> &'static str {
    match key {
        "frames_advanced" | "loop" => "animation",
        "grid_size" | "rulers" | "show_grid" | "show_tile_grid" | "show_transparent" | "snap_to_grid" => "canvas",
        "brush" | "contiguous_fill" | "pixel_perfect" | "undo_steps" => "editing",
        "autosave_seconds" | "restore_session" | "check_updates" => "files",
        "middle_button"
        | "right_button"
        | "back_button"
        | "forward_button"
        | "side_buttons"
        | "pen_barrel_button"
        | "pen_barrel_button_2"
        | "wheel" => "mouse",
        "custom_title_bar" | "file_dialogs" | "frame_rate" | "theme" | "ui_scale" | "vsync" | "window" => "interface",
        "layout" | "saved_layout" => "layout",
        "shortcut" => "keys",
        "onion_after" | "onion_before" | "onion_current_only" | "onion_in_front" | "onion_mode" | "onion_opacity"
        | "onion_skin" | "onion_tint" => "onion_skin",
        "default_palette" => "palette",
        _ => "other",
    }
}

/// A settings value as text: booleans, numbers and strings. Anything else is an error.
fn lua_scalar(v: mlua::Value, key: &str) -> Result<String, String> {
    use mlua::Value;
    let text = match v {
        Value::Boolean(b) => b.to_string(),
        Value::Integer(i) => i.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.to_str().map_err(|e| e.to_string())?.to_string(),
        _ => return Err(format!("{key} must be a boolean, a number or a string")),
    };
    if text.contains('\n') {
        return Err(format!("{key} must be on one line"));
    }
    Ok(text)
}

/// A settings value written as a Lua literal: numbers and booleans bare, anything else quoted.
fn lua_literal(v: &str) -> String {
    let bare = v == "true" || v == "false" || v.parse::<i64>().ok().filter(|n| n.to_string() == v).is_some();
    if bare {
        v.to_string()
    } else {
        format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

fn base_dir(xdg_var: &str, home_fallback: &str) -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(xdg_var).filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir).join("sprixel"));
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(home).join(home_fallback).join("sprixel"));
    }
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Sprixel"))
}

/// The folder for data the user adds, such as palette presets: `~/.local/share/sprixel`.
pub fn data_dir() -> Option<PathBuf> {
    base_dir("XDG_DATA_HOME", ".local/share")
}

pub fn config_dir() -> Option<PathBuf> {
    base_dir("XDG_CONFIG_HOME", ".config")
}

pub fn state_dir() -> Option<PathBuf> {
    base_dir("XDG_STATE_HOME", ".local/state")
}

/// The folder of saved shortcut profiles: `shortcuts` in the config folder.
pub fn shortcut_profiles_dir() -> Option<PathBuf> {
    config_dir().map(|d| d.join("shortcuts"))
}

/// Whether `name` can name a shortcut profile: 1 to 40 letters, digits, spaces, dashes or underscores.
pub fn valid_profile_name(name: &str) -> bool {
    let t = name.trim();
    !t.is_empty() && t.chars().count() <= 40 && t.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
}

/// The names of the saved shortcut profiles in `dir` (the `.txt` files), sorted.
pub fn list_shortcut_profiles(dir: &std::path::Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "txt"))
        .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(String::from))
        .filter(|n| valid_profile_name(n))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.truncate(200);
    names
}

/// Reads a shortcut profile: one `command|chord` line per command. Unknown commands and chords that cannot be read
/// are skipped.
pub fn read_shortcut_profile(path: &std::path::Path) -> Result<Vec<(String, Option<crate::platform::Chord>)>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("could not read the profile: {e}"))?;
    Ok(text
        .lines()
        .filter_map(|line| {
            let (id, chord) = line.split_once('|')?;
            let known = crate::app::REBINDABLE.iter().any(|(name, _, _, _)| *name == id.trim());
            let chord = parse_shortcut_value(chord)?;
            known.then(|| (id.trim().to_string(), chord))
        })
        .collect())
}

/// A shortcut as the files write it: a chord, or nothing for a command that has no shortcut. None when
/// the text is neither.
pub fn parse_shortcut_value(text: &str) -> Option<Option<crate::platform::Chord>> {
    if text.trim().is_empty() {
        Some(None)
    } else {
        crate::platform::Chord::parse(text).map(Some)
    }
}

/// A shortcut as text: its chord, or nothing when the command has none.
pub fn shortcut_text(chord: Option<crate::platform::Chord>) -> String {
    chord.map(|c| c.text()).unwrap_or_default()
}

/// Writes a shortcut profile, creating its folder if need be.
pub fn write_shortcut_profile(
    path: &std::path::Path,
    entries: &[(String, Option<crate::platform::Chord>)],
) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("could not make the profiles folder: {e}"))?;
    }
    let text: String = entries.iter().map(|(id, c)| format!("{id}|{}\n", shortcut_text(*c))).collect();
    formats::write_atomically(path, text.as_bytes()).map_err(|e| format!("could not save the profile: {e}"))
}

/// The files Sprixel remembers between sessions, kept in `history.json`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    pub recent: Vec<PathBuf>,
    pub open_files: Vec<PathBuf>,
    pub last_file: Option<PathBuf>,
}

impl History {
    /// The history as JSON: `recent` and `open_files` are arrays of paths, and
    /// `last_file` is a path or `null`.
    pub fn to_json(&self) -> String {
        let paths = |v: &[PathBuf]| v.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>();
        let json = serde_json::json!({
            "recent": paths(&self.recent),
            "open_files": paths(&self.open_files),
            "last_file": self.last_file.as_ref().map(|p| p.to_string_lossy().into_owned()),
        });
        serde_json::to_string_pretty(&json).unwrap_or_default()
    }

    /// Reads history from JSON. Text that isn't a JSON object gives `None`; entries
    /// of the wrong type are skipped.
    pub fn from_json(text: &str) -> Option<Self> {
        let json: serde_json::Value = serde_json::from_str(text).ok()?;
        json.as_object()?;
        let list = |key: &str| -> Vec<PathBuf> {
            json.get(key)
                .and_then(|a| a.as_array())
                .into_iter()
                .flatten()
                .filter_map(|p| p.as_str())
                .filter(|p| !p.is_empty())
                .map(PathBuf::from)
                .collect()
        };
        let mut recent = list("recent");
        recent.truncate(MAX_RECENT);
        Some(Self {
            recent,
            open_files: list("open_files"),
            last_file: json.get("last_file").and_then(|p| p.as_str()).filter(|p| !p.is_empty()).map(PathBuf::from),
        })
    }

    /// The history as last saved, if there is a readable file.
    pub fn load() -> Option<Self> {
        let text = std::fs::read_to_string(history_path()?).ok()?;
        Self::from_json(&text)
    }

    pub fn save(&self) -> Result<(), String> {
        let path = history_path().ok_or("No state directory")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        formats::write_atomically(&path, self.to_json().as_bytes()).map_err(|e| e.to_string())
    }
}

/// Where the history is kept: `history.json` in the state folder.
pub fn history_path() -> Option<PathBuf> {
    state_dir().map(|d| d.join("history.json"))
}

const HISTORY_LIMIT: usize = 20;
type RecoveryPair = (PathBuf, PathBuf);

/// Only recognise Sprixel's numbered recovery files and the original unnumbered one.
fn recovery_pairs(dir: &Path) -> Vec<RecoveryPair> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else { continue };
        let numbered = stem.strip_prefix("recovery-").is_some_and(|suffix| {
            suffix.split(['-', '_']).all(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
        });
        if (stem == "recovery" || numbered)
            && p.extension().is_some_and(|e| e == "sprixel")
            && entry.file_type().is_ok_and(|t| t.is_file())
        {
            files.push((p.clone(), p.with_extension("txt")));
        }
    }
    files.sort();
    files
}

fn all_recovery_files() -> Vec<RecoveryPair> {
    state_dir().map_or_else(Vec::new, |d| recovery_pairs(&d))
}

fn modified(path: &Path) -> std::time::SystemTime {
    path.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH)
}

fn remove_pair(path: &Path) -> std::io::Result<()> {
    std::fs::remove_file(path)?;
    match std::fs::remove_file(path.with_extension("txt")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// The recovery copies of one window's unsaved tabs, taken from the window so they can be written on a thread
/// of its own. See `App::recovery_job`.
pub struct RecoveryJob {
    dir: PathBuf,
    tag: String,
    /// The copies this window wrote last time, in tab order.
    previous: Vec<(PathBuf, PathBuf)>,
    stamp: u128,
    /// For each unsaved tab, in order: its description and a copy of its sprite and palette.
    docs: Vec<(String, Sprite, Vec<Rgba>)>,
}

impl RecoveryJob {
    /// Writes the copies. Give changed snapshots fresh names so a failed autosave cannot mix up two tabs' files.
    /// Unchanged copies are kept, and the ones no longer needed are archived.
    pub fn run(self) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let mut keep = Vec::new();
        for (i, (description, sprite, palette)) in self.docs.iter().enumerate() {
            let bytes = formats::encode_project(sprite, palette)?;
            if let Some((p, m)) = self.previous.get(i) {
                if std::fs::read_to_string(m).is_ok_and(|t| t == *description)
                    && std::fs::read(p).is_ok_and(|old| old == bytes)
                {
                    keep.push(p.clone());
                    continue;
                }
            }
            let path = self.dir.join(format!("recovery-{}-{i:08}_{}.sprixel", self.tag, self.stamp));
            let meta = path.with_extension("txt");
            formats::write_atomically(&meta, description.as_bytes()).map_err(|e| e.to_string())?;
            if let Err(e) = formats::write_atomically(&path, &bytes) {
                std::fs::remove_file(meta).ok();
                return Err(e.to_string());
            }
        }
        for (p, _) in &self.previous {
            if !keep.contains(p) {
                archive(p).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
}

/// Publish the description first. A snapshot is visible only once its project arrives.
fn archive(path: &Path) -> std::io::Result<()> {
    let dir = path.parent().ok_or_else(|| std::io::Error::other("Missing state folder"))?.join("recovery-history");
    std::fs::create_dir_all(&dir)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let target = dir.join(format!("recovery-{}-{stamp}_{id}.sprixel", std::process::id()));
    let meta = path.with_extension("txt");
    let description = target.with_extension("txt");
    if meta.try_exists()? {
        formats::write_atomically(&description, &std::fs::read(&meta)?)?;
    }
    if let Err(e) = std::fs::rename(path, &target) {
        std::fs::remove_file(description).ok();
        return Err(e);
    }
    std::fs::remove_file(meta).ok();
    let mut history = recovery_pairs(&dir);
    history.sort_by_cached_key(|(p, _)| std::cmp::Reverse(modified(p)));
    for (p, _) in history.into_iter().skip(HISTORY_LIMIT) {
        remove_pair(&p)?;
    }
    Ok(())
}

/// The manager keeps a stable selection even if another window writes an autosave.
#[derive(Clone, Debug, PartialEq)]
pub struct RecoveryEntry {
    path: PathBuf,
    pub name: String,
    pub original: String,
    pub history: bool,
    pub modified: std::time::SystemTime,
}

fn recovery_entries() -> Vec<RecoveryEntry> {
    let mut files = orphaned_recovery_files();
    let pending = files.len();
    if let Some(dir) = state_dir() {
        files.extend(recovery_pairs(&dir.join("recovery-history")));
    }
    let mut entries: Vec<_> = files
        .into_iter()
        .enumerate()
        .map(|(i, (path, meta))| {
            let text = std::fs::read_to_string(meta).unwrap_or_default();
            let mut lines = text.lines();
            let original = lines.next().unwrap_or_default().to_string();
            let name = lines.next().filter(|n| !n.is_empty()).unwrap_or("Untitled").to_string();
            RecoveryEntry { modified: modified(&path), path, name, original, history: i >= pending }
        })
        .collect();
    entries.sort_by_key(|e| (e.history, std::cmp::Reverse(e.modified)));
    entries
}

/// The tag in a recovery file's name (`{pid}-{window}`), if it has one.
fn file_tag(p: &Path) -> Option<String> {
    let stem = p.file_stem()?.to_string_lossy().into_owned();
    let rest = stem.strip_prefix("recovery-")?;
    rest.rsplit_once('-').map(|(tag, _)| tag.to_string())
}

/// Whether the process that owns `tag` is still running.
fn window_running(tag: &str) -> bool {
    let Some(pid) = tag.split('-').next().and_then(|p| p.parse::<u32>().ok()) else { return false };
    if pid == std::process::id() {
        return true;
    }
    process_running(pid)
}

#[cfg(windows)]
fn process_running(pid: u32) -> bool {
    use std::os::windows::process::CommandExt;
    // Keep files out of the manager if the process list is unavailable.
    let Some(root) = std::env::var_os("SystemRoot") else { return true };
    let result = std::process::Command::new(PathBuf::from(root).join("System32/tasklist.exe"))
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .output();
    let Ok(output) = result else { return true };
    !output.status.success() || String::from_utf8_lossy(&output.stdout).lines().any(|line| line.starts_with('"'))
}

#[cfg(not(windows))]
fn process_running(pid: u32) -> bool {
    if Path::new("/proc").exists() {
        return Path::new(&format!("/proc/{pid}")).exists();
    }
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// The recovery files of one window.
pub fn recovery_files_of(tag: &str) -> Vec<(PathBuf, PathBuf)> {
    all_recovery_files().into_iter().filter(|(p, _)| file_tag(p).as_deref() == Some(tag)).collect()
}

/// Recovery files whose window is no longer running (or that came from an
/// older version): the unsaved work of windows that closed without saving.
pub fn orphaned_recovery_files() -> Vec<(PathBuf, PathBuf)> {
    let mut running = std::collections::HashMap::new();
    all_recovery_files()
        .into_iter()
        .filter(|(p, _)| file_tag(p).is_none_or(|t| !*running.entry(t.clone()).or_insert_with(|| window_running(&t))))
        .collect()
}

/// The frame rate a settings file may ask for: 0 (unlimited), or 15 to 240 frames a second.
pub fn clamp_frame_rate(n: u32) -> u32 {
    match n {
        0 => 0,
        1..=14 => 15,
        _ => n.min(240),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub show_grid: bool,
    /// Draws the edges of a tilemap layer's cells.
    pub show_tile_grid: bool,
    /// Spacing of the stronger grid lines, in sprite pixels.
    pub grid_size: u32,
    /// Snap guides and moved selections to grid lines.
    pub snap_to_grid: bool,
    pub show_transparent: bool,
    /// Rulers along the top and left edges of the canvas.
    pub show_rulers: bool,
    pub onion: bool,
    /// Onion skin frames before and after the current one (0 to 5).
    pub onion_before: i32,
    pub onion_after: i32,
    /// Whether the onion skin shows only the current layer.
    pub onion_current_only: bool,
    /// How the onion skin draws the frames around the current one.
    pub onion_mode: crate::animation::OnionMode,
    /// Whether the onion skin is drawn over the frame's pixels rather than behind them.
    pub onion_in_front: bool,
    /// How strong the onion skin is for a frame next to the current one, in percent.
    pub onion_opacity: i32,
    /// The colour the onion skin frames are tinted, or None for their own colours.
    pub onion_tint: Option<Rgba>,
    pub layout: WorkspaceLayout,
    /// The Frames panel shows animations as columns (Advanced) rather than one strip (Basic).
    pub frames_advanced: bool,
    /// Named layouts saved from the Window menu.
    pub saved_layouts: Vec<(String, WorkspaceLayout)>,
    /// Shortcuts changed from their built-in ones, as (command name, chord).
    pub shortcuts: Vec<(String, Option<crate::platform::Chord>)>,
    pub brush: i32,
    pub pixel_perfect: bool,
    pub contiguous: bool,
    pub ui_scale: f32,
    pub window: (usize, usize),
    pub recent: Vec<PathBuf>,
    pub theme: String,
    /// Open and Save use Sprixel's own file selector (`file_dialogs = sprixel`) rather than the system's.
    pub file_dialogs: bool,
    /// Seconds between recovery autosaves; 0 turns the timer off.
    pub autosave_secs: u32,
    pub undo_limit: usize,
    /// Reopen `last_file` at startup.
    pub restore_session: bool,
    /// Check the website for a newer release when Sprixel starts (see update.rs).
    pub check_updates: bool,
    /// Presentation waits for the display's refresh (VSync) where the GPU path supports it.
    pub vsync: bool,
    /// Frames drawn per second; 0 draws as often as the loop allows. See [`clamp_frame_rate`].
    pub frame_rate: u32,
    /// The mouse wheel scrolls the canvas instead of zooming it.
    pub wheel_scrolls: bool,
    /// A pen or touch that reports pressure sets the Brush's size from it.
    pub pressure_size: bool,
    /// A pen's tilt or rotation sets the Brush's nib angle.
    pub pen_nib_angle: bool,
    /// What the middle and right mouse buttons do on the canvas.
    pub middle_button: crate::tools::ButtonAction,
    pub back_button: crate::tools::ButtonAction,
    pub forward_button: crate::tools::ButtonAction,
    /// Whether Preferences shows the back and forward button rows. None until a press or the checkbox decides it.
    pub side_buttons: Option<bool>,
    /// What holding the pen's barrel button with the tip does on the canvas. None leaves it as it was.
    pub pen_barrel_button: Option<crate::tools::ButtonAction>,
    pub pen_barrel_button_2: Option<crate::tools::ButtonAction>,
    pub right_button: crate::tools::ButtonAction,
    /// The active document's file.
    pub last_file: Option<PathBuf>,
    /// Files open in tabs, in order.
    pub open_files: Vec<PathBuf>,
    /// Sprixel's own title bar instead of the system one.
    pub custom_title_bar: bool,
    /// The palette new sprites start with, set from the palette menu. Empty means the built-in one.
    pub default_palette: Vec<Rgba>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            show_grid: true,
            show_tile_grid: true,
            grid_size: 8,
            snap_to_grid: false,
            show_transparent: true,
            show_rulers: false,
            onion: false,
            onion_before: 1,
            onion_after: 1,
            onion_current_only: false,
            onion_mode: crate::animation::OnionMode::Normal,
            onion_in_front: false,
            onion_opacity: 50,
            onion_tint: None,
            layout: WorkspaceLayout::default(),
            frames_advanced: false,
            saved_layouts: Vec::new(),
            shortcuts: Vec::new(),
            brush: 1,
            pixel_perfect: false,
            contiguous: true,
            ui_scale: 1.0,
            window: (1280, 820),
            recent: Vec::new(),
            theme: "Dark".into(),
            file_dialogs: false,
            autosave_secs: 30,
            undo_limit: 200,
            restore_session: true,
            check_updates: true,
            vsync: true,
            frame_rate: 60,
            wheel_scrolls: false,
            pressure_size: false,
            pen_nib_angle: false,
            middle_button: crate::tools::ButtonAction::Pan,
            back_button: crate::tools::ButtonAction::Nothing,
            forward_button: crate::tools::ButtonAction::Nothing,
            side_buttons: None,
            pen_barrel_button: None,
            pen_barrel_button_2: None,
            right_button: crate::tools::ButtonAction::Secondary,
            last_file: None,
            open_files: Vec::new(),
            custom_title_bar: true,
            default_palette: Vec::new(),
        }
    }
}

impl Settings {
    pub fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let (key, v) = (key.trim(), value.trim());
            let flag = v == "true";
            match key {
                "show_grid" => s.show_grid = flag,
                "show_tile_grid" => s.show_tile_grid = flag,
                "snap_to_grid" => s.snap_to_grid = flag,
                "grid_size" => {
                    if let Ok(n) = v.parse::<u32>() {
                        s.grid_size = n.clamp(2, 64);
                    }
                }
                "show_transparent" => s.show_transparent = flag,
                "rulers" => s.show_rulers = flag,
                "onion_skin" => s.onion = flag,
                "onion_before" => s.onion_before = v.parse::<i32>().unwrap_or(1).clamp(0, crate::app::ONION_MAX),
                "onion_after" => s.onion_after = v.parse::<i32>().unwrap_or(1).clamp(0, crate::app::ONION_MAX),
                "onion_current_only" => s.onion_current_only = flag,
                "onion_mode" => s.onion_mode = crate::animation::OnionMode::from_key(v).unwrap_or_default(),
                "onion_in_front" => s.onion_in_front = flag,
                "onion_opacity" => s.onion_opacity = v.parse::<i32>().unwrap_or(50).clamp(0, 100),
                "onion_tint" => s.onion_tint = parse_hex(v.trim()),
                // Before layouts existed, collapsed panels were stored one by one.
                "layers_collapsed" => s.layout.layers_collapsed = flag,
                "frames_collapsed" => s.layout.frames_collapsed = flag,
                "frames_advanced" => s.frames_advanced = flag,
                "palette_collapsed" => s.layout.palette_collapsed = flag,
                "layout" => {
                    if let Some(l) = WorkspaceLayout::parse(v) {
                        s.layout = l;
                    }
                }
                "shortcut" => {
                    let parsed = v.split_once('|').and_then(|(id, chord)| {
                        let known = crate::app::REBINDABLE.iter().any(|(name, _, _, _)| *name == id);
                        let chord = parse_shortcut_value(chord)?;
                        known.then(|| (id.to_string(), chord))
                    });
                    if let Some(entry) = parsed {
                        s.shortcuts.retain(|(id, _)| *id != entry.0);
                        s.shortcuts.push(entry);
                    }
                }
                "saved_layout" => {
                    if let Some((name, l)) = v.split_once('|') {
                        if let (false, Some(l)) = (name.trim().is_empty(), WorkspaceLayout::parse(l)) {
                            s.saved_layouts.push((name.trim().to_string(), l));
                        }
                    }
                }
                "pixel_perfect" => s.pixel_perfect = flag,
                "default_palette" => s.default_palette = v.split(',').filter_map(parse_hex).collect(),
                "contiguous_fill" => s.contiguous = flag,
                "brush" => {
                    if let Ok(n) = v.parse::<i32>() {
                        s.brush = n.clamp(1, 8);
                    }
                }
                "ui_scale" => {
                    if let Ok(f) = v.parse::<f32>() {
                        s.ui_scale = f.clamp(1.0, 3.0);
                    }
                }
                "window" => {
                    if let Some((w, h)) = v.split_once('x') {
                        if let (Ok(w), Ok(h)) = (w.trim().parse::<usize>(), h.trim().parse::<usize>()) {
                            s.window = (w.clamp(480, 16384), h.clamp(360, 16384));
                        }
                    }
                }
                "theme" => {
                    if !v.is_empty() {
                        s.theme = v.to_string();
                    }
                }
                "file_dialogs" => s.file_dialogs = v == "sprixel",
                "autosave_seconds" => {
                    if let Ok(n) = v.parse::<u32>() {
                        s.autosave_secs = n.min(3600);
                    }
                }
                "undo_steps" => {
                    if let Ok(n) = v.parse::<usize>() {
                        s.undo_limit = n.clamp(0, 1000);
                    }
                }
                "restore_session" => s.restore_session = flag,
                "check_updates" => s.check_updates = flag,
                "vsync" => s.vsync = flag,
                "frame_rate" => {
                    if let Ok(n) = v.parse::<u32>() {
                        s.frame_rate = clamp_frame_rate(n);
                    }
                }
                "wheel" => s.wheel_scrolls = v == "scroll",
                "pressure_size" => s.pressure_size = flag,
                "pen_nib_angle" => s.pen_nib_angle = flag,
                "side_buttons" => s.side_buttons = Some(flag),
                "pen_barrel_button" => {
                    let choice = crate::tools::ButtonAction::from_key(v);
                    if let Some(a) = choice.filter(|a| crate::tools::ButtonAction::SIDE.contains(a)) {
                        s.pen_barrel_button = Some(a);
                    }
                }
                "pen_barrel_button_2" => {
                    let choice = crate::tools::ButtonAction::from_key(v);
                    if let Some(a) = choice.filter(|a| crate::tools::ButtonAction::SIDE.contains(a)) {
                        s.pen_barrel_button_2 = Some(a);
                    }
                }
                "middle_button" => {
                    let choice = crate::tools::ButtonAction::from_key(v);
                    if let Some(a) = choice.filter(|a| crate::tools::ButtonAction::MIDDLE.contains(a)) {
                        s.middle_button = a;
                    }
                }
                "right_button" => {
                    let choice = crate::tools::ButtonAction::from_key(v);
                    if let Some(a) = choice.filter(|a| crate::tools::ButtonAction::RIGHT.contains(a)) {
                        s.right_button = a;
                    }
                }
                "back_button" => {
                    if let Some(a) = crate::tools::ButtonAction::from_key(v) {
                        s.back_button = a;
                    }
                }
                "forward_button" => {
                    if let Some(a) = crate::tools::ButtonAction::from_key(v) {
                        s.forward_button = a;
                    }
                }
                "custom_title_bar" => s.custom_title_bar = flag,
                // Older versions kept the history here. It is read once and then moves to history.json.
                "last_file" => s.last_file = (!v.is_empty()).then(|| PathBuf::from(v)),
                "open_file" => {
                    if !v.is_empty() {
                        s.open_files.push(PathBuf::from(v));
                    }
                }
                "recent" if !v.is_empty() && s.recent.len() < MAX_RECENT => s.recent.push(PathBuf::from(v)),
                _ => {}
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        let mut t = String::from("# Sprixel settings (rewritten when Sprixel exits)\n");
        let mut kv = |k: &str, v: String| t.push_str(&format!("{k} = {v}\n"));
        kv("show_grid", self.show_grid.to_string());
        kv("show_tile_grid", self.show_tile_grid.to_string());
        kv("snap_to_grid", self.snap_to_grid.to_string());
        kv("grid_size", self.grid_size.to_string());
        kv("show_transparent", self.show_transparent.to_string());
        kv("rulers", self.show_rulers.to_string());
        kv("onion_skin", self.onion.to_string());
        kv("onion_before", self.onion_before.to_string());
        kv("onion_after", self.onion_after.to_string());
        kv("onion_current_only", self.onion_current_only.to_string());
        kv("onion_mode", self.onion_mode.key().to_string());
        kv("onion_in_front", self.onion_in_front.to_string());
        kv("onion_opacity", self.onion_opacity.to_string());
        kv("onion_tint", self.onion_tint.map_or("natural".to_string(), hex));
        kv("layout", self.layout.to_text());
        kv("frames_advanced", self.frames_advanced.to_string());
        for (id, chord) in &self.shortcuts {
            kv("shortcut", format!("{id}|{}", shortcut_text(*chord)));
        }
        for (name, l) in &self.saved_layouts {
            kv("saved_layout", format!("{name}|{}", l.to_text()));
        }
        kv("brush", self.brush.to_string());
        kv("pixel_perfect", self.pixel_perfect.to_string());
        kv("contiguous_fill", self.contiguous.to_string());
        kv("ui_scale", self.ui_scale.to_string());
        kv("window", format!("{}x{}", self.window.0, self.window.1));
        kv("theme", self.theme.clone());
        kv("file_dialogs", if self.file_dialogs { "sprixel" } else { "system" }.to_string());
        kv("autosave_seconds", self.autosave_secs.to_string());
        kv("undo_steps", self.undo_limit.to_string());
        kv("restore_session", self.restore_session.to_string());
        kv("check_updates", self.check_updates.to_string());
        kv("vsync", self.vsync.to_string());
        kv("frame_rate", self.frame_rate.to_string());
        kv("wheel", if self.wheel_scrolls { "scroll" } else { "zoom" }.to_string());
        kv("pressure_size", self.pressure_size.to_string());
        kv("pen_nib_angle", self.pen_nib_angle.to_string());
        kv("middle_button", self.middle_button.key().to_string());
        kv("right_button", self.right_button.key().to_string());
        kv("back_button", self.back_button.key().to_string());
        kv("forward_button", self.forward_button.key().to_string());
        if let Some(on) = self.side_buttons {
            kv("side_buttons", on.to_string());
        }
        if let Some(a) = self.pen_barrel_button {
            kv("pen_barrel_button", a.key().to_string());
        }
        if let Some(a) = self.pen_barrel_button_2 {
            kv("pen_barrel_button_2", a.key().to_string());
        }
        kv("custom_title_bar", self.custom_title_bar.to_string());
        if !self.default_palette.is_empty() {
            let colours: Vec<String> = self.default_palette.iter().map(|&c| hex(c)).collect();
            kv("default_palette", colours.join(","));
        }
        t
    }

    /// The settings as a Lua script that returns a table with the same keys as `to_text`. A key
    /// that repeats (such as `saved_layout`) becomes a list.
    pub fn to_lua(&self) -> String {
        // BTreeMaps keep the groups and the keys in alphabetical order whatever order they were added.
        let mut groups: std::collections::BTreeMap<&str, std::collections::BTreeMap<String, Vec<String>>> =
            std::collections::BTreeMap::new();
        for line in self.to_text().lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim().to_string());
            groups.entry(category(k)).or_default().entry(k.to_string()).or_default().push(v);
        }
        let mut out = String::from(
            "-- Sprixel settings, rewritten when Sprixel exits.\n-- This file is run as Lua when Sprixel starts.\nreturn {\n",
        );
        for (group, keys) in groups {
            out.push_str(&format!("  {group} = {{\n"));
            for (k, values) in keys {
                if let [v] = values.as_slice() {
                    out.push_str(&format!("    {k} = {},\n", lua_literal(v)));
                } else {
                    let items: Vec<String> = values.iter().map(|v| lua_literal(v)).collect();
                    out.push_str(&format!("    {k} = {{ {} }},\n", items.join(", ")));
                }
            }
            out.push_str("  },\n");
        }
        out.push_str("}\n");
        out
    }

    /// The history part of these settings, for `history.json`.
    pub fn history(&self) -> History {
        History { recent: self.recent.clone(), open_files: self.open_files.clone(), last_file: self.last_file.clone() }
    }

    /// Settings from `settings.lua`, with the history from `history.json`. If there is no
    /// `settings.lua` yet, an older `settings.conf` is read instead and rewritten as `settings.lua`
    /// straight away. A `settings.lua` that fails to run is kept as `settings.lua.broken`, and the
    /// defaults are used until the settings are saved.
    pub fn load() -> Self {
        let dir = config_dir();
        let script = dir.as_ref().and_then(|d| std::fs::read_to_string(d.join("settings.lua")).ok());
        let (text, from_lua) = match script {
            Some(script) => match lua_to_text(&script) {
                Ok(text) => (text, true),
                Err(e) => {
                    eprintln!("sprixel: settings.lua: {e}. Keeping it as settings.lua.broken and using the defaults.");
                    if let Some(d) = &dir {
                        std::fs::rename(d.join("settings.lua"), d.join("settings.lua.broken")).ok();
                    }
                    (String::new(), true)
                }
            },
            None => {
                (dir.and_then(|d| std::fs::read_to_string(d.join("settings.conf")).ok()).unwrap_or_default(), false)
            }
        };
        let migrate = !from_lua && !text.is_empty();
        let (s, moved) = Self::from_files(&text, History::load());
        if moved || migrate {
            s.save().ok();
        }
        s
    }

    /// The settings from `key = value` text (a `settings.conf`, or a script's table) and the history file (if any). The
    /// history file wins. The flag says whether `conf` still holds history lines.
    pub fn from_files(conf: &str, history: Option<History>) -> (Self, bool) {
        let mut s = Self::parse(conf);
        let legacy = conf
            .lines()
            .any(|l| l.split_once('=').is_some_and(|(k, _)| matches!(k.trim(), "recent" | "open_file" | "last_file")));
        if let Some(h) = history {
            s.recent = h.recent;
            s.open_files = h.open_files;
            s.last_file = h.last_file;
        }
        (s, legacy)
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = config_dir().ok_or("No configuration directory")?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        formats::write_atomically(&dir.join("settings.lua"), self.to_lua().as_bytes()).map_err(|e| e.to_string())?;
        self.history().save()
    }
}

impl App {
    pub fn apply_settings(&mut self, s: &Settings) {
        self.show_grid = s.show_grid;
        self.show_tile_grid = s.show_tile_grid;
        self.snap_to_grid = s.snap_to_grid;
        self.grid_size = s.grid_size;
        self.show_transparent = s.show_transparent;
        self.show_rulers = s.show_rulers;
        self.onion = s.onion;
        self.onion_before = s.onion_before;
        self.onion_after = s.onion_after;
        self.onion_current_only = s.onion_current_only;
        self.onion_mode = s.onion_mode;
        self.onion_in_front = s.onion_in_front;
        self.onion_opacity = s.onion_opacity;
        self.onion_tint = s.onion_tint;
        self.panels.layout = s.layout;
        self.frames_advanced = s.frames_advanced;
        self.saved_layouts = s.saved_layouts.clone();
        self.shortcut_overrides = s.shortcuts.clone();
        self.brush = s.brush;
        self.pixel_perfect = s.pixel_perfect;
        self.contiguous = s.contiguous;
        self.ui_scale = s.ui_scale;
        self.recent = s.recent.clone();
        self.theme = s.theme.clone();
        self.file_dialogs = s.file_dialogs;
        crate::platform::use_sprixel_file_dialogs(s.file_dialogs);
        self.autosave_secs = s.autosave_secs as f64;
        self.undo_limit = s.undo_limit;
        self.restore_session = s.restore_session;
        self.check_updates = s.check_updates;
        self.vsync = s.vsync;
        self.frame_rate = s.frame_rate;
        self.wheel_scrolls = s.wheel_scrolls;
        self.pressure_size = s.pressure_size;
        self.pen_nib_angle = s.pen_nib_angle;
        self.middle_button = s.middle_button;
        self.right_button = s.right_button;
        self.back_button = s.back_button;
        self.forward_button = s.forward_button;
        self.side_buttons = s.side_buttons;
        self.pen_barrel = s.pen_barrel_button;
        self.pen_barrel2 = s.pen_barrel_button_2;
        self.custom_title_bar = s.custom_title_bar;
        self.default_palette = s.default_palette.clone();
        self.use_default_palette();
    }

    pub fn settings(&self, window: (usize, usize)) -> Settings {
        Settings {
            show_grid: self.show_grid,
            show_tile_grid: self.show_tile_grid,
            snap_to_grid: self.snap_to_grid,
            grid_size: self.grid_size,
            show_transparent: self.show_transparent,
            show_rulers: self.show_rulers,
            onion: self.onion,
            onion_before: self.onion_before,
            onion_after: self.onion_after,
            onion_current_only: self.onion_current_only,
            onion_mode: self.onion_mode,
            onion_in_front: self.onion_in_front,
            onion_opacity: self.onion_opacity,
            onion_tint: self.onion_tint,
            layout: self.panels.layout,
            frames_advanced: self.frames_advanced,
            saved_layouts: self.saved_layouts.clone(),
            shortcuts: self.shortcut_overrides.clone(),
            brush: self.brush,
            pixel_perfect: self.pixel_perfect,
            contiguous: self.contiguous,
            ui_scale: self.ui_scale,
            window,
            recent: self.recent.clone(),
            theme: self.theme.clone(),
            file_dialogs: self.file_dialogs,
            autosave_secs: self.autosave_secs as u32,
            undo_limit: self.undo_limit,
            restore_session: self.restore_session,
            check_updates: self.check_updates,
            vsync: self.vsync,
            frame_rate: self.frame_rate,
            wheel_scrolls: self.wheel_scrolls,
            pressure_size: self.pressure_size,
            pen_nib_angle: self.pen_nib_angle,
            middle_button: self.middle_button,
            right_button: self.right_button,
            back_button: self.back_button,
            forward_button: self.forward_button,
            side_buttons: self.side_buttons,
            pen_barrel_button: self.pen_barrel,
            pen_barrel_button_2: self.pen_barrel2,
            last_file: self.file.clone(),
            open_files: self.tab_titles().into_iter().filter_map(|(_, _, f)| f).collect(),
            custom_title_bar: self.custom_title_bar,
            default_palette: self.default_palette.clone(),
        }
    }

    pub(crate) fn add_recent(&mut self, path: &Path) {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(MAX_RECENT);
        self.settings_dirty = true;
    }

    /// Writes recovery copies of the unsaved tabs and waits for the write. See `recovery_job` for the parts that
    /// can run on a thread of their own.
    pub fn write_recovery(&self) -> Result<(), String> {
        self.recovery_job()?.run()
    }

    /// Copies what a recovery write needs off the window, so the write (encoding and files) can run on a thread
    /// of its own. The copies are of the unsaved tabs only, and are taken now.
    pub fn recovery_job(&self) -> Result<RecoveryJob, String> {
        let dir = state_dir().ok_or("No state directory")?;
        let docs = self
            .documents()
            .into_iter()
            .filter(|d| d.dirty)
            .map(|d| {
                let original = d.path.map(|p| p.display().to_string()).unwrap_or_default();
                (format!("{original}\n{}\n", d.name), d.doc.clone(), d.palette.to_vec())
            })
            .collect();
        Ok(RecoveryJob {
            dir,
            tag: self.recovery_tag.clone(),
            previous: recovery_files_of(&self.recovery_tag),
            stamp: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos(),
            docs,
        })
    }

    /// Removes this window's recovery files (its work is saved or discarded).
    pub fn clear_recovery(&self) {
        if !self.autosave {
            return;
        }
        for (doc_path, meta_path) in recovery_files_of(&self.recovery_tag) {
            std::fs::remove_file(doc_path).ok();
            std::fs::remove_file(meta_path).ok();
        }
    }

    /// Offers to restore work left by windows that closed unsaved.
    pub fn check_recovery(&mut self) {
        let files = orphaned_recovery_files();
        if !files.is_empty() {
            self.recovery_prompt = Self::recovery_summary(&files);
            self.modal = Some(Modal::new(ModalKind::Recover, vec![]));
        }
    }

    pub(crate) fn recovery_manager(&mut self) {
        self.modal = Some(Modal::new(ModalKind::RecoveryManager(recovery_entries()), vec![]));
    }

    pub(crate) fn manage_recovery(&mut self, entry: &RecoveryEntry, delete: bool) -> Result<(), String> {
        if !entry.history && file_tag(&entry.path).is_some_and(|tag| window_running(&tag)) {
            return Err("This copy belongs to an open window".into());
        }
        if modified(&entry.path) != entry.modified {
            return Err("This copy has changed. Reopen Recovery Manager.".into());
        }
        if delete {
            remove_pair(&entry.path).map_err(|e| e.to_string())?;
            self.recovery_manager();
        } else {
            self.open_snapshot(&entry.path, None, format!("{} (recovered)", entry.name))?;
            self.set_status("Recovered a copy — use Save As to keep it");
            if !entry.history && archive(&entry.path).is_err() {
                self.set_status("Recovered a copy but could not archive the original");
            }
        }
        Ok(())
    }

    pub fn recovery_name(&self) -> &str {
        &self.recovery_prompt
    }

    fn recovery_summary(files: &[RecoveryPair]) -> String {
        if files.len() > 1 {
            return format!("{} documents", files.len());
        }
        let name = files
            .first()
            .and_then(|(_, meta)| std::fs::read_to_string(meta).ok())
            .and_then(|t| t.lines().nth(1).map(str::to_string))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Untitled".into());
        format!("“{name}”")
    }

    fn open_snapshot(&mut self, snapshot: &Path, original: Option<PathBuf>, name: String) -> Result<(), String> {
        let (doc, palette) = formats::load_project(snapshot)?;
        self.open_tab_slot(false);
        self.reset_document(doc, original, name);
        if let Some(p) = palette {
            self.palette = p;
            self.palette_sel = 0;
            self.tidy_sections();
        }
        self.dirty = true;
        Ok(())
    }

    /// Only archive a crash copy after it opens successfully.
    pub(crate) fn restore_recovery(&mut self) {
        let files = orphaned_recovery_files();
        let mut restored = 0;
        let mut failure = None;
        for (doc_path, meta_path) in &files {
            let meta = std::fs::read_to_string(meta_path).unwrap_or_default();
            let mut lines = meta.lines();
            let path = lines.next().filter(|l| !l.is_empty()).map(PathBuf::from);
            let name = lines.next().filter(|l| !l.is_empty()).unwrap_or("Untitled").to_string();
            match self.open_snapshot(doc_path, path, name) {
                Ok(()) => {
                    restored += 1;
                    if let Err(e) = archive(doc_path) {
                        failure = Some(format!("Could not archive recovery copy: {e}"));
                    }
                }
                Err(e) => failure = Some(format!("Could not recover {}: {e}", doc_path.display())),
            }
        }
        if let Some(error) = failure {
            self.set_status(format!("Recovered {restored} of {}. {error}", files.len()));
        } else if restored > 0 {
            self.set_status("Recovered unsaved work — save it to keep it");
        }
    }
}

/// Built-in themes followed by the `.theme` files in the config folder's
/// `themes/` directory (sorted by file name). Broken files are skipped with
/// a warning on stderr.
pub fn load_themes() -> Vec<(String, Theme)> {
    let mut themes = Theme::built_in();
    let Some(dir) = config_dir().map(|d| d.join("themes")) else { return themes };
    let Ok(entries) = std::fs::read_dir(&dir) else { return themes };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "theme"))
        .collect();
    paths.sort();
    for path in paths {
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let result = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| parse_theme(&t, &stem));
        match result {
            Ok((name, theme)) => {
                themes.retain(|(n, _)| *n != name);
                themes.push((name, theme));
            }
            Err(e) => eprintln!("sprixel: theme {}: {e}", path.display()),
        }
    }
    themes
}

/// Reads a theme file: `key = value` lines, `#` comments. `name` sets the
/// display name (default `fallback_name`), `base` picks `dark` (default) or
/// `light` for any colour not given, and every other key is a colour from
/// `Theme::set` written as `#RRGGBB`.
pub fn parse_theme(text: &str, fallback_name: &str) -> Result<(String, Theme), String> {
    let mut name = fallback_name.to_string();
    let mut base = Theme::DARK;
    let mut colors = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') && !line.contains('=') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("line {}: expected `key = value`", n + 1));
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "name" => name = value.to_string(),
            "base" => {
                base = match value {
                    "dark" => Theme::DARK,
                    "light" => Theme::LIGHT,
                    _ => return Err(format!("line {}: base must be `dark` or `light`", n + 1)),
                }
            }
            _ => match parse_hex(value) {
                Some(c) => colors.push((n + 1, key.to_string(), rgba_to_u32(c))),
                None => return Err(format!("line {}: `{value}` is not a #RRGGBB colour", n + 1)),
            },
        }
    }
    let mut theme = base;
    for (line, key, color) in colors {
        if !theme.set(&key, color) {
            return Err(format!("line {line}: unknown colour `{key}`"));
        }
    }
    if name.is_empty() {
        return Err("the theme has no name".into());
    }
    Ok((name, theme))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_names_are_checked() {
        assert!(valid_profile_name("My keys 2"));
        assert!(valid_profile_name("dark-mode_v2"));
        assert!(!valid_profile_name("   "));
        assert!(!valid_profile_name("../escape"));
        assert!(!valid_profile_name(&"x".repeat(41)));
    }

    #[test]
    fn a_shortcut_written_by_hand_in_settings_lua_loads() {
        let lua = "return { keys = { shortcut = { \"undo|Ctrl+U\", \"redo|Ctrl+Shift+U\" } } }";
        let text = lua_to_text(lua).unwrap();
        let s = Settings::parse(&text);
        assert_eq!(s.shortcuts.len(), 2, "{text}");
        assert_eq!(s.shortcuts[0].0, "undo");
    }

    #[test]
    fn changed_shortcuts_are_saved_and_unknown_ones_are_ignored() {
        use crate::platform::{Chord, Key};
        let s = Settings {
            shortcuts: vec![("undo".into(), Some(Chord::new(Key::U, true, false, false)))],
            ..Settings::default()
        };
        let text = s.to_text();
        assert!(text.contains("shortcut = undo|Ctrl+U"), "{text}");
        assert_eq!(Settings::parse(&text).shortcuts, s.shortcuts);
        // A command with no shortcut is saved as an empty chord, and comes back as none.
        let cleared = Settings { shortcuts: vec![("undo".into(), None)], ..Settings::default() };
        let text = cleared.to_text();
        assert!(text.contains("shortcut = undo|\n"), "{text}");
        assert_eq!(Settings::parse(&text).shortcuts, vec![("undo".to_string(), None)]);
        let odd = Settings::parse("shortcut = made_up|Ctrl+U\nshortcut = undo|Hyper+U\n");
        assert!(odd.shortcuts.is_empty(), "an unknown command or a bad chord is dropped");
    }

    #[test]
    fn the_pen_barrel_choice_is_saved_and_only_takes_a_side_button_action() {
        use crate::tools::ButtonAction;
        let s = Settings {
            pen_barrel_button: Some(ButtonAction::Erase),
            pen_barrel_button_2: Some(ButtonAction::Pick),
            ..Settings::default()
        };
        let loaded = Settings::parse(&s.to_text());
        assert_eq!(loaded.pen_barrel_button, Some(ButtonAction::Erase));
        assert_eq!(loaded.pen_barrel_button_2, Some(ButtonAction::Pick));
        assert_eq!(Settings::default().pen_barrel_button, None, "off unless set");
        assert_eq!(Settings::default().pen_barrel_button_2, None, "off unless set");
        let odd = Settings::parse("pen_barrel_button = secondary\n");
        assert_eq!(odd.pen_barrel_button, None, "secondary colour is not offered for the barrel");
        let odd = Settings::parse("pen_barrel_button_2 = secondary\n");
        assert_eq!(odd.pen_barrel_button_2, None, "secondary colour is not offered for the barrel");
    }

    #[test]
    fn the_side_button_flag_is_saved() {
        let s = Settings { side_buttons: Some(false), ..Settings::default() };
        assert_eq!(Settings::parse(&s.to_text()).side_buttons, Some(false));
        assert_eq!(
            Settings::default().side_buttons,
            None,
            "undecided until a side button is used or the checkbox is set"
        );
    }

    #[test]
    fn the_side_button_settings_are_saved_and_unknown_choices_are_ignored() {
        use crate::tools::ButtonAction;
        let s = Settings { back_button: ButtonAction::Erase, forward_button: ButtonAction::Pan, ..Settings::default() };
        let back = Settings::parse(&s.to_text());
        assert_eq!((back.back_button, back.forward_button), (ButtonAction::Erase, ButtonAction::Pan));
        let odd = Settings::parse("back_button = jump\nforward_button = pick\n");
        assert_eq!(odd.back_button, ButtonAction::Nothing, "an unknown choice keeps the default");
        assert_eq!(odd.forward_button, ButtonAction::Pick);
    }

    #[test]
    fn the_mouse_settings_are_saved_and_bad_values_are_ignored() {
        use crate::tools::ButtonAction;
        let s = Settings {
            wheel_scrolls: true,
            pressure_size: true,
            pen_nib_angle: true,
            middle_button: ButtonAction::Pick,
            right_button: ButtonAction::Erase,
            ..Settings::default()
        };
        let back = Settings::parse(&s.to_text());
        assert!(back.wheel_scrolls);
        assert!(back.pressure_size);
        assert!(back.pen_nib_angle);
        assert_eq!((back.middle_button, back.right_button), (ButtonAction::Pick, ButtonAction::Erase));
        let odd = Settings::parse("middle_button = erase\nright_button = pan\nwheel = sideways\n");
        assert_eq!(odd.middle_button, ButtonAction::Pan, "erase is not a middle button choice");
        assert_eq!(odd.right_button, ButtonAction::Secondary);
        assert!(!odd.wheel_scrolls);
        assert!(!odd.pressure_size, "pressure is off unless it is switched on");
        assert!(!odd.pen_nib_angle, "the pen's angle is off unless it is switched on");
    }

    /// The tests that recovery files set the state folder, which is process-wide, so they take turns.
    fn state_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn an_autosave_write_runs_in_the_background_and_leaves_its_copies() {
        let _state = state_lock();
        let dir = std::env::temp_dir().join(format!("sprixel-recovery-bg-{}", std::process::id()));
        std::env::set_var("XDG_STATE_HOME", &dir);
        let mut app = App::new();
        app.autosave = true;
        app.name = "background".into();
        app.doc.cel_mut(0, 0).set(1, 1, [5, 5, 5, 255]);
        app.dirty = true;
        app.recovery_tag = format!("{}-3", std::process::id());

        app.start_recovery_write();
        assert!(app.recovery_write.is_some(), "the write runs on its own thread");
        app.poll_recovery(true);
        assert!(app.recovery_write.is_none());
        assert!(!app.status.starts_with("Autosave failed"), "got {:?}", app.status);
        assert_eq!(recovery_files_of(&app.recovery_tag).len(), 1);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn recovery_round_trip() {
        let _state = state_lock();
        // Point the state directory at a throwaway folder for this test.
        let dir = std::env::temp_dir().join(format!("sprixel-recovery-{}", std::process::id()));
        std::env::set_var("XDG_STATE_HOME", &dir);
        let mut app = App::new();
        app.autosave = true;
        app.name = "wizard".into();
        app.path = Some(PathBuf::from("/tmp/wizard.sprixel"));
        app.doc.cel_mut(0, 0).set(3, 3, [1, 2, 3, 255]);
        app.dirty = true;
        app.recovery_tag = format!("{}-1", std::process::id());
        app.write_recovery().unwrap();
        assert_eq!(recovery_files_of(&app.recovery_tag).len(), 1);

        // A second unsaved tab: both come back, in order.
        app.run(crate::app::Cmd::DuplicateSprite);
        app.doc.cel_mut(0, 0).set(4, 4, [9, 9, 9, 255]);
        app.write_recovery().unwrap();

        // The window that wrote the files is still open, so nothing is offered.
        let mut other = App::new();
        other.check_recovery();
        assert!(other.modal.is_none(), "running windows' files aren't offered");
        let mine = app.recovery_tag.clone();
        // Once it's gone (its tag has a process that no longer exists), they are.
        app.recovery_tag = "4000000000-0".into();
        for (p, m) in recovery_files_of(&mine) {
            let renamed =
                |f: &Path| f.with_file_name(f.file_name().unwrap().to_string_lossy().replace(&mine, "4000000000-0"));
            std::fs::rename(&p, renamed(&p)).ok();
            std::fs::rename(&m, renamed(&m)).ok();
        }
        let mut next = App::new();
        next.autosave = true;
        next.check_recovery();
        assert!(matches!(next.modal, Some(ref m) if m.kind == ModalKind::Recover));
        assert_eq!(next.recovery_name(), "2 documents");
        next.modal_accept(0);
        assert_eq!(next.tab_titles().len(), 2);
        assert_eq!(next.cel().get(4, 4), [9, 9, 9, 255]);
        next.run(crate::app::Cmd::SwitchTab(0));
        assert_eq!(next.cel().get(3, 3), [1, 2, 3, 255]);
        assert_eq!(next.path, Some(PathBuf::from("/tmp/wizard.sprixel")));
        assert!(next.dirty);
        assert!(orphaned_recovery_files().is_empty(), "restoring removes the old files");
        next.clear_recovery();
        assert!(recovery_files_of(&next.recovery_tag).is_empty());

        // Autosave writes unsaved work once its interval has passed, and not before.
        let mut timed = App::new();
        timed.autosave = true;
        timed.autosave_secs = 2.0;
        timed.recovery_tag = format!("{}-2", std::process::id());
        timed.doc.cel_mut(0, 0).set(5, 5, [7, 7, 7, 255]);
        timed.dirty = true;
        timed.tick(1000.0);
        assert!(recovery_files_of(&timed.recovery_tag).is_empty(), "the interval has not passed yet");
        timed.tick(1500.0);
        // The write runs on its own thread; wait for it before checking the files.
        timed.poll_recovery(true);
        assert_eq!(recovery_files_of(&timed.recovery_tag).len(), 1, "after the interval the work is written");
        // Recovery Manager: a copy whose window is still open is refused; once that window has gone,
        // its copy can be opened (and archived) or deleted.
        let live_tag = timed.recovery_tag.clone();
        let (live_copy, _) = recovery_files_of(&live_tag).into_iter().next().unwrap();
        // The manager never lists a running window's copy, so build the entry as a stale list would hold it.
        let live = RecoveryEntry {
            modified: modified(&live_copy),
            path: live_copy.clone(),
            name: "Wizard".into(),
            original: String::new(),
            history: false,
        };
        assert!(timed.manage_recovery(&live, false).is_err(), "an open window's copy is not opened");
        assert!(timed.manage_recovery(&live, true).is_err(), "an open window's copy is not deleted");
        assert!(live_copy.exists(), "refused actions leave the copy alone");

        let gone = "4000000000-2";
        for (p, m) in recovery_files_of(&live_tag) {
            let renamed =
                |f: &Path| f.with_file_name(f.file_name().unwrap().to_string_lossy().replace(&live_tag, gone));
            std::fs::rename(&p, renamed(&p)).ok();
            std::fs::rename(&m, renamed(&m)).ok();
        }
        let orphan = recovery_entries().into_iter().find(|e| e.path.to_string_lossy().contains(gone)).unwrap();
        timed.manage_recovery(&orphan, false).unwrap();
        assert!(timed.name.ends_with("(recovered)"), "opening names the tab as a recovered copy");
        assert!(recovery_files_of(gone).is_empty(), "opening archives the copy out of the state folder");

        let mut doomed = App::new();
        doomed.autosave = true;
        doomed.recovery_tag = "4000000000-3".into();
        doomed.doc.cel_mut(0, 0).set(1, 1, [4, 4, 4, 255]);
        doomed.dirty = true;
        doomed.write_recovery().unwrap();
        let unwanted =
            recovery_entries().into_iter().find(|e| e.path.to_string_lossy().contains("4000000000-3")).unwrap();
        timed.manage_recovery(&unwanted, true).unwrap();
        assert!(recovery_files_of("4000000000-3").is_empty(), "deleting removes the copy");

        timed.clear_recovery();
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn rulers_setting_loads() {
        assert!(Settings::parse("rulers = true").show_rulers);
        assert!(Settings::parse("snap_to_grid = true").snap_to_grid);
        assert!(!Settings::parse("").snap_to_grid);
        assert!(!Settings::parse("").show_rulers);
    }

    #[test]
    fn grid_size_is_clamped_when_loading() {
        assert_eq!(Settings::parse("grid_size = 999").grid_size, 64);
        assert_eq!(Settings::parse("grid_size = 1").grid_size, 2);
        assert_eq!(Settings::parse("").grid_size, 8);
    }

    #[test]
    fn settings_round_trip() {
        let s = Settings {
            show_grid: false,
            show_tile_grid: false,
            grid_size: 12,
            onion: true,
            brush: 5,
            ui_scale: 1.5,
            window: (1600, 900),
            theme: "Light".into(),
            autosave_secs: 0,
            undo_limit: 50,
            restore_session: false,
            custom_title_bar: false,
            ..Settings::default()
        };
        assert_eq!(Settings::parse(&s.to_text()), s);
    }

    #[test]
    fn lua_settings_round_trip_to_the_same_lines() {
        let s = Settings {
            saved_layouts: vec![
                ("Wide".into(), WorkspaceLayout::default()),
                ("Tall".into(), WorkspaceLayout::default()),
            ],
            theme: "Dark \"night\"".into(),
            ..Settings::default()
        };
        let mut lines: Vec<String> = s.to_text().lines().filter(|l| l.contains('=')).map(str::to_string).collect();
        let mut back: Vec<String> = lua_to_text(&s.to_lua()).unwrap().lines().map(str::to_string).collect();
        lines.sort();
        back.sort();
        assert_eq!(lines, back);
    }

    #[test]
    fn lua_settings_cannot_reach_files_or_processes() {
        for script in [
            "return { x = os.execute('true') }",
            "return { x = io.open('/etc/passwd') }",
            "dofile('/etc/passwd') return {}",
        ] {
            assert!(lua_to_text(script).is_err(), "{script}");
        }
    }

    #[test]
    fn a_looping_settings_script_is_stopped() {
        assert!(lua_to_text("while true do end").is_err());
    }

    #[test]
    fn lua_settings_are_grouped_and_sorted() {
        let s = Settings {
            saved_layouts: vec![
                ("Wide".into(), WorkspaceLayout::default()),
                ("Tall".into(), WorkspaceLayout::default()),
            ],
            ..Settings::default()
        };
        let lua = s.to_lua();
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        for line in lua.lines() {
            if let Some(name) = line.strip_prefix("  ").and_then(|l| l.strip_suffix(" = {")) {
                groups.push((name.to_string(), Vec::new()));
            } else if let Some(key) = line.strip_prefix("    ").and_then(|l| l.split(" = ").next()) {
                groups.last_mut().expect("keys sit in a group").1.push(key.to_string());
            }
        }
        let names: Vec<&str> = groups.iter().map(|g| g.0.as_str()).collect();
        assert!(names.windows(2).all(|w| w[0] < w[1]), "groups out of order: {names:?}");
        for (group, keys) in &groups {
            assert!(keys.windows(2).all(|w| w[0] < w[1]), "{group} keys out of order: {keys:?}");
        }
        // Grouping does not change what loads.
        assert_eq!(Settings::parse(&lua_to_text(&lua).unwrap()), s);
    }

    #[test]
    fn grouped_and_flat_scripts_both_load() {
        let grouped =
            lua_to_text("return { canvas = { grid_size = 4 }, layout = { saved_layout = { 'a|x', 'b|y' } } }").unwrap();
        assert!(grouped.contains("grid_size = 4"));
        assert_eq!(grouped.matches("saved_layout = ").count(), 2);
    }

    #[test]
    fn the_tile_grid_setting_is_saved_and_read_back() {
        assert!(Settings::default().show_tile_grid, "the tile grid is shown by default");
        assert!(!Settings::parse("show_tile_grid = false").show_tile_grid);
        let hidden = Settings { show_tile_grid: false, ..Settings::default() };
        assert!(!Settings::parse(&hidden.to_text()).show_tile_grid);
    }

    #[test]
    fn lua_values_become_settings_lines() {
        let text = lua_to_text(
            "return { grid_size = 8, show_grid = false, theme = 'Light', saved_layout = { 'a|x', 'b|y' } }",
        )
        .unwrap();
        assert!(text.contains("grid_size = 8"));
        assert!(text.contains("show_grid = false"));
        assert!(text.contains("theme = Light"));
        assert_eq!(text.matches("saved_layout = ").count(), 2);
    }

    #[test]
    fn a_table_value_that_is_not_a_list_is_an_error() {
        assert!(lua_to_text("return { x = function() end }").is_err());
    }

    #[test]
    fn history_is_kept_out_of_settings_conf() {
        let s = Settings {
            recent: vec![PathBuf::from("/x.png")],
            last_file: Some(PathBuf::from("/art/hero.sprixel")),
            open_files: vec![PathBuf::from("/art/tiles.png")],
            ..Settings::default()
        };
        let text = s.to_text();
        assert!(!text.contains("recent") && !text.contains("open_file") && !text.contains("last_file"));
        assert_eq!(s.history().recent, s.recent);
    }

    #[test]
    fn history_round_trips_through_json() {
        let h = History {
            recent: vec![PathBuf::from("/a/b c.sprixel"), PathBuf::from("/x \"q\".png")],
            open_files: vec![PathBuf::from("/art/hero.sprixel"), PathBuf::from("/art/tiles.png")],
            last_file: Some(PathBuf::from("/art/hero.sprixel")),
        };
        let json = h.to_json();
        assert!(json.contains("\"recent\": ["), "recent is a JSON array");
        assert_eq!(History::from_json(&json), Some(h));
        let none = History { last_file: None, ..Default::default() };
        assert_eq!(History::from_json(&none.to_json()), Some(none));
    }

    #[test]
    fn bad_history_is_ignored() {
        assert_eq!(History::from_json("recent = /a"), None, "not JSON");
        assert_eq!(History::from_json("[1, 2]"), None, "not an object");
        let h = History::from_json(r#"{"recent": 3, "open_files": ["", 5, "/a.png"], "last_file": 7}"#).unwrap();
        assert_eq!(h, History { open_files: vec![PathBuf::from("/a.png")], ..Default::default() });
    }

    #[test]
    fn recent_files_are_capped_when_read() {
        let list: Vec<String> = (0..20).map(|i| format!("\"/f{i}.png\"")).collect();
        let h = History::from_json(&format!("{{\"recent\": [{}]}}", list.join(","))).unwrap();
        assert_eq!(h.recent.len(), MAX_RECENT);
    }

    #[test]
    fn old_history_lines_are_flagged_for_moving() {
        let old = "recent = /a.sprixel\nbrush = 3";
        let (s, moved) = Settings::from_files(old, None);
        assert!(moved, "history lines in settings.conf are moved");
        assert_eq!((s.recent.len(), s.brush), (1, 3));
        let (_, moved) = Settings::from_files("brush = 3", None);
        assert!(!moved, "settings without history have nothing to move");
    }

    #[test]
    fn history_file_wins_over_old_lines() {
        let h = History { recent: vec![PathBuf::from("/new.png")], ..Default::default() };
        let (s, _) = Settings::from_files("recent = /old.png", Some(h));
        assert_eq!(s.recent, vec![PathBuf::from("/new.png")]);
    }

    #[test]
    fn history_in_old_settings_is_still_read() {
        let s = Settings::parse("recent = /a.sprixel\nrecent = /b.png\nopen_file = /c.png\nlast_file = /a.sprixel");
        assert_eq!(s.recent, vec![PathBuf::from("/a.sprixel"), PathBuf::from("/b.png")]);
        assert_eq!(s.open_files, vec![PathBuf::from("/c.png")]);
        assert_eq!(s.last_file, Some(PathBuf::from("/a.sprixel")));
    }

    #[test]
    fn layouts_in_settings() {
        let s = Settings {
            layout: WorkspaceLayout { right_w: 300, palette_collapsed: true, ..Default::default() },
            saved_layouts: vec![("Big frames".into(), WorkspaceLayout { frames_h: 250, ..Default::default() })],
            ..Settings::default()
        };
        assert_eq!(Settings::parse(&s.to_text()), s);
        // Settings written before layouts existed still load their collapsed panels.
        assert!(Settings::parse("frames_collapsed = true").layout.frames_collapsed);
        assert!(Settings::parse("frames_advanced = true").frames_advanced);
        assert!(!Settings::parse("").frames_advanced, "the Basic frames view is the default");
    }

    #[test]
    fn the_file_dialog_choice_is_saved() {
        let back = Settings::parse(&Settings { file_dialogs: true, ..Settings::default() }.to_text());
        assert!(back.file_dialogs);
        assert!(!Settings::parse(&Settings::default().to_text()).file_dialogs, "system dialogs are the default");
        assert!(!Settings::parse("file_dialogs = native").file_dialogs, "only sprixel switches them");
    }

    #[test]
    fn theme_files() {
        let (name, t) = parse_theme("# My theme\nname = Paper\nbase = light\naccent = #ff0000\n", "file").unwrap();
        assert_eq!(name, "Paper");
        assert_eq!(t.accent, 0xff0000);
        assert_eq!(t.panel, Theme::LIGHT.panel);
        let (name, t) = parse_theme("text = #010203", "night").unwrap();
        assert_eq!((name.as_str(), t.text, t.panel), ("night", 0x010203, Theme::DARK.panel));
        assert!(parse_theme("sparkle = #ffffff", "x").unwrap_err().contains("unknown colour"));
        assert!(parse_theme("panel = blue", "x").unwrap_err().contains("not a #RRGGBB"));
        assert!(parse_theme("base = sepia", "x").is_err());
        // The example in the README.
        let readme =
            "# Warm paper\nname = Paper\nbase = light\naccent = #c0602a\naccent_hover = #d4733a\ncanvas = #d9cfc0\n";
        let (name, t) = parse_theme(readme, "x").unwrap();
        assert_eq!((name.as_str(), t.canvas, t.text), ("Paper", 0xd9cfc0, Theme::LIGHT.text));
    }

    #[test]
    fn built_in_themes_are_listed_once_in_order() {
        let themes = Theme::built_in();
        let names: Vec<&str> = themes.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["Dark", "Light", "Arctic", "Autumn", "Cherry Blossom", "Coffee"]);
        assert_eq!(themes[2].1.canvas, Theme::ARCTIC.canvas);
        // Each built-in theme's text must differ from its background, or it would be unreadable.
        for (name, t) in &themes {
            assert_ne!(t.text, t.background, "{name}");
            assert_ne!(t.text, t.panel, "{name}");
        }
    }

    #[test]
    fn preferences_dialog_validates() {
        let mut app = App::new();
        app.run(crate::app::Cmd::Preferences);
        app.modal.as_mut().unwrap().fields = vec!["90".into(), "5000".into()];
        app.modal_accept(0);
        assert!(app.modal.as_ref().unwrap().error.is_some(), "undo steps over 1000 are refused");
        app.modal.as_mut().unwrap().fields = vec!["0".into(), "50".into()];
        app.modal_accept(0);
        assert!(app.modal.is_none());
        assert_eq!((app.autosave_secs, app.undo_limit), (0.0, 50));
    }

    #[test]
    fn bad_values_fall_back() {
        let s = Settings::parse("brush = 99\nui_scale = nope\nwindow = 5x5\nunknown = 1");
        assert_eq!(s.brush, 8);
        assert_eq!(s.ui_scale, 1.0);
        assert_eq!(s.window, (480, 360));
    }

    #[test]
    fn the_default_palette_is_saved_and_bad_colours_are_skipped() {
        let s = Settings { default_palette: vec![[255, 0, 0, 255], [0, 128, 255, 255]], ..Settings::default() };
        let text = s.to_text();
        assert!(text.contains("default_palette = #FF0000,#0080FF"), "{text}");
        assert_eq!(Settings::parse(&text).default_palette, s.default_palette);
        assert!(Settings::parse("default_palette = #FF0000,nope,#00FF00").default_palette.len() == 2);
        assert!(!Settings::default().to_text().contains("default_palette"), "the built-in palette is not written");
    }

    #[test]
    fn the_onion_mode_and_front_are_saved() {
        use crate::animation::OnionMode;
        let s = Settings { onion_mode: OnionMode::Merged, onion_in_front: true, ..Settings::default() };
        let back = Settings::parse(&s.to_text());
        assert_eq!((back.onion_mode, back.onion_in_front), (OnionMode::Merged, true));
        assert_eq!(Settings::parse("onion_mode = sideways").onion_mode, OnionMode::Normal, "an unknown mode is normal");
    }

    #[test]
    fn the_onion_current_layer_only_is_saved() {
        assert!(!Settings::default().onion_current_only);
        let s = Settings { onion_current_only: true, ..Settings::default() };
        assert!(Settings::parse(&s.to_text()).onion_current_only);
    }

    #[test]
    fn the_onion_tint_is_saved_or_natural() {
        assert_eq!(Settings::default().onion_tint, None);
        let s = Settings { onion_tint: Some([255, 0, 0, 255]), ..Settings::default() };
        assert_eq!(Settings::parse(&s.to_text()).onion_tint, Some([255, 0, 0, 255]));
        assert_eq!(Settings::parse("onion_tint = natural").onion_tint, None);
    }

    #[test]
    fn the_onion_opacity_is_saved_and_kept_in_range() {
        assert_eq!(Settings::default().onion_opacity, 50);
        assert_eq!(Settings::parse("onion_opacity = 250").onion_opacity, 100);
        let s = Settings { onion_opacity: 35, ..Settings::default() };
        assert_eq!(Settings::parse(&s.to_text()).onion_opacity, 35);
    }

    #[test]
    fn an_old_palette_line_is_ignored() {
        // Palettes are no longer remembered between sessions; the line from older versions is skipped.
        let s = Settings::parse("palette = #010203,#040506\nbrush = 3");
        assert_eq!(s.brush, 3);
    }
}

#[cfg(test)]
mod update_setting_tests {
    use super::*;

    #[test]
    fn the_update_check_is_on_by_default_and_its_choice_is_saved() {
        assert!(Settings::default().check_updates, "the launch check is on until someone turns it off");
        let off = Settings { check_updates: false, ..Settings::default() };
        assert!(!Settings::parse(&off.to_text()).check_updates);
        let on = Settings::parse(&Settings { check_updates: true, ..Settings::default() }.to_text());
        assert!(on.check_updates);
        assert!(
            !Settings::parse("check_updates = maybe\n").check_updates,
            "any value other than true is off, as for the other flags"
        );
    }
}

#[cfg(test)]
mod recovery_history_tests {
    use super::*;

    #[test]
    fn the_recovery_history_keeps_only_the_newest_archived_autosaves() {
        let root = std::env::temp_dir().join(format!("sprixel-archive-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        for i in 0..(HISTORY_LIMIT + 5) {
            let p = root.join(format!("recovery-{}-{i}.sprixel", std::process::id()));
            std::fs::write(&p, b"not a real project, but archive only moves it").unwrap();
            archive(&p).unwrap();
        }
        let kept = recovery_pairs(&root.join("recovery-history")).len();
        assert_eq!(kept, HISTORY_LIMIT, "older archived autosaves are removed");
        std::fs::remove_dir_all(&root).ok();
    }
}

#[cfg(test)]
mod pacing_setting_tests {
    use super::*;

    #[test]
    fn vsync_and_frame_rate_round_trip_and_default_to_vsync_at_sixty() {
        let d = Settings::default();
        assert!(d.vsync && d.frame_rate == 60, "VSync on and 60 frames a second by default");
        let set = Settings { vsync: false, frame_rate: 0, ..Settings::default() };
        let back = Settings::parse(&set.to_text());
        assert!(!back.vsync);
        assert_eq!(back.frame_rate, 0, "0 means unlimited and survives a save");
    }

    #[test]
    fn a_frame_rate_is_clamped_to_unlimited_or_fifteen_to_two_hundred_and_forty() {
        assert_eq!(clamp_frame_rate(0), 0);
        assert_eq!(clamp_frame_rate(3), 15);
        assert_eq!(clamp_frame_rate(144), 144);
        assert_eq!(clamp_frame_rate(9000), 240);
        assert_eq!(Settings::parse("frame_rate = 1000").frame_rate, 240);
        assert_eq!(
            Settings::parse("frame_rate = fast").frame_rate,
            60,
            "a value that is not a number keeps the default"
        );
        assert!(!Settings::parse("vsync = false").vsync);
        assert!(!Settings::parse("vsync = maybe").vsync, "any value other than true is off, as elsewhere");
    }
}
