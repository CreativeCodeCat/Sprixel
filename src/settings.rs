//! Persistent settings, the recent-files list, and crash-recovery files.
//!
//! Settings live in `$XDG_CONFIG_HOME/sprixel/settings.conf` (default
//! `~/.config/sprixel/`) as `key = value` lines. The recovery copy of
//! unsaved work lives in `$XDG_STATE_HOME/sprixel/` (default
//! `~/.local/state/sprixel/`). On Windows both use `%APPDATA%\Sprixel`.

use crate::app::{hex, parse_hex};
use crate::doc::Rgba;
use std::path::PathBuf;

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

#[cfg(test)]
mod tests {
    use super::*;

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
