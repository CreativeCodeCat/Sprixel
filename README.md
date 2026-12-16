# Sprixel

Sprixel is a pixel-art and animation editor written in Rust. It draws its own interface into a software framebuffer instead of using a widget toolkit.

![Sprixel](Logo.png)

## Features

- **Tools:** rectangle select, pencil, eraser, fill, eyedropper, rectangle, ellipse, move and hand.
- **Colours:** primary and secondary colours. The left mouse button paints with the primary colour and the right button with the secondary.
- **Palette:** an editable palette that you can add to, edit by hex value, remove from and reset. It is saved with the project.
- **Layers:** add, duplicate, delete, rename, reorder, merge down and show or hide layers. Each layer has a thumbnail.
- **Frames:** add, duplicate and delete frames, and set a duration for each one. Thumbnails show every frame.
- **Playback:** play, pause and loop an animation, with optional onion skinning.
- **Editing:** undo and redo. Cut, copy and paste work with a floating selection that you can drag or nudge with the arrow keys.
- **Sprite:** flip, rotate 90° and change the canvas size.
- **View:** zoom from 0.25× to 64× (mouse wheel zooms at the pointer), fit to window, and pan.
  - Pixel grid with a stronger line every 8 pixels.
  - Transparency checkerboard can be turned off.
- **Files:** native `.sprixel` projects and PNG import. Exports are PNG (current frame), a horizontal sprite sheet and an animated GIF with a scale factor.
- **Interface:** menus, toolbar, tooltips, context menus on layers and frames, and a prompt before discarding unsaved changes.

## Requirements

- Rust 1.88 or later (install via https://rustup.rs)
- A desktop environment supported by `minifb`
- On Linux: fontconfig (`fc-match`) to find a UI font, and an XDG desktop portal or `zenity` for the Open and Save dialogs.

The UI uses your desktop's sans-serif font. To use a different font, set `SPRIXEL_FONT=/path/to/font.ttf`. If no font can be loaded, Sprixel uses a small built-in bitmap font.

## Run

```bash
cargo run --release              # empty 64 × 64 sprite
cargo run --release -- art.png   # open a .sprixel project or import a PNG
```

## Controls

Press `F1` inside Sprixel for the full list.

| Action | Shortcut |
|---|---|
| New / Open / Save / Save As | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| Export PNG | `Ctrl+Shift+E` |
| Undo / Redo | `Ctrl+Z` / `Ctrl+Y` (or `Ctrl+Shift+Z`) |
| Cut / Copy / Paste / Delete | `Ctrl+X` / `Ctrl+C` / `Ctrl+V` / `Del` |
| Select all / Deselect | `Ctrl+A` / `Ctrl+D` (or `Esc`) |
| Nudge selection, drop floating pixels | Arrow keys, `Enter` |
| Select, Pencil, Eraser, Fill, Eyedropper | `M`, `B`, `E`, `G`, `I` |
| Rectangle, Ellipse, Move, Hand | `U`, `O`, `V`, `H` |
| Swap primary/secondary colour | `X` |
| Pick a colour while drawing | `Alt`+click |
| Straight line from the last point | `Shift`+click |
| Square / circle | `Shift`+drag |
| Pan | `Space`+drag, middle drag, or the Hand tool |
| Zoom in / out, fit, actual size | `+` / `-` or mouse wheel, `Ctrl+0`, `Ctrl+1` |
| Grid, onion skin | `Ctrl+G`, `F3` |
| New / duplicate / merge down / rename layer | `Ctrl+Shift+N` / `Ctrl+J` / `Ctrl+E` / `F2` |
| Move layer up / down | `Ctrl+]` / `Ctrl+[` |
| New / duplicate / delete frame | `Alt+N` / `Alt+D` / `Alt+Del` |
| Previous / next, first / last frame | `,` / `.`, `Home` / `End` |
| Play / pause | `Enter` |
| Quit | `Ctrl+Q` |

### Mouse shortcuts

- **Layers:** double-click a layer to rename it, or right-click it for the layer menu.
- **Frames:** double-click a frame to set its duration, or right-click it for the frame menu.
- **Palette:** click a swatch to make it the primary colour and right-click to make it the secondary. Double-click a swatch to edit it.
- **Colour chips:** click the primary chip below the tools to edit it, or click the secondary chip to swap the two colours.

Closing the window with its title-bar button quits straight away, without the unsaved-changes prompt. Use `Ctrl+Q` or File › Quit to be asked first.

## File format

A `.sprixel` file has three parts:

1. The magic `SPRX`.
2. A little-endian `u32` version (currently 1).
3. A zlib stream holding the sprite size, the layers (name and visibility), the frames, and the palette. Each frame has its duration, then one raw RGBA cel per layer, bottom layer first.

[src/io.rs](src/io.rs) has the exact layout.

## Architecture

| Module | Responsibility |
|---|---|
| [main.rs](src/main.rs) | Window, input gathering, main loop. |
| [app.rs](src/app.rs) | Editor state: commands, tools, undo history (whole-document snapshots), selection, clipboard, playback, keyboard shortcuts, dialog logic. |
| [doc.rs](src/doc.rs) | Sprite model (layers × frames of RGBA cels), compositing, transforms, line, rectangle, ellipse and flood fill. |
| [ui.rs](src/ui.rs) | Immediate-mode layout, drawing and mouse handling for every panel, menu, popup and dialog. |
| [gfx.rs](src/gfx.rs) | Software renderer: clipping, rounded panels, blending, font rendering (`fontdue`), icon blitting. |
| [icons.rs](src/icons.rs) | Icons as small vector drawings, rasterised with anti-aliasing at any size. |
| [io.rs](src/io.rs) | `.sprixel` load/save, PNG import/export, sprite sheet and GIF export. |

`cargo test` runs the unit tests for the document operations, tools, history and file round-trips.

To render the UI to an image without opening a window (useful for screenshots), run `sprixel --screenshot out.png [file]`.

## Scope and compatibility

This is an independent implementation inspired by common pixel-art editor workflows. It does not contain Aseprite source code and does not read or write Aseprite `.ase` / `.aseprite` files.

## License

GPL-3.0. See [LICENSE](LICENSE).
