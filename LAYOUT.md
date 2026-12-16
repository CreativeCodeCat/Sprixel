# Sprixel source layout

This is the target module layout for `src/`. Each module owns one area. New code goes in the module that owns it, and a planned module is created the first time code for it is written.

```text
src/
├── main.rs        entry point: arguments, startup, main loop
├── platform.rs    window, input events, timing, clipboard, file dialogs
├── cursor.rs      cursor styles and the Wayland hotspot correction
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

| Target | Status | Code today |
|---|---|---|
| `main.rs` | exists | `src/main.rs` |
| `platform.rs` | planned | window and input in `main.rs`, dialogs in `app.rs` |
| `cursor.rs` | exists | `src/cursor.rs` |
| `app.rs` | exists | `src/app.rs` (also holds tools, history, selection, playback) |
| `core.rs` | planned | `Rgba`/`IRect` in `doc.rs`, `Rect` in `gfx.rs`, `hex` in `app.rs` |
| `doc.rs` | exists | `src/doc.rs` |
| `layers.rs` | planned | layer methods on `Sprite` in `doc.rs`, commands in `app.rs` |
| `animation.rs` | planned | frame methods in `doc.rs`, playback in `app.rs` |
| `timeline.rs` | planned | — |
| `selection.rs` | planned | selection, `Floating` and clipboard in `app.rs` |
| `history.rs` | planned | snapshots in `app.rs` |
| `tools.rs` | planned | `canvas_press`/`canvas_drag` in `app.rs`, shapes and fills in `doc.rs` |
| `brushes.rs` | planned | `brush_offsets` in `doc.rs`, mirroring and pixel-perfect in `app.rs` |
| `palette.rs` | planned | `src/color.rs` |
| `effects.rs` | planned | — |
| `tilemap.rs` | planned | — |
| `formats.rs` | planned | `src/io.rs` |
| `settings.rs` | exists | `src/settings.rs` |
| `scripting.rs` | planned | — |
| `plugins.rs` | planned | — |
| `renderer.rs` | planned | `src/gfx.rs` |
| `canvas.rs` | planned | `canvas_view`/`draw_sprite` in `ui.rs`, zoom and pan in `app.rs` |
| `icons.rs` | exists | `src/icons.rs` |
| `ui.rs` | exists | `src/ui.rs` |

## Boundaries

- `core.rs` depends on nothing else in the crate. `doc.rs` depends only on `core.rs`.
- The document modules (`doc`, `layers`, `animation`, `timeline`, `selection`, `history`, `palette`, `effects`, `tilemap`, `formats`) never draw or read input, so they can be unit-tested without a window.
- `ui.rs` and `canvas.rs` draw state and turn input into commands; editing goes through `app.rs`.
- `platform.rs` is the only module that talks to the windowing library (`minifb` today), so it can be swapped for another backend later.
- When a module grows past about 1,500 lines it may become a folder with the same name (for example `ui.rs` plus `ui/panels.rs`). Its job stays the same.

## Outside `src/`

| Path | Contents |
|---|---|
| `data/` | desktop entry, MIME type, app icons |
| `packaging/` | distribution packages (`arch/PKGBUILD`) |
| `.github/workflows/` | CI |
| `CLAUDE.md` | rules for AI agents working on this repository |
