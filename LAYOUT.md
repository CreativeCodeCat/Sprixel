# Sprixel source layout

This is the module layout for `src/`. Each module owns one area. New code goes in the module that owns it. A planned module is created the first time code for it is written.

```text
src/
├── main.rs        entry point: arguments, `--convert`, `--screenshot`, startup, main loop
├── platform.rs    window, input events and key names, timing, clipboard, file dialogs
├── cursor.rs      cursor styles the UI asks for
├── app.rs         editor state, commands and their dispatch, dialogs and popups, shortcuts
├── core.rs        shared types: Rgba, IRect, Rect, geometry, colour maths
├── doc.rs         sprite document: size, layers × frames of cels, compositing
├── layers.rs      layer operations: add, remove, reorder, merge, opacity, blend modes
├── animation.rs   frames, durations, playback, Quick preview, onion skin, tags
├── timeline.rs    cel grid across layers and frames: linked cels, ranges
├── selection.rs   selections, floating pixels, clipboard
├── history.rs     undo and redo, as a tree of states with named steps
├── tools.rs       tool behaviour: pencil, eraser, fill, shapes, picker, move, text
├── brushes.rs     brush shapes and sizes, pixel-perfect strokes, mirroring
├── palette.rs     palettes, colour conversion, palette files
├── adjust.rs      per-pixel colour adjustments: brightness, hue, gamma, posterize, colour balance
├── effects.rs     neighbourhood filters, layer effects and the effect pipeline
├── align.rs       aligning a layer to the layer below it
├── handles.rs     the handles of free transform and perspective
├── tilemap.rs     tilesets, tilemap layers, tiled mode
├── sheet.rs       sprite sheet layout, trimming, extrusion, JSON metadata
├── icc.rs         colour profiles of imported images
├── fonts.rs       fonts for the text tool: installed outline fonts, BDF bitmap fonts, imports
├── formats.rs     file formats: .sprixel, PNG, BMP, TGA, JPEG, PCX, GIF, Aseprite, sequences, batch conversion
├── settings.rs    preferences, recent files, recovery files, theme files
├── scripting.rs   Lua script engine, its sandbox and the `sprixel` API
├── plugins.rs     plugin folders, their permissions, settings and commands, effects and tools
├── update.rs      checks sprixel.org for a newer release; the only module that uses the network
├── renderer.rs    draw list and software framebuffer: shapes, text, icon atlas, UI scale
├── canvas.rs      sprite viewport: zoom, pan, screen↔sprite mapping, overlays
├── icons.rs       vector UI icons
├── wayland_dnd.rs files dropped on the window under Wayland, which winit does not report
└── ui.rs          widgets, panels, menus, dialogs and layout
```

## Where things live today

| Module | Status | Notes |
|---|---|---|
| `main.rs` | exists | startup, the main loop, `--convert` (see `formats.rs`), `--screenshot` |
| `platform.rs` | exists | `winit` windows and input, `platform/gpu.rs` for wgpu presentation and the GPU replay of the draw list, `softbuffer` fallback, `rfd` file dialogs; key names and `Chord`, the shortcut type |
| `cursor.rs` | exists | |
| `app.rs` | exists | `App`, `Cmd`, the rebindable shortcut table, dialogs and popups, document open, save and export |
| `core.rs` | exists | `Rgba`, `CLEAR`, `IRect`, `Rect`, `over`, `mix`, `rgba_to_u32` |
| `doc.rs` | exists | `Image`, `Sprite`, and the `Layer` and `Frame` types it contains |
| `layers.rs` | exists | layer operations on `Sprite`; layer commands are dispatched in `app.rs` |
| `animation.rs` | exists | frame durations, reordering, animation sections and their loop setting, playback, Quick preview; onion skin is drawn in `canvas.rs` |
| `timeline.rs` | exists | cel operations: link, unlink, copy, paste, duplicate, move, delete; cel opacity and position |
| `selection.rs` | exists | selection shapes, floating pixels, colour changes over a selection |
| `history.rs` | exists | undo tree, step names, jumping to any state |
| `tools.rs` | exists | tool behaviour, including the text tool and the plugin tool |
| `brushes.rs` | exists | brush presets and tips |
| `palette.rs` | exists | palette files and presets; palette import and export commands are in `app.rs` because they open dialogs |
| `adjust.rs` | exists | single-pixel colour adjustments, used by Edit › Colours |
| `effects.rs` | exists | neighbourhood filters (sharpen, blur, pixelate, outline, glow, dither, custom kernel), layer effects, the pipeline |
| `align.rs` | exists | |
| `handles.rs` | exists | |
| `tilemap.rs` | exists | |
| `sheet.rs` | exists | used by `formats.rs` for sprite sheets, in the editor and in `--convert` |
| `icc.rs` | exists | |
| `formats.rs` | exists | reading and writing every format, and `write_converted`, which `--convert` uses |
| `fonts.rs` | exists | installed outline fonts, BDF bitmap fonts and imported fonts; none are bundled |
| `settings.rs` | exists | `settings.lua`, the history file, recovery files, themes |
| `scripting.rs` | exists | the sandbox, the `sprixel` API and its permissions, the scripts folder |
| `plugins.rs` | exists | `plugin.lua` tables, permissions, `plugins.json`, running plugin commands, effects and tools |
| `update.rs` | exists | fetching `versions.json` from sprixel.org, comparing versions, the background check |
| `renderer.rs` | exists | |
| `canvas.rs` | exists | |
| `icons.rs` | exists | |
| `wayland_dnd.rs` | exists | compiled on Unix systems other than macOS, where winit does not report dropped files |
| `ui.rs` | exists | |

Editor behaviour that belongs to a module but needs the whole editor state is written as an `impl App` block in that module. For example, `canvas_press` is in `tools.rs` and `push_undo` is in `history.rs`.

## Boundaries

- `core.rs` depends on nothing else in the crate. `doc.rs` depends only on `core.rs`.
- The document modules (`doc`, `layers`, `animation`, `timeline`, `selection`, `history`, `palette`, `adjust`, `effects`, `tilemap`, `formats`, `sheet`) never draw or read input, so they can be unit-tested without a window.
- `ui.rs` and `canvas.rs` draw state and turn input into commands. Editing goes through `app.rs`.
- `update.rs` is the only module that opens network connections.
- `platform.rs` is the only module that talks to the windowing libraries (`winit` and `softbuffer` today), so it can be swapped for another backend later.
- When a module grows past about 1,500 lines it may become a folder with the same name (for example `ui.rs` plus `ui/panels.rs`), and its job stays the same. `app.rs`, `ui.rs`, `tools.rs`, `formats.rs`, `selection.rs`, `history.rs` and `doc.rs` are already past that. Splitting them is a separate change, not part of the feature that grew them.

## Outside `src/`

| Path | Contents |
|---|---|
| `data/` | desktop entry, MIME type, app icons, and the palettes that ship with the app |
| `website/` | the project's web pages |
| `.github/workflows/` | CI, changelog and the website pages |
| `CLAUDE.md` | rules for AI agents working on this repository |
