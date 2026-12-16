//! Persistent settings, the recent-files list, and crash-recovery files.
//!
//! Settings live in `$XDG_CONFIG_HOME/sprixel/settings.conf` (default
//! `~/.config/sprixel/`) as `key = value` lines. The recovery copy of
//! unsaved work lives in `$XDG_STATE_HOME/sprixel/` (default
//! `~/.local/state/sprixel/`). On Windows both use `%APPDATA%\Sprixel`.

use crate::app::{App, Modal, ModalKind};
use crate::core::Rgba;
use crate::formats;
use crate::palette::{hex, parse_hex};
use std::path::{Path, PathBuf};

pub const MAX_RECENT: usize = 8;

fn base_dir(xdg_var: &str, home_fallback: &str) -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(xdg_var).filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir).join("sprixel"));
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(home).join(home_fallback).join("sprixel"));
    }
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Sprixel"))
}

pub fn config_dir() -> Option<PathBuf> {
    base_dir("XDG_CONFIG_HOME", ".config")
}

pub fn state_dir() -> Option<PathBuf> {
    base_dir("XDG_STATE_HOME", ".local/state")
}

/// (recovered project, metadata with the original path and name)
pub fn recovery_paths() -> Option<(PathBuf, PathBuf)> {
    state_dir().map(|d| (d.join("recovery.sprixel"), d.join("recovery.txt")))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub show_grid: bool,
    pub show_transparent: bool,
    pub onion: bool,
    pub looping: bool,
    pub layers_collapsed: bool,
    pub frames_collapsed: bool,
    pub palette_collapsed: bool,
    pub brush: i32,
    pub pixel_perfect: bool,
    pub contiguous: bool,
    pub ui_scale: f32,
    pub window: (usize, usize),
    pub recent: Vec<PathBuf>,
    /// The palette last used, offered to new sprites.
    pub palette: Option<Vec<Rgba>>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            show_grid: true,
            show_transparent: true,
            onion: false,
            looping: true,
            layers_collapsed: false,
            frames_collapsed: false,
            palette_collapsed: false,
            brush: 1,
            pixel_perfect: false,
            contiguous: true,
            ui_scale: 1.0,
            window: (1280, 820),
            recent: Vec::new(),
            palette: None,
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
                "show_transparent" => s.show_transparent = flag,
                "onion_skin" => s.onion = flag,
                "loop" => s.looping = flag,
                "layers_collapsed" => s.layers_collapsed = flag,
                "frames_collapsed" => s.frames_collapsed = flag,
                "palette_collapsed" => s.palette_collapsed = flag,
                "pixel_perfect" => s.pixel_perfect = flag,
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
                "recent" => {
                    if !v.is_empty() && s.recent.len() < MAX_RECENT {
                        s.recent.push(PathBuf::from(v));
                    }
                }
                "palette" => {
                    let colors: Option<Vec<Rgba>> = v.split(',').map(parse_hex).collect();
                    s.palette = colors.filter(|c| !c.is_empty());
                }
                _ => {}
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        let mut t = String::from("# Sprixel settings (rewritten when Sprixel exits)\n");
        let mut kv = |k: &str, v: String| t.push_str(&format!("{k} = {v}\n"));
        kv("show_grid", self.show_grid.to_string());
        kv("show_transparent", self.show_transparent.to_string());
        kv("onion_skin", self.onion.to_string());
        kv("loop", self.looping.to_string());
        kv("layers_collapsed", self.layers_collapsed.to_string());
        kv("frames_collapsed", self.frames_collapsed.to_string());
        kv("palette_collapsed", self.palette_collapsed.to_string());
        kv("brush", self.brush.to_string());
        kv("pixel_perfect", self.pixel_perfect.to_string());
        kv("contiguous_fill", self.contiguous.to_string());
        kv("ui_scale", self.ui_scale.to_string());
        kv("window", format!("{}x{}", self.window.0, self.window.1));
        if let Some(p) = &self.palette {
            kv("palette", p.iter().map(|c| hex(*c)).collect::<Vec<_>>().join(","));
        }
        for r in &self.recent {
            kv("recent", r.display().to_string());
        }
        t
    }

    pub fn load() -> Self {
        config_dir()
            .and_then(|d| std::fs::read_to_string(d.join("settings.conf")).ok())
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = config_dir().ok_or("No configuration directory")?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("settings.conf"), self.to_text()).map_err(|e| e.to_string())
    }
}

impl App {
    pub fn apply_settings(&mut self, s: &Settings) {
        self.show_grid = s.show_grid;
        self.show_transparent = s.show_transparent;
        self.onion = s.onion;
        self.looping = s.looping;
        self.panels.layers_collapsed = s.layers_collapsed;
        self.panels.frames_collapsed = s.frames_collapsed;
        self.panels.palette_collapsed = s.palette_collapsed;
        self.brush = s.brush;
        self.pixel_perfect = s.pixel_perfect;
        self.contiguous = s.contiguous;
        self.ui_scale = s.ui_scale;
        self.recent = s.recent.clone();
        if let Some(p) = &s.palette {
            self.palette = p.clone();
            self.palette_sel = self.palette.iter().position(|&c| c == self.primary).unwrap_or(usize::MAX);
        }
    }

    pub fn settings(&self, window: (usize, usize)) -> Settings {
        Settings {
            show_grid: self.show_grid,
            show_transparent: self.show_transparent,
            onion: self.onion,
            looping: self.looping,
            layers_collapsed: self.panels.layers_collapsed,
            frames_collapsed: self.panels.frames_collapsed,
            palette_collapsed: self.panels.palette_collapsed,
            brush: self.brush,
            pixel_perfect: self.pixel_perfect,
            contiguous: self.contiguous,
            ui_scale: self.ui_scale,
            window,
            recent: self.recent.clone(),
            palette: Some(self.palette.clone()),
        }
    }

    pub(crate) fn add_recent(&mut self, path: &Path) {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(MAX_RECENT);
        self.settings_dirty = true;
    }

    /// Saves the document to the recovery location (with its original path
    /// and name alongside).
    pub fn write_recovery(&self) -> Result<(), String> {
        let (doc_path, meta_path) = recovery_paths().ok_or("No state directory")?;
        if let Some(dir) = doc_path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        formats::save_project(&doc_path, &self.doc, &self.palette)?;
        let original = self.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
        std::fs::write(meta_path, format!("{original}\n{}\n", self.name)).map_err(|e| e.to_string())
    }

    pub fn clear_recovery(&self) {
        if !self.autosave || self.recovery_unresolved {
            return;
        }
        if let Some((doc_path, meta_path)) = recovery_paths() {
            std::fs::remove_file(doc_path).ok();
            std::fs::remove_file(meta_path).ok();
        }
    }

    /// Asks to restore work left by a crash or an unsaved exit, if any.
    pub fn check_recovery(&mut self) {
        if recovery_paths().is_some_and(|(p, _)| p.exists()) {
            self.recovery_unresolved = true;
            self.modal = Some(Modal::new(ModalKind::Recover, vec![]));
        }
    }

    pub fn recovery_name(&self) -> String {
        recovery_paths()
            .and_then(|(_, meta)| std::fs::read_to_string(meta).ok())
            .and_then(|t| t.lines().nth(1).map(str::to_string))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Untitled".into())
    }

    pub(crate) fn restore_recovery(&mut self) {
        let Some((doc_path, meta_path)) = recovery_paths() else { return };
        match formats::load_project(&doc_path) {
            Ok((doc, palette)) => {
                let meta = std::fs::read_to_string(meta_path).unwrap_or_default();
                let mut lines = meta.lines();
                let path = lines.next().filter(|l| !l.is_empty()).map(PathBuf::from);
                let name = lines.next().filter(|l| !l.is_empty()).unwrap_or("Untitled").to_string();
                self.reset_document(doc, path, name);
                if let Some(p) = palette {
                    self.palette = p;
                }
                self.dirty = true;
                self.set_status("Recovered unsaved work — save it to keep it");
            }
            Err(e) => self.set_status(format!("Could not recover: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_round_trip() {
        // Point the state directory at a throwaway folder for this test.
        let dir = std::env::temp_dir().join(format!("sprixel-recovery-{}", std::process::id()));
        std::env::set_var("XDG_STATE_HOME", &dir);
        let mut app = App::new();
        app.autosave = true;
        app.name = "wizard".into();
        app.path = Some(PathBuf::from("/tmp/wizard.sprixel"));
        app.doc.cel_mut(0, 0).set(3, 3, [1, 2, 3, 255]);
        app.write_recovery().unwrap();

        let mut next = App::new();
        next.autosave = true;
        next.check_recovery();
        assert!(matches!(next.modal, Some(ref m) if m.kind == ModalKind::Recover));
        assert_eq!(next.recovery_name(), "wizard");
        next.modal_accept(0);
        assert_eq!(next.cel().get(3, 3), [1, 2, 3, 255]);
        assert_eq!(next.path, Some(PathBuf::from("/tmp/wizard.sprixel")));
        assert!(next.dirty);
        next.clear_recovery();
        assert!(!dir.join("sprixel/recovery.sprixel").exists());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn settings_round_trip() {
        let s = Settings {
            show_grid: false,
            onion: true,
            brush: 5,
            ui_scale: 1.5,
            window: (1600, 900),
            recent: vec![PathBuf::from("/a/b c.sprixel"), PathBuf::from("/x.png")],
            palette: Some(vec![[1, 2, 3, 255], [4, 5, 6, 7]]),
            ..Settings::default()
        };
        assert_eq!(Settings::parse(&s.to_text()), s);
    }

    #[test]
    fn bad_values_fall_back() {
        let s = Settings::parse("brush = 99\nui_scale = nope\nwindow = 5x5\nunknown = 1\npalette = #zz");
        assert_eq!(s.brush, 8);
        assert_eq!(s.ui_scale, 1.0);
        assert_eq!(s.window, (480, 360));
        assert_eq!(s.palette, None);
    }
}
