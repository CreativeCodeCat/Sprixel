//! Cursor hotspot correction for minifb's Wayland backend.
//!
//! minifb (0.27 to at least 0.29) attaches every Wayland cursor image with its
//! hotspot at (0, 0), so the compositor draws the image's top-left corner at the
//! pointer position. For a crosshair or hand the visible "point" is the image's
//! real hotspot, often 8–12 px further in, so clicks land up and to the left of
//! where the cursor appears to point. We load the same cursor images minifb uses
//! (same theme, size and file lookup as `wayland-cursor`) and shift the pointer
//! position by the hotspot of the cursor being shown.

use crate::platform::CursorStyle;

pub const STYLES: [CursorStyle; 8] = [
    CursorStyle::Arrow,
    CursorStyle::Ibeam,
    CursorStyle::Crosshair,
    CursorStyle::ClosedHand,
    CursorStyle::OpenHand,
    CursorStyle::ResizeLeftRight,
    CursorStyle::ResizeUpDown,
    CursorStyle::ResizeAll,
];

fn index(style: CursorStyle) -> usize {
    STYLES.iter().position(|&s| s == style).unwrap_or(0)
}

/// Per-style pointer offsets; all zero where no correction is needed.
#[derive(Clone, Copy, Default, Debug)]
pub struct Hotspots([(i32, i32); 8]);

impl Hotspots {
    pub fn get(&self, style: CursorStyle) -> (i32, i32) {
        self.0[index(style)]
    }

    pub fn detect() -> Self {
        #[cfg(target_os = "linux")]
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return Self::from_theme();
        }
        Self::default()
    }

    #[cfg(target_os = "linux")]
    fn from_theme() -> Self {
        // Mirrors wayland_cursor::CursorTheme::load(16, ..), which minifb uses.
        let theme_name = std::env::var("XCURSOR_THEME").unwrap_or_else(|_| "default".into());
        let size: i32 = std::env::var("XCURSOR_SIZE").ok().and_then(|s| s.parse().ok()).unwrap_or(16);
        let theme = xcursor::CursorTheme::load(&theme_name);
        let mut out = Self::default();
        for (i, &style) in STYLES.iter().enumerate() {
            let hot = theme
                .load_icon(xcursor_name(style))
                .and_then(|path| std::fs::read(path).ok())
                .and_then(|bytes| xcursor::parser::parse_xcursor(&bytes))
                .and_then(|images| {
                    images
                        .into_iter()
                        .min_by_key(|img| (size - img.size as i32).abs())
                        .map(|img| (img.xhot as i32, img.yhot as i32))
                });
            out.0[i] = hot.unwrap_or((0, 0));
        }
        out
    }
}

/// The cursor names minifb's Wayland backend asks the theme for.
#[cfg(target_os = "linux")]
fn xcursor_name(style: CursorStyle) -> &'static str {
    match style {
        CursorStyle::Arrow => "arrow",
        CursorStyle::Ibeam => "xterm",
        CursorStyle::Crosshair => "crosshair",
        CursorStyle::ClosedHand | CursorStyle::OpenHand => "hand2",
        CursorStyle::ResizeLeftRight => "sb_h_double_arrow",
        CursorStyle::ResizeUpDown => "sb_v_double_arrow",
        CursorStyle::ResizeAll => "diamond_cross",
    }
}
