//! The script engine: runs Lua scripts against the open document, through the API in the global `sprixel`
//! table. A script cannot reach files, other programs or the network; it has a memory limit and is stopped if
//! it runs too long. A whole run is one undo step, and a script that fails leaves the document as it was.
//!
//! Layers, frames, palette entries and tags are counted from 1, as Lua does. Pixel coordinates count from 0,
//! from the top-left corner, as the canvas does.

use crate::app::App;
use crate::core::{IRect, Rgba};
use mlua::{HookTriggers, Lua, LuaOptions, StdLib, Value, VmState};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[cfg(not(test))]
const MEMORY_LIMIT: usize = 256 << 20;
#[cfg(test)]
const MEMORY_LIMIT: usize = 16 << 20;
#[cfg(not(test))]
const TIME_LIMIT: Duration = Duration::from_secs(10);
#[cfg(test)]
const TIME_LIMIT: Duration = Duration::from_millis(300);
/// Largest script file read.
const MAX_SCRIPT_BYTES: u64 = 4 << 20;
/// Most scripts listed in the Scripts menu.
const MAX_LISTED: usize = 100;
/// Most text a script's `print` calls keep.
const MAX_OUTPUT: usize = 4000;

/// Sprixel's own scripts folder, listed in File › Extensions › Scripts: `scripts` in the data folder.
pub fn scripts_dir() -> Option<PathBuf> {
    crate::settings::data_dir().map(|d| d.join("scripts"))
}

/// The `.lua` files in `dir`, sorted by name. A missing folder has none.
pub fn list_scripts(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file() && p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("lua"))
        })
        .collect();
    out.sort_by_key(|p| script_label(p).to_lowercase());
    out.truncate(MAX_LISTED);
    out
}

/// Makes a new script in `dir`, "Script 1.lua" or the first number not taken, with a short example to start from.
pub fn new_script_file(dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not make the scripts folder: {e}"))?;
    let path = (1..1000)
        .map(|n| dir.join(format!("Script {n}.lua")))
        .find(|p| !p.exists())
        .ok_or("There are too many new scripts in the folder")?;
    let template = "-- A Sprixel script. The Scripting section of the README lists the sprixel API.\n\
                    local w, h = sprixel.size()\n\
                    print(\"The sprite is \" .. w .. \" by \" .. h)\n";
    std::fs::write(&path, template).map_err(|e| format!("Could not write the script: {e}"))?;
    Ok(path)
}

/// The name shown for a script: its file name without `.lua`.
pub fn script_label(path: &Path) -> String {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("Script").to_string()
}

impl App {
    /// Runs the script in the file at `path`, and reports how it went in the status bar.
    pub(crate) fn run_script_file(&mut self, path: &Path) {
        self.last_script = Some(path.to_path_buf());
        let name = script_label(path);
        let source = match std::fs::metadata(path) {
            Ok(m) if m.len() > MAX_SCRIPT_BYTES => Err("the file is too large".to_string()),
            Ok(_) => std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        let result = source.and_then(|s| self.run_script(&s, &name));
        match result {
            Ok(out) if out.is_empty() => self.set_status(format!("Ran {name}")),
            Ok(out) => self.set_status(format!("{name}: {out}")),
            Err(e) => self.set_status(format!("{name} failed: {e}")),
        }
    }

    /// Makes a new script in the scripts folder and opens it in the system's text editor.
    pub(crate) fn new_script(&mut self) {
        let made =
            scripts_dir().ok_or("There is no folder to keep scripts in".to_string()).and_then(|d| new_script_file(&d));
        match made {
            Ok(path) => {
                let name = script_label(&path);
                self.last_script = Some(path.clone());
                match crate::platform::open_with_default_app(&path) {
                    Ok(()) => self.set_status(format!(
                        "Made {name}: save it, then File › Extensions › Scripts › Run Last Script"
                    )),
                    Err(e) => self.set_status(format!("Made {name}, but could not open it: {e}")),
                }
            }
            Err(e) => self.set_status(e),
        }
    }

    /// Opens the last script run in the system's text editor.
    pub(crate) fn edit_last_script(&mut self) {
        match self.last_script.clone() {
            Some(path) => {
                if let Err(e) = crate::platform::open_with_default_app(&path) {
                    self.set_status(format!("Could not open the script: {e}"));
                }
            }
            None => self.set_status("No script has been run yet"),
        }
    }

    /// Runs Lua `source` against the open document as one undo step, and returns what it printed. On an error
    /// the document, palette, colours and selection go back to how they were, and no step is left behind.
    pub(crate) fn run_script(&mut self, source: &str, name: &str) -> Result<String, String> {
        let settings = HashMap::new();
        self.guarded("Run Script", |app| {
            run_sandboxed(app, Perms::ALL, &settings, |lua| lua.load(source).set_name(format!("={name}")).exec())
        })
    }

    /// Runs `run` as one undo step named `label`, palette included. If it fails, the document, palette, current
    /// layer and frame, selection and colours go back to how they were, and no step is left behind.
    pub(crate) fn guarded(
        &mut self,
        label: &'static str,
        run: impl FnOnce(&mut App) -> Result<String, String>,
    ) -> Result<String, String> {
        self.commit_floating();
        let saved = Saved::take(self);
        self.step_label = label;
        self.begin_transaction();
        // The step keeps the palette too, since a script may change it.
        self.push_undo_with_palette();
        let result = run(self);
        self.end_transaction();
        self.settle();
        if result.is_err() {
            saved.put_back(self);
            self.discard_undo_step();
        }
        result
    }

    /// Keeps the current layer, frame and swatch in range after a script changed the document.
    pub(crate) fn settle(&mut self) {
        self.layer = self.layer.min(self.doc.layers.len() - 1);
        self.frame = self.frame.min(self.doc.frames.len() - 1);
        self.palette_sel = self.palette_sel.min(self.palette.len().saturating_sub(1));
    }
}

/// `set_pixel`'s arguments: x, y, red, green, blue, then alpha, frame and layer, which may be left out.
type SetPixelArgs = (i32, i32, i64, i64, i64, Option<i64>, Option<i64>, Option<i64>);

/// What a run of Lua may change. Reading is always allowed. Scripts the user runs may change everything; a plugin
/// only what it declares.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Perms {
    pub pixels: bool,
    /// Layers, frames, tags, and which layer and frame are current.
    pub layers: bool,
    /// The palette and the primary and secondary colours.
    pub palette: bool,
    pub selection: bool,
}

impl Perms {
    pub const ALL: Perms = Perms { pixels: true, layers: true, palette: true, selection: true };

    /// The permission names a plugin may declare, with what each allows.
    pub const NAMES: [(&'static str, &'static str); 4] = [
        ("pixels", "change pixels"),
        ("layers", "change layers, frames and tags"),
        ("palette", "change the palette and colours"),
        ("selection", "change the selection"),
    ];

    /// Adds the permission called `name`. False if there is no such permission.
    pub fn grant(&mut self, name: &str) -> bool {
        match name {
            "pixels" => self.pixels = true,
            "layers" => self.layers = true,
            "palette" => self.palette = true,
            "selection" => self.selection = true,
            _ => return false,
        }
        true
    }

    /// The names of the permissions given, for showing to the user.
    pub fn names(self) -> Vec<&'static str> {
        let on = [self.pixels, self.layers, self.palette, self.selection];
        Perms::NAMES.iter().zip(on).filter(|(_, on)| *on).map(|((name, _), _)| *name).collect()
    }
}

/// Refuses a change the run has no permission for.
fn need(allowed: bool, what: &str) -> mlua::Result<()> {
    if allowed {
        Ok(())
    } else {
        Err(fail(format!("this plugin has no permission to {what}")))
    }
}

/// What a script can change, kept so a failed run can be put back exactly.
pub(crate) struct Saved {
    doc: crate::doc::Sprite,
    palette: Vec<Rgba>,
    place: (usize, usize),
    selection: (Option<IRect>, Option<crate::selection::SelectionMask>),
    colours: (Rgba, Rgba),
    dirty: bool,
}

impl Saved {
    pub(crate) fn take(app: &App) -> Saved {
        Saved {
            doc: app.doc.clone(),
            palette: app.palette.clone(),
            place: (app.layer, app.frame),
            selection: (app.selection, app.selection_mask.clone()),
            colours: (app.primary, app.secondary),
            dirty: app.dirty,
        }
    }

    pub(crate) fn put_back(self, app: &mut App) {
        app.doc = self.doc;
        app.palette = self.palette;
        (app.layer, app.frame) = self.place;
        (app.selection, app.selection_mask) = self.selection;
        (app.primary, app.secondary) = self.colours;
        app.dirty = self.dirty;
        app.settle();
    }
}

fn fail(msg: impl Into<String>) -> mlua::Error {
    mlua::Error::runtime(msg.into())
}

/// A colour from Lua numbers, each clamped to 0–255.
pub(crate) fn colour(r: i64, g: i64, b: i64, a: Option<i64>) -> Rgba {
    let c = |v: i64| v.clamp(0, 255) as u8;
    [c(r), c(g), c(b), c(a.unwrap_or(255))]
}

/// A 1-based index from Lua as a 0-based one, or the current one when it is left out.
fn index(given: Option<i64>, current: usize, count: usize, what: &str) -> mlua::Result<usize> {
    match given {
        None => Ok(current),
        Some(i) if i >= 1 && (i as u64) <= count as u64 => Ok(i as usize - 1),
        Some(i) => Err(fail(format!("there is no {what} {i}"))),
    }
}

/// Refuses drawing on layer `li` when it is a folder, locked, or a tilemap.
fn paintable(app: &App, li: usize) -> mlua::Result<()> {
    let l = &app.doc.layers[li];
    let n = li + 1;
    if l.folder {
        Err(fail(format!("layer {n} is a folder and has no pixels")))
    } else if l.locked {
        Err(fail(format!("layer {n} is locked")))
    } else if l.tilemap {
        Err(fail(format!("layer {n} is a tilemap: use Layer › Convert to Pixels first")))
    } else {
        Ok(())
    }
}

fn palette_unlocked(app: &App) -> mlua::Result<()> {
    if app.palette_locked {
        Err(fail("the palette is locked"))
    } else {
        Ok(())
    }
}

/// A fresh Lua with only the string, table, math, utf8 and coroutine libraries, no way to load code or reach
/// files, a memory limit, and a stop after the time limit.
pub(crate) fn sandbox() -> Result<Lua, String> {
    let libs = StdLib::STRING | StdLib::TABLE | StdLib::MATH | StdLib::UTF8 | StdLib::COROUTINE;
    let lua = Lua::new_with(libs, LuaOptions::new()).map_err(|e| e.to_string())?;
    let globals = lua.globals();
    for name in ["dofile", "loadfile", "load", "require", "collectgarbage"] {
        globals.raw_set(name, Value::Nil).map_err(|e| e.to_string())?;
    }
    lua.set_memory_limit(MEMORY_LIMIT).map_err(|e| e.to_string())?;
    let start = Instant::now();
    lua.set_hook(HookTriggers::default().every_nth_instruction(10_000), move |_, _| {
        if start.elapsed() > TIME_LIMIT {
            Err(fail("the script ran for too long"))
        } else {
            Ok(VmState::Continue)
        }
    })
    .map_err(|e| e.to_string())?;
    Ok(lua)
}

/// Runs `body` in a fresh sandbox with the `sprixel` table bound to `app`, allowing the changes in `perms`.
/// `settings` are a plugin's setting values, read with `sprixel.setting(key)`. Returns what was printed.
pub(crate) fn run_sandboxed(
    app: &mut App,
    perms: Perms,
    settings: &HashMap<String, f64>,
    body: impl FnOnce(&Lua) -> mlua::Result<()>,
) -> Result<String, String> {
    let lua = sandbox()?;
    let app = RefCell::new(app);
    let output = RefCell::new(String::new());
    let result = lua.scope(|scope| {
        let api = lua.create_table()?;
        // Document
        api.set(
            "size",
            scope.create_function(|_, ()| {
                let a = app.borrow();
                Ok((a.doc.w, a.doc.h))
            })?,
        )?;
        api.set("layer_count", scope.create_function(|_, ()| Ok(app.borrow().doc.layers.len()))?)?;
        api.set("frame_count", scope.create_function(|_, ()| Ok(app.borrow().doc.frames.len()))?)?;
        api.set("current_layer", scope.create_function(|_, ()| Ok(app.borrow().layer + 1))?)?;
        api.set("current_frame", scope.create_function(|_, ()| Ok(app.borrow().frame + 1))?)?;
        api.set(
            "set_current_layer",
            scope.create_function(|_, i: i64| {
                need(perms.layers, "change which layer is current")?;
                let mut a = app.borrow_mut();
                let n = a.doc.layers.len();
                a.layer = index(Some(i), 0, n, "layer")?;
                Ok(())
            })?,
        )?;
        api.set(
            "set_current_frame",
            scope.create_function(|_, i: i64| {
                need(perms.layers, "change which frame is current")?;
                let mut a = app.borrow_mut();
                let n = a.doc.frames.len();
                a.frame = index(Some(i), 0, n, "frame")?;
                Ok(())
            })?,
        )?;
        // Pixels
        api.set(
            "get_pixel",
            scope.create_function(|_, (x, y, f, l): (i32, i32, Option<i64>, Option<i64>)| {
                let a = app.borrow();
                let fi = index(f, a.frame, a.doc.frames.len(), "frame")?;
                let li = index(l, a.layer, a.doc.layers.len(), "layer")?;
                let [r, g, b, al] = a.doc.cel(fi, li).get(x, y);
                Ok((r, g, b, al))
            })?,
        )?;
        api.set(
            "set_pixel",
            scope.create_function(|_, (x, y, r, g, b, al, f, l): SetPixelArgs| {
                need(perms.pixels, "change pixels")?;
                let mut a = app.borrow_mut();
                let fi = index(f, a.frame, a.doc.frames.len(), "frame")?;
                let li = index(l, a.layer, a.doc.layers.len(), "layer")?;
                paintable(&a, li)?;
                a.doc.cel_mut(fi, li).set(x, y, colour(r, g, b, al));
                Ok(())
            })?,
        )?;
        // Layers
        api.set(
            "layer_name",
            scope.create_function(|_, i: i64| {
                let a = app.borrow();
                let li = index(Some(i), 0, a.doc.layers.len(), "layer")?;
                Ok(a.doc.layers[li].name.clone())
            })?,
        )?;
        api.set(
            "set_layer_name",
            scope.create_function(|_, (i, name): (i64, String)| {
                need(perms.layers, "change layers")?;
                let mut a = app.borrow_mut();
                let li = index(Some(i), 0, a.doc.layers.len(), "layer")?;
                a.doc.layers[li].name = name.chars().take(100).collect();
                Ok(())
            })?,
        )?;
        api.set(
            "layer_visible",
            scope.create_function(|_, i: i64| {
                let a = app.borrow();
                let li = index(Some(i), 0, a.doc.layers.len(), "layer")?;
                Ok(a.doc.layers[li].visible)
            })?,
        )?;
        api.set(
            "set_layer_visible",
            scope.create_function(|_, (i, v): (i64, bool)| {
                need(perms.layers, "change layers")?;
                let mut a = app.borrow_mut();
                let li = index(Some(i), 0, a.doc.layers.len(), "layer")?;
                a.doc.layers[li].visible = v;
                Ok(())
            })?,
        )?;
        api.set(
            "layer_opacity",
            scope.create_function(|_, i: i64| {
                let a = app.borrow();
                let li = index(Some(i), 0, a.doc.layers.len(), "layer")?;
                Ok(a.doc.layers[li].opacity)
            })?,
        )?;
        api.set(
            "set_layer_opacity",
            scope.create_function(|_, (i, v): (i64, i64)| {
                need(perms.layers, "change layers")?;
                let mut a = app.borrow_mut();
                let li = index(Some(i), 0, a.doc.layers.len(), "layer")?;
                a.doc.layers[li].opacity = v.clamp(0, 255) as u8;
                Ok(())
            })?,
        )?;
        api.set(
            "add_layer",
            scope.create_function(|_, name: Option<String>| {
                need(perms.layers, "add layers")?;
                let mut a = app.borrow_mut();
                if a.doc.layers.len() >= 256 {
                    return Err(fail("a sprite can have at most 256 layers"));
                }
                let at = a.doc.layers.len();
                let name = name.unwrap_or_else(|| format!("Layer {}", at + 1));
                a.doc.insert_layer(at, crate::doc::Layer::new(name.chars().take(100).collect::<String>()), None);
                a.layer = at;
                Ok(at + 1)
            })?,
        )?;
        // Frames and animation
        api.set(
            "add_frame",
            scope.create_function(|_, ()| {
                need(perms.layers, "add frames")?;
                let mut a = app.borrow_mut();
                if a.doc.frames.len() >= 10_000 {
                    return Err(fail("a sprite can have at most 10000 frames"));
                }
                let f = a.frame;
                a.frame = a.doc.new_frame_after(f);
                Ok(a.frame + 1)
            })?,
        )?;
        api.set(
            "frame_duration",
            scope.create_function(|_, i: Option<i64>| {
                let a = app.borrow();
                let fi = index(i, a.frame, a.doc.frames.len(), "frame")?;
                Ok(a.doc.frames[fi].duration)
            })?,
        )?;
        api.set(
            "set_frame_duration",
            scope.create_function(|_, (i, ms): (i64, i64)| {
                need(perms.layers, "change frames")?;
                let mut a = app.borrow_mut();
                let fi = index(Some(i), 0, a.doc.frames.len(), "frame")?;
                if !(1..=60_000).contains(&ms) {
                    return Err(fail("a frame lasts 1 to 60000 milliseconds"));
                }
                a.doc.frames[fi].duration = ms as u32;
                Ok(())
            })?,
        )?;
        api.set("tag_count", scope.create_function(|_, ()| Ok(app.borrow().doc.tags.len()))?)?;
        api.set(
            "tag",
            scope.create_function(|_, i: i64| {
                let a = app.borrow();
                let ti = index(Some(i), 0, a.doc.tags.len(), "tag")?;
                let t = &a.doc.tags[ti];
                Ok((t.name.clone(), t.from + 1, t.to + 1))
            })?,
        )?;
        api.set(
            "add_tag",
            scope.create_function(|_, (name, first, last): (String, i64, i64)| {
                need(perms.layers, "add tags")?;
                let mut a = app.borrow_mut();
                let n = a.doc.frames.len();
                let from = index(Some(first), 0, n, "frame")?;
                let to = index(Some(last), 0, n, "frame")?;
                if to < from {
                    return Err(fail("a tag's last frame comes before its first"));
                }
                let ti = a.doc.add_tag(from..to + 1);
                a.doc.tags[ti].name = name.chars().take(100).collect();
                Ok(ti + 1)
            })?,
        )?;
        // Palette
        api.set("palette_size", scope.create_function(|_, ()| Ok(app.borrow().palette.len()))?)?;
        api.set(
            "palette_colour",
            scope.create_function(|_, i: i64| {
                let a = app.borrow();
                let pi = index(Some(i), 0, a.palette.len(), "palette colour")?;
                let [r, g, b, al] = a.palette[pi];
                Ok((r, g, b, al))
            })?,
        )?;
        api.set(
            "set_palette_colour",
            scope.create_function(|_, (i, r, g, b, al): (i64, i64, i64, i64, Option<i64>)| {
                need(perms.palette, "change the palette")?;
                let mut a = app.borrow_mut();
                palette_unlocked(&a)?;
                let pi = index(Some(i), 0, a.palette.len(), "palette colour")?;
                a.palette[pi] = colour(r, g, b, al);
                Ok(())
            })?,
        )?;
        api.set(
            "add_palette_colour",
            scope.create_function(|_, (r, g, b, al): (i64, i64, i64, Option<i64>)| {
                need(perms.palette, "change the palette")?;
                let mut a = app.borrow_mut();
                palette_unlocked(&a)?;
                if a.palette.len() >= 256 {
                    return Err(fail("the palette holds at most 256 colours"));
                }
                a.palette.push(colour(r, g, b, al));
                Ok(a.palette.len())
            })?,
        )?;
        // Colours
        api.set(
            "primary",
            scope.create_function(|_, ()| {
                let [r, g, b, al] = app.borrow().primary;
                Ok((r, g, b, al))
            })?,
        )?;
        api.set(
            "set_primary",
            scope.create_function(|_, (r, g, b, al): (i64, i64, i64, Option<i64>)| {
                need(perms.palette, "change the colours")?;
                app.borrow_mut().primary = colour(r, g, b, al);
                Ok(())
            })?,
        )?;
        api.set(
            "secondary",
            scope.create_function(|_, ()| {
                let [r, g, b, al] = app.borrow().secondary;
                Ok((r, g, b, al))
            })?,
        )?;
        api.set(
            "set_secondary",
            scope.create_function(|_, (r, g, b, al): (i64, i64, i64, Option<i64>)| {
                need(perms.palette, "change the colours")?;
                app.borrow_mut().secondary = colour(r, g, b, al);
                Ok(())
            })?,
        )?;
        // Selection
        // No values (nil) when nothing is selected.
        api.set(
            "selection",
            scope.create_function(|_, ()| {
                let r = app.borrow().selection;
                Ok(mlua::Variadic::from_iter(r.map(|r| [r.x, r.y, r.w, r.h]).into_iter().flatten()))
            })?,
        )?;
        api.set(
            "select",
            scope.create_function(|_, (x, y, w, h): (i32, i32, i32, i32)| {
                need(perms.selection, "change the selection")?;
                let mut a = app.borrow_mut();
                let r = IRect::new(x, y, w, h).intersect(&a.doc.bounds());
                if r.w <= 0 || r.h <= 0 {
                    return Err(fail("the selection would be empty or off the sprite"));
                }
                a.selection = Some(r);
                a.selection_mask = None;
                Ok(())
            })?,
        )?;
        api.set(
            "deselect",
            scope.create_function(|_, ()| {
                need(perms.selection, "change the selection")?;
                let mut a = app.borrow_mut();
                a.selection = None;
                a.selection_mask = None;
                Ok(())
            })?,
        )?;
        api.set("setting", scope.create_function(|_, key: String| Ok(settings.get(&key).copied()))?)?;
        lua.globals().set("sprixel", api)?;
        // `print` adds to what the status bar shows when the script ends.
        lua.globals().set(
            "print",
            scope.create_function(|lua, args: mlua::Variadic<Value>| {
                let mut out = output.borrow_mut();
                // Like Lua's own print: nil, true and false by name, numbers and strings as text.
                let parts: Vec<String> = args
                    .iter()
                    .map(|v| match v {
                        Value::Nil => "nil".to_string(),
                        Value::Boolean(b) => b.to_string(),
                        _ => match lua.coerce_string(v.clone()) {
                            Ok(Some(s)) => s.to_string_lossy(),
                            _ => v.type_name().to_string(),
                        },
                    })
                    .collect();
                if parts.is_empty() {
                    return Ok(());
                }
                if !out.is_empty() {
                    out.push_str("  ·  ");
                }
                out.push_str(&parts.join(" "));
                out.truncate(MAX_OUTPUT);
                Ok(())
            })?,
        )?;
        body(&lua)
    });
    result.map_err(|e| e.to_string())?;
    Ok(output.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Cmd;
    use crate::core::CLEAR;

    #[test]
    fn a_script_draws_pixels_as_one_undo_step() {
        let mut app = App::new();
        let out = app
            .run_script("for x = 0, 3 do sprixel.set_pixel(x, 0, 255, 0, 0) end print(sprixel.get_pixel(2, 0))", "Red")
            .unwrap();
        assert_eq!(out, "255 0 0 255", "print reports to the caller");
        assert_eq!(app.cel().get(3, 0), [255, 0, 0, 255]);
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(0, 0), CLEAR, "one undo takes back the whole script");
        assert_eq!(app.cel().get(3, 0), CLEAR);
    }

    #[test]
    fn a_failing_script_leaves_the_document_as_it_was() {
        let mut app = App::new();
        app.doc.cel_mut(0, 0).set(1, 1, [9, 9, 9, 255]);
        let err =
            app.run_script("sprixel.set_pixel(0, 0, 1, 2, 3)\nsprixel.add_layer('x')\nerror('stop here')", "Broken");
        assert!(err.as_ref().unwrap_err().contains("Broken:3"), "the error names the script and line: {err:?}");
        assert_eq!(app.cel().get(0, 0), CLEAR, "the pixel it set is gone");
        assert_eq!(app.doc.layers.len(), 1, "and the layer it added");
        assert_eq!(app.cel().get(1, 1), [9, 9, 9, 255]);
        assert!(!app.can_undo(), "no undo step is left behind");
    }

    #[test]
    fn scripts_cannot_reach_files_or_run_forever_or_use_up_memory() {
        let mut app = App::new();
        for (script, why) in [
            ("io.open('/etc/passwd')", "no io"),
            ("os.execute('true')", "no os"),
            ("require('x')", "no require"),
            ("load('return 1')()", "no load"),
            ("while true do end", "time limit"),
            ("local t = {} for i = 1, 1e9 do t[i] = string.rep('x', 64) .. i end", "memory limit"),
        ] {
            assert!(app.run_script(script, "Sandbox").is_err(), "{why}");
        }
        let msg = app.run_script("while true do end", "Loop").unwrap_err();
        assert!(msg.contains("too long"), "{msg}");
    }

    #[test]
    fn the_api_reaches_layers_frames_tags_and_the_selection() {
        let mut app = App::new();
        let out = app
            .run_script(
                "local w, h = sprixel.size()
                 local l = sprixel.add_layer('Ink')
                 sprixel.set_layer_opacity(l, 128)
                 local f = sprixel.add_frame()
                 sprixel.set_frame_duration(f, 250)
                 local t = sprixel.add_tag('Walk', 1, 2)
                 sprixel.select(2, 3, 4, 5)
                 local x, y, sw, sh = sprixel.selection()
                 local tag_name, tag_first, tag_last = sprixel.tag(t)
                 print(w == h, sprixel.layer_count(), sprixel.layer_name(l), sprixel.frame_count(),
                       sprixel.frame_duration(2), tag_name, tag_first, tag_last, x, y, sw, sh)
                 sprixel.deselect()
                 print(sprixel.selection())",
                "Api",
            )
            .unwrap();
        assert_eq!(out, "true 2 Ink 2 250 Walk 1 2 2 3 4 5", "with no selection, print gets nothing to show");
        assert_eq!(app.doc.layers[1].opacity, 128);
        assert_eq!((app.layer, app.frame), (1, 1), "the new layer and frame become current");
        assert!(app.run_script("sprixel.layer_name(9)", "Bad").unwrap_err().contains("no layer 9"));
    }

    #[test]
    fn the_palette_and_colours_can_be_read_and_changed_unless_locked() {
        let mut app = App::new();
        app.palette = vec![[1, 2, 3, 255]];
        let out = app
            .run_script(
                "local n = sprixel.add_palette_colour(10, 20, 30)
                 sprixel.set_palette_colour(1, 300, -5, 7, 128)
                 sprixel.set_primary(sprixel.palette_colour(n))
                 print(sprixel.palette_size())",
                "Palette",
            )
            .unwrap();
        assert_eq!(out, "2");
        assert_eq!(app.palette, vec![[255, 0, 7, 128], [10, 20, 30, 255]], "values are clamped to 0–255");
        assert_eq!(app.primary, [10, 20, 30, 255]);
        app.run(Cmd::Undo);
        assert_eq!(app.palette, vec![[1, 2, 3, 255]], "undo brings the palette back");
        app.palette_locked = true;
        assert!(app.run_script("sprixel.add_palette_colour(0, 0, 0)", "Locked").unwrap_err().contains("locked"));
    }

    #[test]
    fn locked_and_folder_layers_refuse_pixels() {
        let mut app = App::new();
        app.doc.layers[0].locked = true;
        assert!(app.run_script("sprixel.set_pixel(0, 0, 1, 1, 1)", "Locked").unwrap_err().contains("locked"));
        app.doc.layers[0].locked = false;
        app.doc.layers[0].folder = true;
        assert!(app.run_script("sprixel.set_pixel(0, 0, 1, 1, 1)", "Folder").unwrap_err().contains("folder"));
    }

    #[test]
    fn the_readme_example_runs() {
        let readme = include_str!("../README.md");
        let start = readme.find("```lua\n").expect("the README has a Lua example") + "```lua\n".len();
        let example = &readme[start..start + readme[start..].find("```").unwrap()];
        let mut app = App::new();
        let (w, h) = (app.doc.w, app.doc.h);
        let out = app.run_script(example, "Example").unwrap();
        assert_eq!(out, format!("drew {} pixels", w.min(h)));
        assert_eq!(app.cel().get(2, 2), [255, 0, 0, 255]);
        assert_eq!(app.doc.layers[app.layer].name, "Diagonal");
    }

    #[test]
    fn a_new_script_gets_the_first_free_name_and_runs() {
        let dir = std::env::temp_dir().join(format!("sprixel-new-script-{}", std::process::id()));
        let first = new_script_file(&dir).unwrap();
        let second = new_script_file(&dir).unwrap();
        assert_eq!((script_label(&first), script_label(&second)), ("Script 1".to_string(), "Script 2".to_string()));
        let source = std::fs::read_to_string(&first).unwrap();
        let out = App::new().run_script(&source, "Script 1").unwrap();
        assert!(out.starts_with("The sprite is "), "the template runs: {out}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn scripts_are_listed_from_a_folder_by_name() {
        let dir = std::env::temp_dir().join(format!("sprixel-scripts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["b.lua", "A.lua", "notes.txt"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        let names: Vec<String> = list_scripts(&dir).iter().map(|p| script_label(p)).collect();
        assert_eq!(names, ["A", "b"]);
        assert!(list_scripts(&dir.join("missing")).is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn running_a_script_file_reports_in_the_status_bar() {
        let dir = std::env::temp_dir().join(format!("sprixel-script-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Hello.lua");
        std::fs::write(&path, "print('hi')").unwrap();
        let mut app = App::new();
        app.run_script_file(&path);
        assert_eq!(app.status, "Hello: hi");
        assert_eq!(app.last_script.as_deref(), Some(path.as_path()));
        app.run_script_file(&dir.join("Missing.lua"));
        assert!(app.status.starts_with("Missing failed"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
