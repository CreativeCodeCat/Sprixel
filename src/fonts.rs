//! Outline fonts for the text tool. Finds the TrueType and OpenType fonts installed on this
//! machine and loads them with `fontdue` when they are first used. Sprixel bundles no font.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Most font files listed in the Font menu.
const MAX_FONTS: usize = 80;
/// Deepest folder level searched below each font folder.
const MAX_DEPTH: usize = 6;
/// Most files looked at while searching, so a huge folder cannot stall the start-up.
const MAX_SEEN: usize = 5000;

/// The installed outline fonts, and the ones already loaded.
#[derive(Default)]
pub struct Library {
    /// Font files found, sorted by name.
    pub files: Vec<PathBuf>,
    loaded: HashMap<PathBuf, Rc<fontdue::Font>>,
}

impl Library {
    /// Looks for font files in the usual system and per-user folders.
    pub fn discover() -> Library {
        let mut roots = vec![PathBuf::from("/usr/share/fonts"), PathBuf::from("/usr/local/share/fonts")];
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            roots.push(home.join(".local/share/fonts"));
            roots.push(home.join(".fonts"));
        }
        let mut files = Vec::new();
        for root in &roots {
            walk(root, 0, &mut files);
        }
        files.sort();
        files.dedup();
        files.truncate(MAX_FONTS);
        files.sort_by_key(|p| label(p).to_lowercase());
        Library { files, loaded: HashMap::new() }
    }

    /// The font in the file at `path`, loaded on first use. None if the file cannot be read as a font.
    pub fn get(&mut self, path: &Path) -> Option<Rc<fontdue::Font>> {
        if let Some(font) = self.loaded.get(path) {
            return Some(font.clone());
        }
        let bytes = std::fs::read(path).ok()?;
        let font = Rc::new(fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()?);
        self.loaded.insert(path.to_path_buf(), font.clone());
        Some(font)
    }
}

/// Adds the font files under `dir` to `out`, looking at folders down to `MAX_DEPTH`.
fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_DEPTH || out.len() >= MAX_SEEN {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, depth + 1, out);
        } else if is_font_file(&path) {
            out.push(path);
        }
    }
}

/// Whether `path` has a TrueType or OpenType extension.
fn is_font_file(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "ttf" | "otf"))
}

/// The name shown for a font file: its file name without the extension.
pub fn label(path: &Path) -> String {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("Font").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_files_are_recognised_by_extension() {
        assert!(is_font_file(Path::new("/usr/share/fonts/Foo.TTF")));
        assert!(is_font_file(Path::new("bar.otf")));
        assert!(!is_font_file(Path::new("readme.txt")));
        assert!(!is_font_file(Path::new("noext")));
    }

    #[test]
    fn labels_drop_the_folder_and_extension() {
        assert_eq!(label(Path::new("/usr/share/fonts/truetype/DejaVuSans.ttf")), "DejaVuSans");
        assert_eq!(label(Path::new("/")), "Font");
    }

    #[test]
    fn a_missing_file_is_not_a_font() {
        let mut lib = Library::default();
        assert!(lib.get(Path::new("/nonexistent/no-such-font.ttf")).is_none());
    }
}
