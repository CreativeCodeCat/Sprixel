//! Plugins: each is a folder in the plugins folder holding a `plugin.lua` that returns a table naming the plugin,
//! what it may change, its settings, and the commands, effects and tools it adds. Plugins run in the scripting
//! sandbox, start disabled, and are refused any change their permissions do not cover. Which plugins are enabled,
//! and their setting values, are kept in `plugins.json` in the config folder.

use crate::app::App;
use crate::core::Rgba;
use crate::scripting::{run_sandboxed, sandbox, Perms, Saved};
use mlua::{Function, Lua, Table};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// Most plugins loaded, and most commands, effects, tools or settings one plugin may add.
const MAX_PLUGINS: usize = 100;
const MAX_ITEMS: usize = 50;
/// Largest `plugin.lua` read.
const MAX_SOURCE_BYTES: u64 = 4 << 20;

/// A number a plugin lets the user set, read in the plugin with `sprixel.setting(key)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub key: String,
    pub label: String,
    pub default: f64,
    pub min: f64,
    pub max: f64,
}

impl Setting {
    /// The setting's label in the settings dialog, with its range when it has one.
    pub fn field_label(&self) -> String {
        match (self.min > f64::MIN, self.max < f64::MAX) {
            (true, true) => format!("{} ({} to {})", self.label, format_number(self.min), format_number(self.max)),
            (true, false) => format!("{} ({} or more)", self.label, format_number(self.min)),
            (false, true) => format!("{} (up to {})", self.label, format_number(self.max)),
            (false, false) => self.label.clone(),
        }
    }
}

/// A plugin as found on disk. A plugin whose `plugin.lua` could not be read keeps the reason in `error`, and
/// adds nothing.
pub struct Plugin {
    /// The plugin's folder name, which identifies it in the saved state.
    pub id: String,
    pub dir: PathBuf,
    source: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub perms: Perms,
    pub commands: Vec<String>,
    pub effects: Vec<String>,
    pub tools: Vec<String>,
    pub settings: Vec<Setting>,
    pub error: Option<String>,
}

/// Which plugins are enabled, by folder name, and the setting values changed from their defaults.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PluginState {
    pub enabled: Vec<String>,
    pub values: BTreeMap<String, BTreeMap<String, f64>>,
}

/// A plugin tool's press-to-release, kept so it can be put back if the plugin fails partway.
pub struct Gesture {
    saved: Saved,
    start: (i32, i32),
    last: (i32, i32),
}

/// The plugins folder: `plugins` in the data folder.
pub fn plugins_dir() -> Option<PathBuf> {
    crate::settings::data_dir().map(|d| d.join("plugins"))
}

/// Where the enabled plugins and their settings are kept: `plugins.json` in the config folder.
pub fn state_file() -> Option<PathBuf> {
    crate::settings::config_dir().map(|d| d.join("plugins.json"))
}

/// The plugins in `dir`: each folder with a `plugin.lua`, sorted by name.
pub fn discover(dir: &Path) -> Vec<Plugin> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<Plugin> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("plugin.lua").is_file())
        .take(MAX_PLUGINS)
        .map(|folder| {
            let id = folder.file_name().and_then(|n| n.to_str()).unwrap_or("plugin").to_string();
            let file = folder.join("plugin.lua");
            let source = match std::fs::metadata(&file) {
                Ok(m) if m.len() > MAX_SOURCE_BYTES => Err("plugin.lua is too large".to_string()),
                Ok(_) => {
                    std::fs::read(&file).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| e.to_string())
                }
                Err(e) => Err(e.to_string()),
            };
            match source {
                Ok(source) => load_plugin(&id, &folder, source),
                Err(e) => Plugin { error: Some(e), ..empty(&id, &folder) },
            }
        })
        .collect();
    out.sort_by_key(|p| p.name.to_lowercase());
    out
}

fn empty(id: &str, dir: &Path) -> Plugin {
    Plugin {
        id: id.to_string(),
        dir: dir.to_path_buf(),
        source: String::new(),
        name: id.to_string(),
        version: String::new(),
        description: String::new(),
        perms: Perms::default(),
        commands: Vec::new(),
        effects: Vec::new(),
        tools: Vec::new(),
        settings: Vec::new(),
        error: None,
    }
}

/// Reads a plugin from the source of its `plugin.lua`. A broken one is kept with the reason in `error`.
pub fn load_plugin(id: &str, dir: &Path, source: String) -> Plugin {
    let mut p = empty(id, dir);
    if let Err(e) = read_manifest(&source, &mut p) {
        p = Plugin { error: Some(e), ..empty(id, dir) };
    }
    p.source = source;
    p
}

/// The tables in the list `key` of `t`, or none when it is left out.
fn items(t: &Table, key: &str) -> Result<Vec<Table>, String> {
    let Some(list) = t.get::<Option<Table>>(key).map_err(|_| format!("{key} must be a list"))? else {
        return Ok(Vec::new());
    };
    let out: Vec<Table> = list
        .sequence_values::<Table>()
        .collect::<Result<_, _>>()
        .map_err(|_| format!("each of {key} must be a table"))?;
    if out.len() > MAX_ITEMS {
        return Err(format!("a plugin can add at most {MAX_ITEMS} {key}"));
    }
    Ok(out)
}

/// An item's name: a string of 1 to 60 characters.
fn item_name(item: &Table, what: &str) -> Result<String, String> {
    match item.get::<Option<String>>("name") {
        Ok(Some(n)) if !n.trim().is_empty() => Ok(n.trim().chars().take(60).collect()),
        _ => Err(format!("each {what} needs a name")),
    }
}

/// Fills `p` from the table `source` returns, checking each part.
fn read_manifest(source: &str, p: &mut Plugin) -> Result<(), String> {
    let lua = sandbox()?;
    let t: Table = lua.load(source).set_name("=plugin.lua").eval().map_err(|e| e.to_string())?;
    p.name = match t.get::<Option<String>>("name") {
        Ok(Some(n)) if !n.trim().is_empty() => n.trim().chars().take(60).collect(),
        _ => return Err("the plugin needs a name".into()),
    };
    p.version = t.get::<Option<String>>("version").ok().flatten().unwrap_or_default().chars().take(20).collect();
    p.description =
        t.get::<Option<String>>("description").ok().flatten().unwrap_or_default().chars().take(300).collect();
    if let Some(list) = t.get::<Option<Table>>("permissions").map_err(|_| "permissions must be a list")? {
        for name in list.sequence_values::<String>() {
            let name = name.map_err(|_| "each permission must be a name")?;
            if !p.perms.grant(&name) {
                return Err(format!("there is no permission called {name}"));
            }
        }
    }
    for item in items(&t, "commands")? {
        p.commands.push(item_name(&item, "command")?);
        if !matches!(item.get::<mlua::Value>("run"), Ok(mlua::Value::Function(_))) {
            return Err("each command needs a run function".into());
        }
    }
    for item in items(&t, "effects")? {
        p.effects.push(item_name(&item, "effect")?);
        if !matches!(item.get::<mlua::Value>("pixel"), Ok(mlua::Value::Function(_))) {
            return Err("each effect needs a pixel function".into());
        }
    }
    if !p.effects.is_empty() && !p.perms.pixels {
        return Err("a plugin with effects needs the pixels permission".into());
    }
    for item in items(&t, "tools")? {
        p.tools.push(item_name(&item, "tool")?);
        let has = |f: &str| matches!(item.get::<mlua::Value>(f), Ok(mlua::Value::Function(_)));
        if !(has("on_press") || has("on_drag") || has("on_release")) {
            return Err("each tool needs on_press, on_drag or on_release".into());
        }
    }
    for item in items(&t, "settings")? {
        let key = match item.get::<Option<String>>("key") {
            Ok(Some(k)) if !k.is_empty() => k.chars().take(40).collect::<String>(),
            _ => return Err("each setting needs a key".into()),
        };
        let label = item.get::<Option<String>>("label").ok().flatten().unwrap_or_else(|| key.clone());
        let num = |f: &str| item.get::<Option<f64>>(f).map_err(|_| format!("the setting {key}'s {f} must be a number"));
        let default = num("default")?.ok_or_else(|| format!("the setting {key} needs a default"))?;
        let (min, max) = (num("min")?.unwrap_or(f64::MIN), num("max")?.unwrap_or(f64::MAX));
        if !(min <= default && default <= max) {
            return Err(format!("the setting {key}'s default is outside its range"));
        }
        p.settings.push(Setting { key, label: label.chars().take(40).collect(), default, min, max });
    }
    Ok(())
}

/// Reads the saved plugin state. A missing or broken file is an empty state.
pub fn read_state(path: &Path) -> PluginState {
    let Ok(text) = std::fs::read_to_string(path) else { return PluginState::default() };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else { return PluginState::default() };
    let enabled = json["enabled"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect());
    let mut values = BTreeMap::new();
    if let Some(plugins) = json["settings"].as_object() {
        for (id, keys) in plugins {
            let keys: BTreeMap<String, f64> = keys
                .as_object()
                .map(|o| o.iter().filter_map(|(k, v)| v.as_f64().map(|v| (k.clone(), v))).collect())
                .unwrap_or_default();
            values.insert(id.clone(), keys);
        }
    }
    PluginState { enabled: enabled.unwrap_or_default(), values }
}

/// Writes the plugin state as JSON, making the folder if need be.
pub fn write_state(path: &Path, state: &PluginState) -> Result<(), String> {
    let json = serde_json::json!({ "enabled": state.enabled, "settings": state.values });
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    crate::formats::write_atomically(path, serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?.as_bytes())
        .map_err(|e| e.to_string())
}

/// Evaluates a plugin's table in `lua` and returns the function `field` of item `index` in its list `list`.
fn plugin_fn(lua: &Lua, source: &str, list: &str, index: usize, field: &str) -> mlua::Result<Option<Function>> {
    let t: Table = lua.load(source).set_name("=plugin.lua").eval()?;
    let items: Table = t.get(list)?;
    let item: Table = items.get(index + 1)?;
    item.get(field)
}

/// A plugin tool's three moments: the press, each move while held, and the release.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Press,
    Drag,
    Release,
}

impl App {
    /// Finds the plugins and reads which are enabled. Called once a window opens; tests leave it out.
    pub(crate) fn load_plugins(&mut self) {
        self.plugins = plugins_dir().map(|d| discover(&d)).unwrap_or_default();
        self.plugin_state_path = state_file();
        self.plugin_state = self.plugin_state_path.as_deref().map(read_state).unwrap_or_default();
        self.plugin_tool = None;
    }

    /// Whether plugin `p` is there, loaded without errors, and enabled.
    pub(crate) fn plugin_enabled(&self, p: usize) -> bool {
        self.plugins.get(p).is_some_and(|pl| pl.error.is_none() && self.plugin_state.enabled.contains(&pl.id))
    }

    /// Plugin `p`'s setting values: the saved ones, or the defaults.
    fn plugin_values(&self, p: usize) -> HashMap<String, f64> {
        let Some(pl) = self.plugins.get(p) else { return HashMap::new() };
        let saved = self.plugin_state.values.get(&pl.id);
        pl.settings
            .iter()
            .map(|s| {
                let v = saved.and_then(|m| m.get(&s.key)).copied().unwrap_or(s.default).clamp(s.min, s.max);
                (s.key.clone(), v)
            })
            .collect()
    }

    fn save_plugin_state(&mut self) {
        if let Some(path) = self.plugin_state_path.clone() {
            if let Err(e) = write_state(&path, &self.plugin_state) {
                self.set_status(format!("Could not save the plugin settings: {e}"));
            }
        }
    }

    /// Turns plugin `p` on or off, and remembers it.
    pub(crate) fn toggle_plugin(&mut self, p: usize) {
        let Some(pl) = self.plugins.get(p) else { return };
        if let Some(e) = &pl.error {
            let msg = format!("{} cannot be enabled: {e}", pl.name);
            self.set_status(msg);
            return;
        }
        let (id, name) = (pl.id.clone(), pl.name.clone());
        if let Some(i) = self.plugin_state.enabled.iter().position(|e| *e == id) {
            self.plugin_state.enabled.remove(i);
            if self.plugin_tool.is_some_and(|(tp, _)| tp == p) {
                self.plugin_tool = None;
                self.tool = crate::tools::Tool::Pencil;
            }
            self.set_status(format!("Disabled {name}"));
        } else {
            self.plugin_state.enabled.push(id);
            self.set_status(format!("Enabled {name}"));
        }
        self.save_plugin_state();
    }

    /// The plugin's own documentation: a README.md (or README.txt) in its folder, if it has one.
    pub(crate) fn plugin_readme(&self, p: usize) -> Option<PathBuf> {
        let dir = &self.plugins.get(p)?.dir;
        ["README.md", "README.txt", "readme.md"].iter().map(|n| dir.join(n)).find(|f| f.is_file())
    }

    /// Opens plugin `p`'s README in the system's default app.
    pub(crate) fn open_plugin_readme(&mut self, p: usize) {
        match self.plugin_readme(p) {
            Some(file) => {
                if let Err(e) = crate::platform::open_with_default_app(&file) {
                    self.set_status(format!("Could not open the plugin's README: {e}"));
                }
            }
            None => self.set_status("That plugin has no README"),
        }
    }

    /// Opens the settings dialog of plugin `p`.
    pub(crate) fn open_plugin_settings(&mut self, p: usize) {
        let values = self.plugin_values(p);
        let Some(pl) = self.plugins.get(p) else { return };
        let fields = pl.settings.iter().map(|s| format_number(values[&s.key])).collect();
        self.modal = Some(crate::app::Modal::new(crate::app::ModalKind::PluginSettings(p), fields));
    }

    /// Saves the values typed into plugin `p`'s settings dialog.
    pub(crate) fn apply_plugin_settings(&mut self, p: usize, fields: &[String]) -> Result<(), String> {
        let Some(pl) = self.plugins.get(p) else { return Ok(()) };
        let mut values = BTreeMap::new();
        for (s, text) in pl.settings.iter().zip(fields) {
            match text.trim().parse::<f64>() {
                Ok(v) if v.is_finite() && (s.min..=s.max).contains(&v) => values.insert(s.key.clone(), v),
                _ => {
                    return Err(format!(
                        "{} must be a number from {} to {}",
                        s.label,
                        format_number(s.min),
                        format_number(s.max)
                    ))
                }
            };
        }
        let id = pl.id.clone();
        self.plugin_state.values.insert(id, values);
        self.save_plugin_state();
        Ok(())
    }

    /// Runs command `c` of plugin `p` as one undo step.
    pub(crate) fn run_plugin_command(&mut self, p: usize, c: usize) {
        let Some((source, perms, name)) = self.plugin_parts(p, |pl| pl.commands.get(c).cloned()) else { return };
        let values = self.plugin_values(p);
        let result = self.guarded("Plugin Command", |app| {
            run_sandboxed(app, perms, &values, |lua| match plugin_fn(lua, &source, "commands", c, "run")? {
                Some(f) => f.call::<()>(()),
                None => Err(mlua::Error::runtime("the command has no run function")),
            })
        });
        self.report_plugin(&name, result);
    }

    /// Applies effect `e` of plugin `p` to the selected pixels (or the whole cel with no selection), as one undo
    /// step: its `pixel(r, g, b, a, x, y)` function gives each pixel's new colour. Feathered edges are blended.
    pub(crate) fn run_plugin_effect(&mut self, p: usize, e: usize) {
        let Some((source, perms, name)) = self.plugin_parts(p, |pl| pl.effects.get(e).cloned()) else { return };
        let values = self.plugin_values(p);
        self.commit_floating();
        // Every pixel the effect may change, with its colour now.
        let b = self.doc.bounds();
        let area = self.selection.unwrap_or(b).intersect(&b);
        let mut pixels = Vec::new();
        for y in area.y..area.y + area.h {
            for x in area.x..area.x + area.w {
                if self.is_selected(x, y) {
                    pixels.push((x, y, self.cel().get(x, y)));
                }
            }
        }
        let result = self.guarded("Plugin Effect", |app| {
            let mut new: HashMap<(i32, i32), Rgba> = HashMap::with_capacity(pixels.len());
            let printed = run_sandboxed(app, perms, &values, |lua| {
                let f = plugin_fn(lua, &source, "effects", e, "pixel")?
                    .ok_or_else(|| mlua::Error::runtime("the effect has no pixel function"))?;
                for &(x, y, c) in &pixels {
                    type Out = (Option<i64>, Option<i64>, Option<i64>, Option<i64>);
                    let (r, g, bl, a): Out = f.call((c[0], c[1], c[2], c[3], x, y))?;
                    if let (Some(r), Some(g), Some(bl)) = (r, g, bl) {
                        new.insert((x, y), crate::scripting::colour(r, g, bl, Some(a.unwrap_or(c[3] as i64))));
                    }
                }
                Ok(())
            })?;
            app.change_selected_pixels(|x, y, old| new.get(&(x, y)).copied().unwrap_or(old))?;
            Ok(printed)
        });
        self.report_plugin(&name, result);
    }

    /// Ends the plugin tool's gesture at the last point it reached.
    pub(crate) fn plugin_release(&mut self) {
        if let Some(at) = self.plugin_gesture.as_ref().map(|g| g.last) {
            self.plugin_tool_event(Phase::Release, at);
        }
    }

    /// Chooses tool `t` of plugin `p` for the canvas.
    pub(crate) fn use_plugin_tool(&mut self, p: usize, t: usize) {
        let Some((_, _, name)) = self.plugin_parts(p, |pl| pl.tools.get(t).cloned()) else { return };
        self.plugin_tool = Some((p, t));
        self.tool = crate::tools::Tool::Plugin;
        self.set_status(format!("{name}: press and drag on the canvas"));
    }

    /// Passes a press, drag or release on the canvas to the chosen plugin tool. A press begins one undo step and
    /// the release ends it; if the plugin fails, the picture goes back to how it was before the press.
    pub(crate) fn plugin_tool_event(&mut self, phase: Phase, at: (i32, i32)) {
        let Some((p, t)) = self.plugin_tool else { return };
        let Some((source, perms, name)) = self.plugin_parts(p, |pl| pl.tools.get(t).cloned()) else {
            self.plugin_tool = None;
            return;
        };
        match phase {
            Phase::Press => {
                self.commit_floating();
                let saved = Saved::take(self);
                self.step_label = "Plugin Tool";
                self.begin_transaction();
                self.push_undo_with_palette();
                self.plugin_gesture = Some(Gesture { saved, start: at, last: at });
            }
            _ if self.plugin_gesture.is_none() => return,
            Phase::Drag if self.plugin_gesture.as_ref().is_some_and(|g| g.last == at) => return,
            _ => {}
        }
        let (start, last) = self.plugin_gesture.as_ref().map_or((at, at), |g| (g.start, g.last));
        let field = match phase {
            Phase::Press => "on_press",
            Phase::Drag => "on_drag",
            Phase::Release => "on_release",
        };
        let values = self.plugin_values(p);
        let result = run_sandboxed(self, perms, &values, |lua| match plugin_fn(lua, &source, "tools", t, field)? {
            Some(f) => f.call::<()>((at.0, at.1, last.0, last.1, start.0, start.1)),
            None => Ok(()),
        });
        self.settle();
        match result {
            Err(e) => {
                self.end_transaction();
                if let Some(g) = self.plugin_gesture.take() {
                    g.saved.put_back(self);
                }
                self.discard_undo_step();
                self.set_status(format!("{name} failed: {e}"));
            }
            Ok(out) => {
                if let Some(g) = self.plugin_gesture.as_mut() {
                    g.last = at;
                }
                if phase == Phase::Release {
                    self.end_transaction();
                    self.plugin_gesture = None;
                    if !out.is_empty() {
                        self.set_status(format!("{name}: {out}"));
                    }
                }
            }
        }
    }

    /// Plugin `p`'s source, permissions and the name of the item `pick` finds in it, if the plugin is enabled.
    fn plugin_parts(&mut self, p: usize, pick: impl Fn(&Plugin) -> Option<String>) -> Option<(String, Perms, String)> {
        if !self.plugin_enabled(p) {
            self.set_status("That plugin is not enabled: File › Extensions › Manage Plugins turns it on");
            return None;
        }
        let pl = &self.plugins[p];
        let item = pick(pl)?;
        Some((pl.source.clone(), pl.perms, item))
    }

    fn report_plugin(&mut self, name: &str, result: Result<String, String>) {
        match result {
            Ok(out) if out.is_empty() => self.set_status(format!("Ran {name}")),
            Ok(out) => self.set_status(format!("{name}: {out}")),
            Err(e) => self.set_status(format!("{name} failed: {e}")),
        }
    }
}

/// A number as typed: whole numbers without a decimal point.
fn format_number(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Cmd;
    use crate::core::{IRect, CLEAR};

    const FULL: &str = r#"
        return {
          name = "Test kit",
          version = "1.2",
          description = "Commands, an effect and a tool for the tests",
          permissions = { "pixels", "layers" },
          settings = { { key = "level", label = "Level", default = 100, min = 0, max = 255 } },
          commands = {
            { name = "Dot", run = function() sprixel.set_pixel(0, 0, sprixel.setting("level"), 0, 0) end },
            { name = "Recolour", run = function() sprixel.set_primary(1, 2, 3) end },
            { name = "Fail", run = function() sprixel.set_pixel(1, 1, 9, 9, 9) error("oops") end },
          },
          effects = { { name = "Swap", pixel = function(r, g, b, a) return b, g, r, a end } },
          tools = { { name = "Line", on_drag = function(x, y, px, py) sprixel.set_pixel(x, y, 255, 255, 255) end,
                      on_press = function(x, y) sprixel.set_pixel(x, y, 255, 255, 255) end } },
        }"#;

    fn app_with(source: &str) -> App {
        let mut app = App::new();
        let p = load_plugin("kit", Path::new("/nowhere/kit"), source.to_string());
        assert!(p.error.is_none(), "{:?}", p.error);
        app.plugins = vec![p];
        app.plugin_state.enabled = vec!["kit".into()];
        app
    }

    #[test]
    fn a_plugin_table_is_read_and_checked() {
        let p = load_plugin("kit", Path::new("/x"), FULL.into());
        assert_eq!((p.name.as_str(), p.version.as_str()), ("Test kit", "1.2"));
        assert_eq!(p.perms.names(), ["pixels", "layers"]);
        assert_eq!(p.commands, ["Dot", "Recolour", "Fail"]);
        assert_eq!((p.effects.len(), p.tools.len(), p.settings[0].default), (1, 1, 100.0));
        for (bad, why) in [
            ("return {}", "needs a name"),
            ("return { name = 'x', permissions = { 'network' } }", "no permission called network"),
            ("return { name = 'x', commands = { { name = 'c' } } }", "needs a run function"),
            (
                "return { name = 'x', effects = { { name = 'e', pixel = function() end } } }",
                "needs the pixels permission",
            ),
            ("return { name = 'x', settings = { { key = 'k', default = 9, max = 5 } } }", "outside its range"),
            ("error('broken')", "broken"),
        ] {
            let p = load_plugin("bad", Path::new("/x"), bad.into());
            assert!(p.error.as_deref().is_some_and(|e| e.contains(why)), "{why}: {:?}", p.error);
            assert!(p.commands.is_empty(), "a broken plugin adds nothing");
        }
    }

    #[test]
    fn a_command_runs_as_one_undo_step_with_its_settings() {
        let mut app = app_with(FULL);
        app.run(Cmd::PluginCommand(0, 0));
        assert_eq!(app.cel().get(0, 0), [100, 0, 0, 255], "the setting's default is used");
        app.plugin_state.values.insert("kit".into(), BTreeMap::from([("level".into(), 7.0)]));
        app.run(Cmd::PluginCommand(0, 0));
        assert_eq!(app.cel().get(0, 0), [7, 0, 0, 255]);
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(0, 0), [100, 0, 0, 255], "each run is its own step");
    }

    #[test]
    fn plugins_are_refused_what_they_did_not_ask_for_and_failures_are_put_back() {
        let mut app = app_with(FULL);
        let before = app.primary;
        app.run(Cmd::PluginCommand(0, 1));
        assert_eq!(app.primary, before, "no palette permission");
        assert!(app.status.contains("no permission to change the colours"), "{}", app.status);
        app.run(Cmd::PluginCommand(0, 2));
        assert_eq!(app.cel().get(1, 1), CLEAR, "the pixel set before the error is taken back");
        assert!(app.status.contains("oops"));
        app.plugin_state.enabled.clear();
        app.run(Cmd::PluginCommand(0, 0));
        assert_eq!(app.cel().get(0, 0), CLEAR, "a disabled plugin does nothing");
        assert!(app.status.contains("not enabled"));
    }

    #[test]
    fn an_effect_changes_each_selected_pixel() {
        let mut app = app_with(FULL);
        app.doc.cel_mut(0, 0).set(0, 0, [10, 20, 30, 255]);
        app.doc.cel_mut(0, 0).set(5, 5, [10, 20, 30, 255]);
        app.selection = Some(IRect::new(0, 0, 2, 2));
        app.run(Cmd::PluginEffect(0, 0));
        assert_eq!(app.cel().get(0, 0), [30, 20, 10, 255], "red and blue swapped");
        assert_eq!(app.cel().get(5, 5), [10, 20, 30, 255], "outside the selection is left alone");
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(0, 0), [10, 20, 30, 255]);
    }

    #[test]
    fn a_tool_gesture_is_one_undo_step() {
        let mut app = app_with(FULL);
        app.run(Cmd::PluginTool(0, 0));
        assert_eq!(app.tool, crate::tools::Tool::Plugin);
        app.plugin_tool_event(Phase::Press, (1, 1));
        app.plugin_tool_event(Phase::Drag, (2, 1));
        app.plugin_tool_event(Phase::Drag, (3, 1));
        app.plugin_tool_event(Phase::Release, (3, 1));
        assert!((1..=3).all(|x| app.cel().get(x, 1) == [255, 255, 255, 255]));
        app.run(Cmd::Undo);
        assert!((1..=3).all(|x| app.cel().get(x, 1) == CLEAR), "the whole drag is undone at once");
    }

    #[test]
    fn a_failing_tool_puts_the_picture_back() {
        let mut app = app_with(&FULL.replace(
            "on_drag = function(x, y, px, py) sprixel.set_pixel(x, y, 255, 255, 255) end",
            "on_drag = function() error('drag broke') end",
        ));
        app.run(Cmd::PluginTool(0, 0));
        app.plugin_tool_event(Phase::Press, (1, 1));
        app.plugin_tool_event(Phase::Drag, (2, 1));
        assert_eq!(app.cel().get(1, 1), CLEAR, "the press's pixel is taken back too");
        assert!(app.status.contains("drag broke"));
        assert!(!app.can_undo());
        app.plugin_tool_event(Phase::Release, (2, 1));
        assert!(!app.can_undo(), "the release after a failure does nothing");
    }

    #[test]
    fn settings_are_checked_and_the_state_is_saved() {
        let dir = std::env::temp_dir().join(format!("sprixel-plugin-state-{}", std::process::id()));
        let path = dir.join("plugins.json");
        let mut app = app_with(FULL);
        app.plugin_state_path = Some(path.clone());
        assert!(app.apply_plugin_settings(0, &["300".into()]).is_err(), "over the maximum");
        app.apply_plugin_settings(0, &["42".into()]).unwrap();
        app.run(Cmd::PluginToggle(0));
        let state = read_state(&path);
        assert!(state.enabled.is_empty(), "disabled and saved");
        assert_eq!(state.values["kit"]["level"], 42.0);
        app.run(Cmd::PluginToggle(0));
        assert_eq!(read_state(&path).enabled, ["kit"]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_plugin_readme_is_found_in_its_folder() {
        let dir = std::env::temp_dir().join(format!("sprixel-plugin-readme-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        app.plugins = vec![load_plugin("kit", &dir, FULL.into())];
        assert_eq!(app.plugin_readme(0), None);
        std::fs::write(dir.join("README.md"), "How to use it").unwrap();
        assert_eq!(app.plugin_readme(0), Some(dir.join("README.md")));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn plugins_are_found_in_their_folders() {
        let dir = std::env::temp_dir().join(format!("sprixel-plugins-{}", std::process::id()));
        for (folder, source) in [("good", FULL), ("broken", "return 5"), ("empty", "")] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            if !source.is_empty() {
                std::fs::write(dir.join(folder).join("plugin.lua"), source).unwrap();
            }
        }
        let found = discover(&dir);
        let names: Vec<&str> = found.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["broken", "Test kit"], "a folder without plugin.lua is not a plugin");
        assert!(found[0].error.is_some());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_readme_plugin_example_loads_and_runs() {
        let readme = include_str!("../README.md");
        let marker = "```lua\n-- plugin.lua\n";
        let start = readme.find(marker).expect("the README has a plugin example") + "```lua\n".len();
        let example = &readme[start..start + readme[start..].find("```").unwrap()];
        let mut app = app_with(example);
        app.doc.cel_mut(0, 0).set(0, 0, [200, 100, 50, 255]);
        app.run(Cmd::PluginEffect(0, 0));
        assert_eq!(app.cel().get(0, 0), [55, 155, 205, 255], "the example's effect inverts colours");
        app.run(Cmd::PluginCommand(0, 0));
        assert!(app.status.starts_with("Checkerboard"), "{}", app.status);
    }
}
