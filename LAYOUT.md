# Sprixel source layout

This is the target module layout for `src/`. Each module owns one area. New code goes in the module that owns it, and a planned module is created the first time code for it is written.

```text
src/
├── main.rs        entry point: arguments, startup, main loop
├── platform.rs    window, input events, timing, clipboard, file dialogs
├── cursor.rs      cursor styles the UI asks for
├── app.rs         editor state, commands and their dispatch
├── core.rs        shared types: Rgba, IRect, Rect, geometry, colour maths
├── doc.rs         sprite document: size, layers × frames of cels, compositing
├── layers.rs      layer operations: add, remove, reorder, merge, opacity, blend modes
├── animation.rs   frames, durations, playback, onion skin, tags
├── timeline.rs    cel grid across layers and frames: linked cels, ranges
├── selection.rs   selections, floating pixels, clipboard
├── history.rs     undo and redo
├── tools.rs       tool behaviour: pencil, eraser, fill, shapes, picker, move
├── brushes.rs     brush shapes and sizes, pixel-perfect strokes, mirroring
├── palette.rs     palettes, colour conversion, palette files
├── effects.rs     filters and adjustments: outline, replace colour, hue shift
├── tilemap.rs     tilesets, tilemap layers, tiled mode
├── fonts.rs       fonts for the text tool: outline fonts found on the system (drawn with fontdue), BDF bitmap fonts, imports
├── formats.rs     file formats: .sprixel, PNG, GIF, sprite sheets
├── settings.rs    preferences, recent files, recovery files
├── scripting.rs   script engine and the API it exposes
├── plugins.rs     loading and managing extensions
├── renderer.rs    framebuffer drawing: shapes, text, images, UI scale
├── canvas.rs      sprite viewport: zoom, pan, screen↔sprite mapping, overlays
├── icons.rs       vector UI icons
└── ui.rs          widgets, panels, menus, dialogs and layout
```

## Where things live today

| Module | Status | Notes |
|---|---|---|
| `main.rs` | exists | startup, main loop, `--screenshot` |
| `platform.rs` | exists | `winit` windows and input, `softbuffer` presentation, `rfd` file dialogs |
| `cursor.rs` | exists | |
| `app.rs` | exists | `App`, `Cmd`, dialogs and popups, document open/save/export, key bindings |
| `core.rs` | exists | `Rgba`, `CLEAR`, `IRect`, `Rect`, `over`, `mix`, `rgba_to_u32` |
| `doc.rs` | exists | `Image`, `Sprite`, and the `Layer` and `Frame` types it contains |
| `layers.rs` | exists | layer operations on `Sprite`; layer commands are dispatched in `app.rs` |
| `animation.rs` | exists | frame durations, frame reordering, animation sections and their loop setting, playback; onion skin is drawn in `canvas.rs` |
| `timeline.rs` | exists | cel operations: link, unlink, copy, paste, duplicate, move, delete; cel opacity and position |
| `selection.rs` | exists | |
| `history.rs` | exists | |
| `tools.rs` | exists | |
| `brushes.rs` | exists | |
| `palette.rs` | exists | palette import/export commands are in `app.rs` because they open dialogs |
| `effects.rs` | exists | pixel-neighbourhood filters: sharpen, blur, pixelate |
| `tilemap.rs` | planned | |
| `formats.rs` | exists | |
| `fonts.rs` | exists | fonts for the text tool: installed outline fonts, BDF bitmap fonts and imported fonts; none are bundled |
| `settings.rs` | exists | |
| `scripting.rs` | exists | the Lua script engine and the `sprixel` API; the scripts folder and File › Scripts |
| `plugins.rs` | exists | plugin folders and `plugin.lua` tables, permissions, settings and `plugins.json`, running plugin commands, effects and tools |
| `renderer.rs` | exists | |
| `canvas.rs` | exists | |
| `icons.rs` | exists | |
| `ui.rs` | exists | |

Editor behaviour that belongs to a module but needs the whole editor state is written as an `impl App` block in that module (for example `canvas_press` in `tools.rs`, `push_undo` in `history.rs`).

## Boundaries

- `core.rs` depends on nothing else in the crate. `doc.rs` depends only on `core.rs`.
- The document modules (`doc`, `layers`, `animation`, `timeline`, `selection`, `history`, `palette`, `effects`, `tilemap`, `formats`) never draw or read input, so they can be unit-tested without a window.
- `ui.rs` and `canvas.rs` draw state and turn input into commands; editing goes through `app.rs`.
- `platform.rs` is the only module that talks to the windowing libraries (`winit` and `softbuffer` today), so it can be swapped for another backend later.
- When a module grows past about 1,500 lines it may become a folder with the same name (for example `ui.rs` plus `ui/panels.rs`). Its job stays the same.

## Outside `src/`

| Path | Contents |
|---|---|
| `data/` | desktop entry, MIME type, app icons |
| `packaging/` | distribution packages (`arch/PKGBUILD`) |
| `.github/workflows/` | CI |
| `CLAUDE.md` | rules for AI agents working on this repository |
