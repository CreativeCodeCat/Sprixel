# Sprixel

Sprixel is a pixel-art and animation editor written in Rust. It records each frame as a list of drawing steps, replays it on the GPU with wgpu when a hardware GPU is available, and otherwise draws it into a software framebuffer shown with softbuffer.

Website: [sprixel.org](https://sprixel.org/)

![Sprixel](Logo.png)

## Features

### Drawing

- **Tools:** rectangle, ellipse, lasso, polygon lasso and magic wand selection; pencil, brush, eraser, fill, eyedropper, line, rectangle, ellipse, filled rectangle and filled ellipse, freehand, polygon, spray, airbrush, gradient, outline, zoom, blur, jumble, curve, Bezier, text, move, hand, smudge, shading, colour replace and dither. Tools that share a toolbar button show the one last used, and the button's side menu lists the rest.
- **Tool options:** the strip under the toolbar shows settings for the active tool.
  - Brush size from 1 to 8 pixels. Sizes 1 and 2 are square; larger sizes are round.
  - Pixel-perfect pencil, which removes doubled corners from 1 px strokes.
  - Filled rectangles and ellipses.
  - Contiguous or global fill.
  - Mirror drawing across the vertical and/or horizontal centre line.
- **Brushes:** the Brush tool has Size, Hardness, Opacity, Spacing, Angle and Rotation options. Its Presets menu saves and applies presets, can use a PNG as the tip, and imports or exports preset files (`.json`).
- **Dither:** paints the brush area with a 4 × 4 Bayer pattern of the primary and secondary colours; Density sets the share of the primary colour. Pattern… uses a PNG's grey levels as the pattern instead.
- **Colours:** primary and secondary colours. The left mouse button paints with the primary colour and the right button with the secondary.
- **Colour picker:** a square, a hue bar, an alpha bar, and sliders with their values for red, green, blue, hue, saturation, value and alpha, and a hex field. The square is saturation and value (HSV) by default. The HSV button under the swatches cycles it through saturation and lightness (HSL) and a colour wheel, where the angle is the hue and the distance from the centre is the saturation; the wheel keeps the picker's value, so change the value in HSV to darken it. It shows the new colour next to the original.
- **Palette:** add, edit, remove, reset and sort colours (by hue or by lightness), and drag a swatch to move it. Every change to the palette can be undone, one step at a time, along with the pixels. Dropping a swatch on the canvas instead recolours every pixel of the colour it lands on (in the current cel, and inside the selection if there is one) as one undo step; a clear pixel is left alone. Palette ▾ › Swatch › Copy Colour takes the selected colour, and Paste Colour adds it as a new swatch after the selected one (or selects it if the palette already has it). Palette ▾ › Import & Export › Palette from Sprite… asks for a number from 2 to 256 and makes the palette that many colours taken from the sprite by median cut, leaving the pixels as they are. Palette ▾ › Swatch › Replace Swatch with Primary changes the selected swatch to the primary colour and recolours every pixel of the old colour across the sprite, as one undo step. Docked in the row under the canvas, the swatches are smaller and pack in more columns. Palettes can be imported from GIMP (`.gpl`), Lospec (`.hex`) or the colours of a PNG, and exported as `.gpl` or `.hex`. Palette presets replace the palette: the presets button beside the ▾ button opens a list, in alphabetical order, showing each preset's name and colours. The palette is saved with the project; opening a PNG or Aseprite file gives a palette of only the colours its layers use. Each swatch can be semi-transparent: its alpha is kept in the sprite file and in `.hex` and `.gpl` palette files (a `.gpl` file keeps it in the hex column after each colour, which other programs ignore).
- **Colour management:** the ▾ menu's Add Colours submenu has Complementary, Analogous and Triadic colours, which add colours that go with the primary colour, keeping its saturation and brightness, and Colour Ramp…, which adds a set of steps (2–32) from the primary colour to the secondary colour. Palette ▾ › Arrange › Resize Palette… sets the number of swatches (1–256): shrinking drops the last ones and growing adds opaque black, and the pixels are not changed. Palette ▾ › Import & Export › Save as Preset… saves the current palette as a new named preset (a .gpl file in your palette folder, listed with the presets); it refuses a name that is already taken, so no file is overwritten. Right-clicking a palette you saved in the presets list offers Rename… and Delete… (Delete asks first); built-in palettes cannot be renamed or deleted. Palette ▾ › Arrange ▸ New Section Here… groups the swatches into named sections, which the sprite file keeps: it starts one at the selected swatch, and a section with a name shows it as a heading in the palette. Rename Section…, Remove Section (its swatches join the section before it) and Clear Sections change them, and Sort is refused while there are sections. Replacing the palette from a file, a preset, the sprite or the defaults removes its sections. Palette ▾ › Animation ▸ Add Cycle… makes a colour cycle: the colours of a run of swatches move along by one, wrapping round, every so many milliseconds, and the Preview panel shows it playing (Play Cycles in Preview turns it off). Animated GIF and sprite-sheet exports include the cycles too, each frame showing them as they stand when it starts. The pixels themselves don't change, so a pixel cycles when its colour matches a swatch in the cycle exactly. Cycles are saved with the sprite, follow their swatches when the palette changes, and can't overlap; Sort is refused while there are any. Palette ▾ › Animation ▸ Recolour Swatch on This Frame… gives the selected swatch another colour on the current frame only (palette animation): the Preview panel shows that swatch's pixels in the frame's colour, while the canvas keeps the real colours, and the swatch shows the frame colour in its corner. Animated GIF and sprite-sheet exports include each frame's recolours. A recolour follows its swatch when the palette changes, is saved with the frame, and goes away when set back to the swatch's own colour or with Clear This Frame's Recolours. Palette ▾ › History lists the palettes this session replaced (from a preset, an import, a reset, or the sprite), newest first, so one can be brought back; the restore can be undone. The list is kept for the session only. Palette ▾ › Lock Palette stops every change to the palette (adding, editing, moving, sorting, importing and so on) until it is unlocked; painting still works. The lock lasts for the session only, and Undo and Redo that would change the palette are refused too. A row above the palette swatches shows the colours you painted with most recently. Edit › Colours › Invert Colours, Desaturate, Brightness…, Contrast…, Hue…, Saturation…, Gamma… and Posterize… change colours (see [Editing](#selections-and-editing)).

### Layers and frames

- **Layers:** add, duplicate, delete, rename, merge down, show or hide, lock, and set opacity. Layer › Copy Layer copies the current layer, or a folder with everything in it, and Layer › Paste Layer puts it above the current layer, in the same sprite or another tab; in a sprite of another size each cel keeps its top-left corner, and frames the copy didn't have are left empty. Layer › Import & Export › Import as Reference… adds a PNG as a reference layer, centred and shrunk to fit the same way. Layer › Import & Export › Import Layers… adds a PNG as a new layer (the image centred in the current frame, and shrunk to fit, keeping its shape, if it is bigger than the sprite) or every layer of a `.sprixel` or Aseprite file, fitted the same way, and Export Layer as PNG… saves the current layer's pixels in the current frame. Dropping a PNG, `.sprixel` or Aseprite file on the Layers panel imports its layers too; dropped anywhere else in the window, it opens in a tab. (Under Wayland, where the window library doesn't report dropped files, Sprixel takes the drop from the compositor itself.) Layer › Blend Mode sets how a layer's colours mix with the layers under it: Normal, Multiply, Screen, Overlay, Darken, Lighten, Colour Dodge, Colour Burn, Hard Light, Soft Light, Difference, Exclusion, Addition, Subtract or Divide. The canvas, thumbnails and exports all use it, and Merge Down bakes it in; a folder has none of its own. A layer with a blend mode other than Normal shows the mode on its row. Layer › Reference Layer turns a layer into a guide: it shows on the canvas and the eyedropper can pick from it, but it can't be painted on or merged, and exports, thumbnails, the onion skin and Flatten Image leave it out. Its row is marked REF. Layer › Background Layer makes the current layer the background: it moves to the bottom, its clear pixels are filled with the secondary colour, and it stays opaque, Normal and at the bottom (nothing can go under it). Erasing, cutting or moving a selection on it leaves the secondary colour instead of clear pixels. A copy of it is an ordinary layer, and its row is marked BG. Layer › Import & Export › Import Tileset… cuts a PNG sheet into tiles of a width and height you choose, and adds each distinct tile to the sprite's tileset, which must use the same tile size. In the Tiles panel, Flip H, Flip V and Rotate turn the chosen tile before it is placed; a cell keeps the turn it was placed with, and an edit to it is carried back into the tile unturned. Rotate needs square tiles. Layer › Import & Export › Export Tilemap… writes the tileset as a PNG atlas, with its tiles in rows, and a JSON file beside it with each tilemap layer's cells in every frame: the tile, its flips and turn, and each frame's duration. Right-click a tile in the Tiles panel to name it and mark it solid (for collision in a game); names and solid flags are saved with the sprite and written to the export. On a tilemap layer, the pixel selection selects the cells it touches; Layer › Flip Tilemap Cells Horizontally or Vertically, and Turn Tilemap Cells, move that block of cells and turn each picture with it, in the current frame. Turning needs a square block of square tiles. In the Tiles panel, Fill places the chosen tile in every cell of the current frame's tilemap. Layer › Convert to Tilemap… cuts a layer into tiles of a size you choose (1–256 pixels), keeping identical tiles once in the sprite's tileset; its row is marked TILES. Painting on one copy of a tile then changes every copy, in every frame, and painting on an empty cell makes a new tile. The Tile tool places whole tiles from the tileset; on a layer that isn't a tilemap it copies a tile's pixels into the cell instead, and the copy doesn't follow the tile when it is edited. A change that reaches a tilemap's other frames at once, such as flipping or resizing the whole sprite, makes it an ordinary layer again, keeping its pixels; Layer › Convert to Pixels does that by hand, and Layer › Layer Type › Remove Unused Tiles drops the tiles no cell uses, renumbering the rest. Layer › Layer Properties… (also on the layer right-click menu) edits a layer's name and opacity together as one undo step, and shows its blend mode, the folder it sits in, whether it is hidden or locked, and how many frames have pixels on it. Layer › Flatten Image turns every layer into one, keeping what the visible layers show in each frame; hidden layers and folders are dropped, and it undoes in one step. Reorder layers by dragging them or with the arrow buttons. Ctrl-click a layer in the Layers panel to add it to the selection, or take it out again; Delete Layer then removes every picked layer at once, except folders, which are deleted one at a time. Each layer has a thumbnail. Layer › New Folder adds a folder: drag layers onto it to put them inside, and nest folders as deep as you like. Deleting a folder (Delete Layer, the − button, or Delete) asks first, since it takes the layers inside it; Undo brings them back. Layer › New Layer Outside Folder adds a layer at the root, above the outermost folder the current layer is in. When a folder is selected, the Layers panel's + button opens a small menu: New Layer Inside Folder, or New Layer Outside Folder. Drop a layer on the top or bottom edge of a folder's row to put it above or below the folder, outside it; drop it on the middle of the row to put it inside. Drop it on the bottom of the list, below the last row, to put it at the bottom of the stack, outside every folder. A folder's eye, padlock and opacity apply to everything inside it, and the + / − button on its row collapses or expands it. A folder has no pixels of its own, and its eye in the Advanced timeline hides the whole folder, not one frame of it. A locked layer can't be painted on, and its padlock is in the Layers list and the Frames timeline. Layer › Align Layer lines the current layer up with the layer below it by its left, centre, right, top, middle or bottom edge; the move is refused if it would push pixels off the canvas. Layer › Effects adds the filters from Edit › Filters to the current layer without changing its pixels: the canvas, exports and sprite sheets show them, Merge Down bakes them in, and Apply Layer Effects to Pixels bakes them into every frame as one undo step. Effects are saved with the file. A folder or tilemap layer can't have effects.
- **Frames:**
  - Add, duplicate, delete and reorder frames by dragging, and set a duration for each one, or the frame rate of the selected frames with Frame › Frame Rate…. Thumbnails show every frame. Frame › Reverse Frames flips the order of the selected frames, within one animation; each frame keeps its own duration and picture. Frame › Copy Frame copies the current frame, every layer's cel included, and Frame › Paste Frame adds it as a new frame after the current one, unlinked, in the same sprite or another tab; a sprite with a different layer count or size refuses it.
  - A sprite can hold several animations, each a run of frames. Basic (the default) shows the current animation's frames as one strip.
  - Frame tags name runs of frames, such as an idle or a walk cycle. Frame › Add Tag from Selection makes one from the selected frames. Tags may overlap: they are drawn as bars in rows above the frames. Click a tag to select its frames and make it the one playback plays, double-click it to change its name and first and last frame, or right-click for its menu (Play Tag, Select Tag Frames, Direction, Colour, Tag Properties…, Delete Tag). Colour picks one of eight colours for the tag's bar, or the default. Direction sets how a tag plays: Forward, Reverse, or Ping-pong (forwards, then backwards again); a looping ping-pong keeps going, and without Loop it makes one pass and stops. Play and the Preview then play only that tag's frames, looping if Loop is on; selecting frames by hand goes back to the animation. Tags follow their frames when frames are added or removed.
  - **Advanced** is a timeline with the layers as rows and the frames as columns. Click the eye in the Frames header to switch to it. Each cell has an eye: open where its layer shows in that frame, crossed out where it is hidden there. `+` adds a frame, a frame number or cell selects it, and a layer's name selects the layer. Clicking a cell's eye hides or shows that layer in that frame only; the Layers panel's eye still hides a layer everywhere. A folder's row has one eye, for the whole folder. Each open eye is red where its layer's cel is empty in that frame, and green where it has pixels. Right-click a frame or layer for its menu. Shift-click a frame to select the frames from the last one clicked to it, and Ctrl-click a frame to add it to the selection or take it out again. Picked frames are highlighted with the rest; Frame › Frame Rate and Delete Frame act on all of them. Press a cell and drag it along its row to move its cel to another frame, one frame at a time, within its animation. Ctrl-click cells to pick several cels, on any layers; Delete Cels then clears every picked cel in one undo step, and skips folders, tilemaps and locked layers. Other cel commands act on the current cel's frames. Ctrl and the mouse wheel zoom the grid, and at a larger zoom each cell shows its cel's picture. Press the left or right end of a tag's bar and drag it to move the tag's first or last frame.
  - **Cels:** the Cels item in a frame's right-click menu acts on the selected frames of the current layer. Link Cels makes them share one picture, so editing one changes all, and a linked cel shows a chain in its top corner. Unlink Cels takes them out of the link. Copy Cels and Paste Cels move pictures between frames; a paste unlinks the cels it writes. Duplicate Cels writes the selected cels over the cels straight after them in the same animation. Move Cels Later and Move Cels Earlier swap them with the neighbouring cel, keeping each cel's link and opacity. Delete Cels clears them. Cel Properties… sets the opacity of every selected cel, and moves the current cel's pixels by X and Y; pixels pushed off the sprite are lost. Commands that change pixels refuse a locked layer, and folders and tilemap layers have no cels to change here.
  - **Animation sections:** Animation Section in a frame's right-click menu starts a new section at the current frame, or joins the current section to the one before it. Each section has its own Loop setting: Frame › Loop turns it on or off for the section the current frame is in, and that section's playback and onion skin wrap round its ends only when it loops.
  - **Frame modes:** each layer's FREE, COPY or LINK chip sets how its frames are continued. FREE keeps each frame's own picture. COPY gives the selected frames a one-time copy of the first one. LINK makes them share one picture, so editing any of them changes all. A new frame follows each layer's mode too: a COPY layer gets a copy of the current frame's picture, and a LINK layer joins its link. Choosing COPY or LINK applies it to the selected frames at once, and Frames › Continue Frames re-applies every layer's mode to the selection.
  - Playback, the frame keys and onion skin stay within the current animation, and exports show each frame as it is set.
- **Playback:** play, pause, stop and loop an animation (Stop returns to the frame playback started from). Frame › Playback Speed… sets how fast playback runs, from 10% to 400% of the frames' durations. Frame › Play Forwards, Play Backwards and Ping-Pong set how the whole animation plays when no tag is playing; a tag plays in its own direction, with optional onion skinning. The onion skin shows the frames before and after the current one; the nearest are strongest. With a frame tag chosen, the frames wrap round within the tag when Loop is on, and stop at its ends when it is off. The Onion Skin dialog sets how many frames show on each side and their opacity, which the slider sets freely and the − and + buttons move in 5% steps; its Colour… button tints the frames with a colour (#RRGGBB, or natural for their own colours), and its Reset button puts everything back to one frame each side at 50%, untinted. The sliders button in the Frames header opens its settings: the Before and After frame counts (up to 5 each) and the opacity of the frames shown, 50% by default. Select several frames in the Frames header and the onion skin shows those selected frames instead. Each layer can be left out of it with the Onion Skin item in its right-click menu, and the saved file keeps the choice. The Current layer only checkbox in the dialog, or View › Show › Onion Skin, Current Layer Only, shows the onion skin of the current layer alone. The dialog's Mode button cycles the onion skin through Normal, Red/blue (the frames before the current one in red, the frames after it in blue) and Merged (the frames shown laid over each other as one ghost). The In front of sprite checkbox draws the onion skin over the frame's pixels instead of behind them.

### Selections and editing

- **Undo and redo** for every change. Each colour change is one undo step. Each step keeps only the cels it changed, which are shared with the other steps, so a large sprite doesn't run out of undo steps quickly; the history is capped at 512 MB. The history is a tree: undoing and then making a different change starts a new branch, and the steps you undid stay in the history. Edit › History lists the newest 30 states, newest first, each named after the command, dialog or tool that made it (Blur, Fill Selection, Pencil…). The current state is marked ●, and states on a branch you left are marked ↳. Click one to go to it, on any branch. The History panel (View › Panels › History, hidden at first) shows the whole list, newest first, and scrolls with the mouse wheel; the current state is highlighted and click a step to go to it. Redo follows the branch you most recently went down. A change that turns out to change nothing adds no step.
- **Clipboard:** cut, copy and paste work with a floating selection that you can drag or nudge with the arrow keys. Moves, copies and cuts take only the pixels inside the selection's shape.
- **Selecting:** the Select group holds the rectangular and elliptical marquees, the freehand lasso, the polygonal lasso (click to add points, Enter closes it, Esc cancels) and the magic wand, which selects the connected pixels of the colour you click. Its Tolerance widens the match, and Global selects every matching pixel in the layer.
- **Selection commands:** Select › Invert Selection, Expand and Contract Selection (1 to 16 pixels), Fill and Stroke Selection (with the primary colour), Flip Selection, Rotate Selection (90°, 180° or 270°, turning the selected pixels in place) and Selection to New Layer (moves this frame's selected pixels onto a new layer) all work on the selected pixels. Select › Feather Selection (1 to 16 pixels) fades the edge, so brush strokes near it are painted more weakly; the shape does not change. Select › Align Selection to Grid moves a selection onto the nearest grid lines.
- **Transforms:**
  - Edit › Transform › Scale Selection… resizes the selected pixels to a typed width and height, nearest neighbour, so edges stay hard; Smooth Scale Selection… blends the edges instead.
  - Edit › Transform › Rotate Selection by Angle… turns the selection with RotSprite smoothing (quarter turns stay exact).
  - Edit › Transform › Free Transform… shows handles on the selection: drag a corner to scale it about its centre, or the round handle above the top edge to turn it.
  - Edit › Transform › Perspective… shows a handle on each corner, to warp the selection freely.
  - The outline shows where the pixels will land. Enter applies the change and Esc cancels it. Turning is refused when the result would leave the canvas.
  - Free Transform by Values… and Perspective by Corners… take typed values instead (x,y pairs for the corners, top-left, top-right, bottom-right, bottom-left).
- **Colour changes:** Edit › Colours › Invert Colours and Desaturate change the colours of the selected pixels, or of the whole current cel with no selection. Edit › Colours › Replace Colour… takes two hex colours and changes every pixel that matches the first exactly to the second, in the same selection or cel. Brightness…, Contrast…, Hue…, Saturation… and Gamma… take a typed amount and change the same pixels. Posterize… takes a number of levels from 2 to 256 for each channel, so the picture keeps fewer shades. Colour Balance… takes an offset from -100 to 100 for red, green and blue, and adds it to every colour. Edit › Filters has Sharpen and Blur, which read the pixels around each one; Noise…, which asks for an amount from 1 to 100 and adds grain; Outline, which draws the primary colour around the artwork in clear pixels that touch it; Drop Shadow, a semi-transparent black shadow one pixel down and right; Glow, which fades the primary colour out over two pixels around the artwork; and Pixelate…, which asks for a block size from 2 to 64 pixels and replaces each block with its average colour. Gradient Map maps each pixel's brightness onto a ramp from the primary colour to the secondary colour. Dither… reduces each channel to 2 to 16 levels with an ordered pattern. Custom Kernel… takes a 3 by 3 grid of whole-number weights and a divisor, and convolves the pixels with them; Sharpen and Blur are fixed kernels of the same kind. Edit › Filters › Pipeline lets you build a list of filters and run them in order: Add Sharpen, Add Outline and the other filters add a step with its default settings (Outline and Glow use the primary colour, and Gradient Map uses the primary and secondary colours at the time you add them). Show Pipeline… lists the steps, Run Pipeline applies them to the selection or cel as one undo step, Remove Last Step and Clear Pipeline edit the list. The list is kept for the session only. While a filter dialog is open (Noise…, Dither…, Colour Balance…, Pixelate…, Custom Kernel… and the Brightness, Contrast, Hue, Saturation, Gamma and Posterize dialogs), the canvas shows the result as the values change; Apply makes it one undo step, and Cancel or Escape restores the picture. Filters work on the whole cel and only the selected pixels take the result, so one can use them on part of a picture. Pixels inside a feathered edge are blended back by their weight.

### Sprite and canvas

- **Sprite:**
  - Indexed Mode (Sprite › Indexed Mode) keeps every colour to the palette, which can hold up to 256 colours. Turning it on snaps the sprite to the palette as one undo step; colours you pick, and edits you finish, are snapped to the nearest palette colour, and semi-transparent pixels become clear. Files save each pixel as a palette index.
  - Flip, rotate 90° or 180° (Sprite › Flips and Turns chooses what they change: the whole sprite, the current layer, the current frame, the selected frames or the current cel; a quarter turn of part of a sprite needs a square canvas).
  - Rotate by any angle (Sprite › Rotate by Angle…, smoothed RotSprite-style, sprites up to 256 × 256 pixels in total).
  - Skew and shear by whole pixels (Sprite › Skew or Shear, horizontal or vertical; the canvas grows to fit, and no pixels are blended).
  - Change the canvas size, resize the whole sprite (every frame and layer), crop to the selection, or trim transparent pixels from the edges.
  - Sprite Properties shows the size, layers, frames, duration and background. A background colour (Sprite › Background Colour) sits behind the artwork in the editor and in exports. Sprite › Convert to Grayscale turns every cel of every frame to grey by brightness, as one undo step; alpha is kept. Sprite › Reduce Colours… asks for a number from 2 to 256 and reduces the sprite to that many colours: the colours are chosen by median cut, which splits the sprite's colours where they vary most, and become the palette. Pixels move to the nearest chosen colour, and the step is one undo step. Sprite › Grayscale Mode turns each colour you choose grey as you choose it (primary, secondary, picker, eyedropper and swatches), and the mode is saved with the sprite.
- **View:**
  - Zoom from 0.25× to 64× (mouse wheel zooms at the pointer), fit to window, and pan.
  - View › Pixel Aspect shows pixels 1:1, 2:1 or 3:1 (wide) in the editor and previews, for display only: the pixels in a file are never changed, and the setting is not saved in the file.
  - A pixel grid, with a stronger line every 8 pixels by default. Change the spacing in View › Grid Size (2–64 pixels). The sprite has a thin outline.
  - View › Split View shows the sprite in two panes with their own zoom and pan; hovering a pane makes it the one you work in.
  - Tiled drawing, in View › Grid and Rulers: Tile Horizontally, Tile Vertically or Tile Both Ways makes each stroke that goes off one edge come back in at the other, so a texture can be painted seamlessly. A line marks each edge that wraps. Tile Preview (3 × 3) shows the sprite's picture faded in the eight places around it, so a seam shows as you paint. View › Grid and Rulers › Tile Grid hides the edges of a tilemap layer's cells; it is separate from the pixel grid and remembered between sessions. View › Grid and Rulers › Tile Size… cuts every tilemap layer again at a new width and height, keeping the pictures; the tiles are new, so their names and solid flags are lost.
  - Repeat Cells…, in View › Grid and Rulers: each stroke is copied into every cell of a width and height you set, such as 16 × 16 on a 64 × 64 sprite, at the same place in its cell. Set 0 to turn it off. The bucket fill is not copied.
  - View › Rulers adds sprite-pixel rulers along the top and left edges. Press a ruler and drag to pull out a guide, or press near an existing guide to move it; drag it off the sprite to remove it, and clear them all from View › Clear Guides. View › Snap to Grid (`Ctrl+Shift+G`) snaps guides to grid lines and moves a selection in grid steps. Guides are saved in the file.
  - The transparency checkerboard can be turned off.
  - Interface scale of 100%, 125%, 150% or 200% for high-DPI screens (View menu or Preferences). The sprite itself always maps to whole screen pixels.

### Files, tabs and start

- **Start page:** with no sprite open, the canvas area shows New, Open and the recent files; click a recent file to open it.
- **Files:** native `.sprixel` projects, animated GIF import (each frame becomes a frame of the sprite, with its delay as the duration, and the GIF's disposal methods are applied), images in PNG, BMP, TGA, JPEG and PCX (import and export; JPEG and PCX have no alpha, so clear pixels come out white; PCX export is 24-bit, and PCX import reads 8-bit palette files and 24-bit ones), and PNG import (which converts an embedded RGB colour profile, such as Display P3 or Adobe RGB, to sRGB; a profile it can't convert, such as a lookup-table, grey or CMYK one, is kept with the project and shown in Sprite Properties, and its pixels are left as they are), and Aseprite `.ase` / `.aseprite` import (layers, frames, cels, palette, frame durations and tags, though a tag's direction comes in as Forward, Reverse or Ping-pong; group layers come in as folders with their layers inside, tilemap layers come in as Sprixel tilemaps of their tileset's tile size (with their own tile numbering; a flipped or turned copy of a tile is a tile of its own, and a tilemap whose tiles are a different size from the first one stays as pixels), and layer blend modes come in, apart from Hue, Saturation, Color and Luminosity, which become Normal; reference layers stay reference layers, and the background layer stays the background). File › Open lists your recent files.
- **Exports:** an image (File › Export › Export Image…, in the format its extension names: PNG, BMP, TGA, JPEG or PCX) of the current frame, every frame or the selected frames as numbered files (`NAME-0001.png` and so on), each selected layer as its own image (Layer › Import & Export › Export Selected Layers as Images…), sprite sheets and an animated GIF with a scale factor. File › Import Image Sequence… adds one frame for each image chosen, in file name order, after the current frame. Dropping an image on the window opens it as a new document.
  - **Slices:** named rectangles of the sprite, for a game or a tool to read. The Slice tool draws one by dragging, selects it on a click, moves it by dragging inside, and resizes it by dragging its bottom-right corner; a double-click (or the options bar's Properties… button) sets its name, position, size, pivot point and centre point. From Selection makes a slice of the pixel selection's bounds, and Delete removes the selected one. Each slice is outlined on the canvas with its name, its pivot as a cross and its centre as a dot. File › Export Slices… writes them as JSON, and File › Import Slices… reads that JSON back in, refusing a file with a slice that is wrong or off the sprite. File › Export Texture Atlas… packs every slice, cut from every frame of every animation, into one PNG, with a JSON file giving each piece's place in the image, its place in the sprite and its duration.
  - Sprite sheets (File › Export Sprite Sheet…) lay the frames out as a row, a column, a grid of a chosen width, or packed onto shelves. Options include padding, spacing, trimmed frames, extruded edges, reversed order, one animation or every frame, and hidden layers. A live preview shows the sheet as it will be saved. It can also write a JSON file of each frame's rectangle, source rectangle and duration, and open the sheet afterwards.
- **Tabs:** open several sprites at once, each with its own undo history, selection, view and palette. Tools, colours and the clipboard are shared, so you can copy from one sprite and paste into another.
  - New and Open use a new tab. An untouched blank sprite is replaced instead, and opening a file that's already open switches to its tab.
  - Close (`Ctrl+W`) asks about unsaved changes. Reopen Closed (`Ctrl+Shift+T`) brings back the last 10 closed tabs as they were, undo history included.
  - Middle-click a tab to close it. Sprite › Duplicate Sprite opens a copy in a new tab.
- **Scripts:** File › Extensions › Scripts runs Lua scripts against the open sprite. It lists the scripts in your scripts folder, and has Run Script… for any `.lua` file, Run Last Script, and Open Scripts Folder. A run is one undo step; a script that fails leaves the sprite as it was and shows its error and line in the status bar. See [Scripting](#scripting). New Script makes a script from a short example and opens it in your text editor, and Edit Last Script opens the last one run.
- **Plugins:** a plugin adds commands (File › Extensions › Plugin Commands), effects (Edit › Filters › Plugin Effects) and canvas tools (File › Extensions › Plugin Commands › Tool: …) written in Lua. File › Extensions › Manage Plugins lists them with what each may change, turns them on and off, opens their settings and their own help, and reloads the plugins folder. Plugins start turned off. See [Plugins](#plugins).
- **Command search** (`Ctrl+K`): type part of any menu command or tool name, then press `Enter` to run it. It shows each command's shortcut. Commands in a menu's submenus are included, shown as Menu › Submenu › Command.
- **Menus:** the long menus group related commands into submenus, marked with `›`: the menus run in the order File, Edit, Sprite, Layer, Frame, Select, View, Window and Help. File has Open Recent, Export, Import, and Extensions (Scripts, Manage Plugins and Plugin Commands); Edit has Undo, History, Cut, Copy and Paste, Transform, Colours, Filters and Preferences; Select has Select All, Contour, Expand and Contract, Feather, Fill Selection, Stroke Selection and Selection to New Layer; Sprite has Colour Mode, Canvas, Flips and Turns, and Skew and Shear; Layer has Layer Type (background, reference and tilemap), Arrange (move, merge and flatten), Blend Mode and Align Layer; Frame has Navigate; View has Zoom, Grid and Rulers, Pixel Aspect, Show (split view, transparency and the onion skin), Panels, Interface and Theme; Window has Tabs, Dock or Float Panel and Layouts; Help has Search Commands, Keyboard Shortcuts, Documentation (sprixel.org/docs), Sprixel Website, Report an Issue (GitHub issues) and About Sprixel.

### Interface and settings

- **Themes:** Dark, Light, Arctic, Autumn, Cherry Blossom and Coffee built in, plus your own theme files (see [Themes](#themes)).
- **Workspace:**
  - Drag the gaps between the canvas and the panels to resize the panel columns and the Layers, Frames, Palette, Preview and Tiles panels. Double-click a gap to reset it.
  - Drag a panel's header to the left or right column, or to the row under the canvas, to dock it, or out over the canvas to float it. The row under the canvas holds panels side by side; drag its top edge to make it taller or shorter. Floating panels are resized from their corner. Click a header to collapse the panel.
  - The Preview panel shows the selected frame scaled to fit. Its own play/pause button plays from there without moving the Frames, and the Frames' play button doesn't move the Preview. Scroll over it to zoom (up to 5000% of fit), drag it to pan when it's zoomed in, and click the zoom label in its corner to fit again. Docked, its height can be dragged (and is remembered).
  - The Tiles panel lists the tiles of the current tilemap layer in rows of squares, the chosen one outlined and drawn turned as it will be placed. Click a tile to choose it, scroll with the mouse wheel for more, and right-click a tile to name it and mark it solid. Its Flip H, Flip V, Rotate and Fill buttons work on the chosen tile. It's in the right column by default, and its height can be dragged.
  - Frame thumbnails grow with the Frames panel, and the palette scrolls when it's short. The Frames panel goes under the canvas or floats; it never sits in a side column.
  - View › Panels shows or hides each panel; a hidden panel keeps its place, and the choice is remembered.
  - The Window menu saves named layouts, switches between them, resets the layout, floats or docks panels, and opens a New Window. Window › Preview in New Window opens the Preview in a window of its own, which shows the sprite of the window it came from, fitted to the window, and plays it with its own play/pause button. It plays the source's playing tag or animation section, at the source's speed and direction, and closes when that window closes. Each window is independent (its own tabs and undo history); documents can't be moved between windows yet.
- **Window:** Sprixel draws its own title bar by default, with minimise, maximise and close in the top bar. Drag the bar to move the window, drag an edge or corner to resize it, and double-click the bar to maximise. Fullscreen is F11 (View menu). Preferences can switch back to the system title bar.
- **Preferences** (Edit › Preferences, `Ctrl+,`): theme, file dialogs (the system's Open and Save dialogs, or Sprixel's own selector, drawn in the theme; System is the default), interface size, the frame rate (30, 60, 120 or unlimited) and VSync, reopening your tabs at startup, the autosave interval and how many undo steps to keep (0 keeps as many as the 512 MB undo memory limit allows).
- **Update check:** when Sprixel starts, it reads `versions.json` on sprixel.org once and says in the status line when a newer release is listed. Help › About Sprixel has Check for Updates for checking at any time, with a button to open the download page. Preferences turns the check at launch off. The request carries no file or account details, but the website sees the usual connection details, such as your IP address.
- **Safe saves** — Sprixel writes projects, recovery copies, exports and settings to temporary files in the destination folder. Each file replaces its previous version only after the write and sync succeed. For a sprite sheet and its JSON, or a sequence of images, each file is replaced separately.
- **Project backups** — When Save or Save As replaces an existing project with different contents, Sprixel keeps the previous version beside it as `name.sprixel.bak`. Saving again without changes keeps that backup. To restore it, copy it to a new name such as `restored.sprixel` and open the copy. If the backup cannot be written, the save stops and the original stays in place. Use Save As with a new name to save elsewhere. Autosaves and command-line conversions skip backups.
- **Recovery Manager** — Choose File › Recovery Manager… or Manage… at startup. Unsaved copies from closed sessions appear first, followed by the 20 most recent archived autosaves across all documents. Use the wheel or arrow keys to select a version. Open Copy opens an unsaved tab so you can choose a new filename. Delete… asks before removing that version. At startup, Recover All restores the original paths and Later leaves the copies available. Older snapshots can remain in history after you save or discard edits.
- **Safety:** unsaved work in every tab is copied to recovery files every 30 seconds (adjustable in Preferences) and when Sprixel closes. If Sprixel crashes or closes with unsaved changes, it offers to restore them the next time it starts, each in its own tab. Quit asks about each tab with unsaved changes in turn.
- **Settings:** grid and its spacing, transparency, onion skin, loop, panel layout and saved layouts, brush and fill options, theme, interface scale and window size are remembered between sessions in `settings.lua`, a Lua script that returns a table of the settings. The script can't reach files or other programs, and it is stopped if it runs too long. If it fails, Sprixel keeps it as `settings.lua.broken` and starts with the defaults. An older `settings.conf` is converted to `settings.lua` the first time Sprixel starts. Recent files, the open tabs and the last file are kept apart, in `history.json`. The palette is not: a new sprite starts with the default palette, and opening a project brings back the palette saved in it.

## Requirements

- A current stable Rust toolchain (install via https://rustup.rs; CI builds with stable)
- A desktop with Wayland or X11 (Linux), macOS or Windows
- On Linux:
  - An XDG desktop portal or `zenity` for the Open and Save dialogs (not needed when File dialogs is set to Sprixel).
  - Building needs nothing beyond the Rust toolchain: the windowing library loads the desktop's libraries when it starts.

All text uses Sprixel's built-in pixel font, the same one as the menu bar, so no system fonts are needed. The Text tool can also use an installed TrueType or OpenType font, a BDF bitmap font, or a font you import.

## Run

```bash
cargo run --release              # empty 64 × 64 sprite
cargo run --release -- art.png   # open a .sprixel project or import a PNG
```

Window presentation uses Vulkan on Linux, Metal on macOS or DX12/Vulkan on Windows when available. If GPU initialisation or presentation fails, Sprixel switches to software presentation. Set the environment variable `SPRIXEL_RENDERER=software` to force software presentation. Preferences' frame rate sets how often the window is drawn (60 by default; "Unlimited" draws as often as the loop allows, which can use a whole CPU core). VSync, on by default, makes GPU presentation wait for the display's refresh; turning it off presents as soon as a frame is ready, using Immediate or Mailbox when the surface supports it. Software presentation ignores VSync.

The software backend copies only the rectangle containing changed pixels to the window. The GPU replays each frame's whole drawing list, and draws the sprite's layers, effects, checker, background and onion skin on the GPU too, so it does not use dirty rectangles.

To work on files without opening a window, use `--convert`. Each file is read, any scripts are run on it, it is resized if asked, and then it is written in the format named, beside the file or in the folder given with `--out`:

| Format | Writes |
|---|---|
| `png`, `bmp`, `tga`, `jpg`, `pcx` | One image; a sprite with several frames writes one numbered image per frame (`NAME-0001.png` and so on) |
| `gif` | One animated GIF |
| `sprixel` | A Sprixel project, keeping a project's palette |
| `sheet` | A sprite sheet, `NAME-sheet.png`, laid out by `--layout row\|column\|grid\|packed`, `--columns N`, `--padding N`, `--spacing N` and `--trim`; `--json` also writes `NAME-sheet.json` with each frame's place and duration |

`--script FILE.lua` runs a [script](#scripting) on each sprite first; give it more than once to run several, in order, as a small pipeline. `--resize WxH` resizes each sprite, and `--scale N` scales it by a whole number (1–16), keeping pixels sharp. Each file is reported on its own numbered line, `[2/5] art.png: wrote 1 file`, with what its scripts printed, and a total at the end; `--quiet` prints only errors. A file is never written over its own input, and a file whose script fails is not written.

```bash
sprixel --convert png --out exported/ art.sprixel anim.gif
sprixel --convert sheet --layout grid --columns 8 --json walk.sprixel
sprixel --convert sprixel --script outline.lua --scale 2 --out big/ *.png
```

Files convert on several threads at once, one per CPU core at most, and their messages are printed in the order the files were given once the batch is done. The exit status is 0 when every file converted, 1 when one or more could not be, and 2 for a bad command line. `sprixel --help` and `sprixel --convert --help` list everything, and `sprixel --version` prints the version.

## Install

```bash
make
sudo make install                # PREFIX defaults to /usr
```

This installs:

- the `sprixel` binary
- a desktop entry
- app icons in the hicolor theme
- a MIME type so file managers recognise `.sprixel` files
- the built-in palettes, in `$(PREFIX)/share/sprixel/palettes`

`make uninstall` removes them. `DESTDIR` and `PREFIX` work as usual, and `make check` runs the tests.

## Controls

Press `F1` inside Sprixel for the full list.

Changing shortcuts: Edit › Keyboard Shortcuts › Change a Shortcut… opens a dialog that lists the rebindable commands with their current keys, and a filter box narrows them. Click one, then press the new key. If another command already has the key, Sprixel asks first: Accept gives the key to the command you are changing and clears the other command's shortcut, and Decline leaves both as they were. Esc cancels, and Backspace puts that command's built-in key back. The menus show the keys in use. Every command that a menu runs can take a shortcut, including those with no built-in one, which show None until one is set. The built-in shortcuts include the single-letter tool keys, so Pencil is B and Eraser is E. The names used in `settings.lua` are short ids, for example `undo` (Ctrl+Z), `frame_next` (Period) and `tool_pencil` (B). They can also be set by hand in `settings.lua`, under `keys`, as `shortcut = { "undo|Ctrl+U" }`, where the name comes first, then a bar, then the chord (such as `Ctrl+Shift+Z` or `Alt+N`). Keys outside this list keep their built-in meaning. Shortcut profiles: Edit › Keyboard Shortcuts › Profiles saves every shortcut as a named profile (kept as a `.txt` file in `~/.config/sprixel/shortcuts/`), uses one, and deletes one. A profile whose keys clash is refused. Edit › Preferences has Reset shortcuts, which puts every one back. The F1 list shows the keys in use too: one key per line, grouped by section, with a filter box at the top right (every word typed must match the section, the action or the keys). Long lists say how many rows they leave out, and the filter narrows them. Ctrl+Y is still an alias for redo, though the F1 list shows only the redo key.

In a dialog's text field, drag across the text or double-click it to select, or use Shift with the arrows, Home, End or `Ctrl+A`. Typing and Backspace replace the selection, and Delete removes it.

| Action | Shortcut |
|---|---|
| New / Open / Save / Save As | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| Export Image | `Ctrl+Shift+E` |
| Undo / Redo | `Ctrl+Z` / `Ctrl+Y` (or `Ctrl+Shift+Z`) |
| Cut / Copy / Paste / Delete | `Ctrl+X` / `Ctrl+C` / `Ctrl+V` / `Del` |
| Select all / Deselect | `Ctrl+A` / `Ctrl+D` (or `Esc`) |
| Select tool click | selects the cluster of same-coloured pixels under the cursor (4- or 8-way, from the Diagonal option); clicking empty space deselects |
| Magic wand click | selects the pixels matching the colour under the cursor, within the Tolerance; Global takes every match in the layer |
| Select Contour (Edit menu) | selects the outer edge of the artwork in the current layer, and drawing stays inside it until you deselect |
| Nudge selection, drop floating pixels | Arrow keys, `Enter` |
| Hide or show the menus, toolbars, panels and tabs, so the canvas fills the window | `Tab` (also View › Hide Panels and Bars); the status message shows briefly over the canvas |
| Previous tool | `Shift+Tab`; press it again to swap back. View › Recent Tools lists the last five |
| Quick preview | hold the key left of `1`: the current animation plays large over the canvas, at its frame durations, until you let go |
| Select, Pencil, Eraser, Fill, Eyedropper | `M`, `B`, `E`, `G`, `I` |
| Apply / cancel Free Transform or Perspective | `Enter` / `Esc` (drag the handles first) |
| Line, Rectangle, Ellipse, Freehand, Polygon, Move, Hand | `L`, `U`, `O`, `F`, `P`, `V`, `H` |
| Finish / cancel polygon | `Enter` or double-click / `Esc` |
| Spray, Airbrush, Gradient, Outline | `S`, `A`, `D`, `T` |
| Zoom, Blur, Jumble, Curve | `Z`, `R`, `J`, `C` |
| Bezier | `W`; drag the ends, click twice to set the two control points, `Enter` places it, `Esc` cancels |
| Smudge, Shading, Colour replace | `K`, `Q`, `N`; Smudge drags the colours under the brush along, Shading lightens with the left button and darkens with the right (its Ramp option steps one colour at a time along the palette order, or along the colours from Ramp… when you set them, lightest last), Colour replace paints the pixels matching the colour under the press |
| Brush | no key; pick it from the side menu of the Pencil button |
| Dither | no key; pick it from the side menu of the Fill button |
| Contiguous fill, Diagonal | the Diagonal option (shown with Contiguous) lets the fill spread through pixels that touch only at a corner |
| Outline's Inner option | draws the outline inside a shape's edge instead of outside it |
| Mirror axes | with Mirror X or Y on, the Axis steppers move the mirror line (in pixels, half steps); Centre puts it back in the middle |
| Filled Rectangle, Filled Ellipse | side menu of the shape tools (no key) |
| Text | `Y`; click and type, arrow keys, Home/End and Delete move and edit, Alt and the arrow keys move the whole text a pixel at a time, click placed text to edit it again, `Enter` places it as pixels, `Esc` cancels (built-in pixel font with lowercase); the text is drawn in the primary colour, and the options bar sets the font (the built-in pixel font, an installed TrueType or OpenType font, or a BDF bitmap font, marked "(bitmap)"; Import Font… at the top of the font list copies a .ttf, .otf or .bdf file into Sprixel's font folder, `~/.local/share/sprixel/fonts`, so it stays in the list), with a preview of the font at the chosen size beside it, the size (bitmap fonts scale by whole blocks, like the pixel font), the alignment (Left starts the text at the click, Centre centres it on the click, Right ends it there) and a background |
| Slice | no key; pick it from the tool column. Drag on the canvas to draw a slice; drag inside one to move it, drag its bottom-right corner to resize it, and double-click it to edit its name, position, size, pivot and centre. The options bar has Properties…, From Selection and Delete |
| Tile | In the Pencil button's side menu; on a tilemap layer, click or drag to place the chosen tile in the cells, right-click to empty a cell, `Alt`+click to pick a cell's tile. The Tiles panel lists the tileset to choose from (a long one scrolls with the mouse wheel), and the canvas outlines the cells; with the Tile tool, the canvas also shows faintly the tile a click would place, turned as it will be, in the cell under the pointer |
| Tool side menu (buttons marked `▸`) | Click the mark, or right-click the tool |
| Brush size smaller / bigger | `[` / `]` |
| Swap primary/secondary colour | `X` |
| Pick a colour while drawing | `Alt`+click |
| Straight line from the last point | `Shift`+click |
| Square / circle, 45° line | `Shift`+drag |
| Pan | `Space`+drag, middle drag, or the Hand tool |
| Zoom in / out, fit, actual size | `+` / `-` or mouse wheel, `Ctrl+0`, `Ctrl+1` |
| Grid, snap to grid, onion skin | `Ctrl+G`, `Ctrl+Shift+G`, `F3` |
| Fullscreen | `F11` |
| New / duplicate / merge down / rename layer | `Ctrl+Shift+N` / `Ctrl+J` / `Ctrl+E` / `F2` |
| Move layer up / down | `Ctrl+]` / `Ctrl+[` |
| New / duplicate / delete frame | `Alt+N` / `Alt+D` / `Alt+Del` |
| Previous / next, first / last frame | `,` / `.`, `Home` / `End` |
| Play / pause | `Enter` |
| Close tab / reopen closed tab | `Ctrl+W` / `Ctrl+Shift+T` |
| Next / previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab` (or `Ctrl+PageDown` / `Ctrl+PageUp`) |
| Search commands | `Ctrl+K` (or `Ctrl+Shift+P`) |
| Preferences | `Ctrl+,` |
| Quit | `Ctrl+Q` |

### Mouse shortcuts

- **Layers:** drag a layer up or down to reorder it. Double-click to rename it, or right-click for the layer menu. The slider above the list sets the current layer's opacity.
- **Frames:** drag a frame left or right to reorder it. Double-click to set its duration, or right-click for the frame menu.
- **Palette:** click a swatch to make it the primary colour and right-click to make it the secondary. Double-click a swatch to edit it. Set as Default Palette makes the current palette the one new sprites and Reset Palette use (saved in the settings); Use Built-in Default goes back to the built-in one.
- **Recent colours and history:** the two rows above the palette swatches hold the colours you painted with most recently (Recent) and the colours you have set as the primary colour, from the picker, eyedropper or palette (History). Click a swatch to make it the primary colour, or right-click for the secondary. Neither row is saved with the project.
- **Colour chips:** click the primary chip below the tools to edit it, or click the secondary chip to swap the two colours.
- **Size control:** scroll the mouse wheel over it to change the brush size.
- **Mouse settings** (Edit › Preferences): the wheel zooms the canvas (Ctrl scrolls) or scrolls it (Ctrl zooms), and Shift scrolls sideways; the middle button pans, picks a colour or does nothing; with a painting tool, the right button paints the secondary colour, picks a colour as the primary, or erases. The back and forward side buttons can pan, pick a colour, erase or do nothing (the default). Their rows show once a press from one of those buttons is seen, and the Back and forward mouse buttons checkbox next to Reset shortcuts shows or hides them. On a touch screen, one finger draws and two fingers pan the view and pinch to zoom it. On a Wayland tablet, each barrel button can be mapped separately in Preferences to pan, pick a colour, erase or do nothing; `pen_barrel_button` and `pen_barrel_button_2` in `settings.lua` set those choices.
- **Touch and pen:** a finger or pen on the canvas acts as the left button. Where the system reports pressure, Preferences' "Pen pressure sets the Brush's size and opacity, and the Spray and Airbrush size" option makes the Brush's size and opacity, and the spray and airbrush spread, follow how hard the pen presses, up to the set size and opacity; systems that report no pressure keep the full size and opacity. Under Wayland, a tablet that the compositor reports also gives the pen's tilt and rotation, and the eraser end erases with the left button. Preferences' "Pen tilt and rotation set the nib angle" option turns the Brush's nib to the pen's turn, or else to the way the pen leans. On other systems these need the tablet's own interface, which Sprixel doesn't use yet.
- **Recent presets:** the palette presets list shows the ones you used lately first, marked recent, and the brush presets menu lists the recent ones at the top. Both are kept for the session.
- **Drag and drop:** drop image or project files on the window to open them, or on the Layers panel to add their layers; drag layers and frames to reorder them, and drag a swatch onto the canvas to recolour.

Closing the window with its title-bar button can't show the save prompt. Sprixel keeps your unsaved work as a recovery copy instead and offers it back the next time it starts. Use `Ctrl+Q` or File › Quit to be asked first.

## Files Sprixel keeps

| What | Where (Linux) |
|---|---|
| Settings and saved layouts | `~/.config/sprixel/settings.lua` (or `$XDG_CONFIG_HOME/sprixel/`); an older `settings.conf` is converted once |
| Recent files, open tabs and the last file | `~/.local/state/sprixel/history.json`, a JSON file (or `$XDG_STATE_HOME/sprixel/`) |
| Custom themes | `~/.config/sprixel/themes/*.theme` |
| Palette presets you add | `.gpl` or `.hex` files in `~/.local/share/sprixel/palettes/`. Sprixel also looks in `/usr/share/sprixel/palettes/` and `/usr/local/share/sprixel/palettes/`; the built-in ones are in `data/palettes/` |
| Fonts you import | `~/.local/share/sprixel/fonts/` |
| Your scripts, listed in File › Extensions › Scripts | `.lua` files in `~/.local/share/sprixel/scripts/` |
| Plugins | one folder each in `~/.local/share/sprixel/plugins/`, holding `plugin.lua` |
| Which plugins are on, and their settings | `~/.config/sprixel/plugins.json` |
| Recovery copies of unsaved work | `~/.local/state/sprixel/recovery-PID-WINDOW-N_STAMP.sprixel`, each with a `.txt` file naming the original. Older copies are in `recovery-history/` under the same folder (or `$XDG_STATE_HOME/sprixel/`). |

On Windows these are in `%APPDATA%\Sprixel`, and presets are also read from a `palettes` folder beside the program. The settings file holds plain `key = value` lines and is rewritten when Sprixel exits.

## Themes

Sprixel comes with Dark, Light, Arctic, Autumn, Cherry Blossom and Coffee themes. To add your own, put a `.theme` file in the themes folder above, then restart Sprixel. The theme appears in Edit › Preferences and the View menu.

A theme file has `key = value` lines; lines starting with `#` are comments:

```text
# Warm paper
name = Paper
base = light
accent = #c0602a
accent_hover = #d4733a
canvas = #d9cfc0
```

- `name` is the name shown in the menus. It defaults to the file name.
- `base` is `dark` (the default) or `light`. Any colour the file doesn't set comes from it.
- Every other key is a `#RRGGBB` colour. The keys are:
  - **Backgrounds:** `background`, `panel`, `popup`, `canvas` (around the sprite), `field` (text boxes).
  - **Buttons:** `button`, `button_hover`.
  - **Accent:** `accent`, `accent_hover`, `on_accent` (text and icons on accent).
  - **Text:** `text`, `dim`, `faint`, `strong` (strongest highlight), `danger` (errors and newer releases), `success` (up to date), `menu_text` (top bar), `selection` (selected text).
  - **Other:** `border`, and `checker_light` and `checker_dark` (the transparency checkerboard).

A theme file with a mistake is skipped, and Sprixel prints the problem and its line number when it starts.

## Scripting

Scripts are written in Lua 5.5 and run against the open sprite. They can use Lua's `string`, `table`, `math`, `utf8` and `coroutine` libraries, but not files, other programs or the network (`io`, `os`, `require`, `load` and `dofile` are not there). A script may use up to 256 MB and is stopped after 10 seconds. Everything a script does is one undo step, and if it fails the sprite, palette, colours and selection go back to how they were. `print` shows its text in the status bar when the script ends.

Everything is in the `sprixel` table. Layers, frames, palette colours and tags count from 1, as Lua does; pixel coordinates count from 0, from the top-left corner. Where a frame or layer can be left out, the current one is used. Colour values are 0–255 (out-of-range values are clamped), and alpha defaults to 255.

| Area | Functions |
|---|---|
| Document | `size()` → width, height · `layer_count()` · `frame_count()` · `current_layer()` · `current_frame()` · `set_current_layer(i)` · `set_current_frame(i)` |
| Pixels | `get_pixel(x, y [, frame, layer])` → r, g, b, a · `set_pixel(x, y, r, g, b [, a, frame, layer])` (refused on a locked layer, a folder or a tilemap; pixels off the sprite are ignored) |
| Layers | `layer_name(i)` · `set_layer_name(i, name)` · `layer_visible(i)` · `set_layer_visible(i, on)` · `layer_opacity(i)` · `set_layer_opacity(i, 0–255)` · `add_layer([name])` → index, added at the top and made current |
| Frames and animation | `add_frame()` → index, after the current frame and made current · `frame_duration([i])` · `set_frame_duration(i, ms)` (1–60000) · `tag_count()` · `tag(i)` → name, first, last · `add_tag(name, first, last)` → index |
| Palette | `palette_size()` · `palette_colour(i)` → r, g, b, a · `set_palette_colour(i, r, g, b [, a])` · `add_palette_colour(r, g, b [, a])` → index (up to 256; refused while the palette is locked) |
| Colours | `primary()` · `set_primary(r, g, b [, a])` · `secondary()` · `set_secondary(r, g, b [, a])` |
| Selection | `selection()` → x, y, w, h, or nil with none · `select(x, y, w, h)` · `deselect()` |

For example, this draws a red diagonal and names the layer:

```lua
local w, h = sprixel.size()
for i = 0, math.min(w, h) - 1 do
  sprixel.set_pixel(i, i, 255, 0, 0)
end
sprixel.set_layer_name(sprixel.current_layer(), "Diagonal")
print("drew " .. math.min(w, h) .. " pixels")
```

## Plugins

A plugin is a folder in `~/.local/share/sprixel/plugins/` holding a `plugin.lua` that returns a table. It runs in the same sandbox as scripts and uses the same `sprixel` API, but it may only change what its `permissions` list: `pixels`, `layers` (layers, frames, tags, and which layer and frame are current), `palette` (the palette and the primary and secondary colours) and `selection`. Reading is always allowed. A plugin that tries anything else is stopped with a message, and what it did is put back. Plugins start turned off; File › Extensions › Manage Plugins shows each one's permissions and turns it on. A broken `plugin.lua` is listed as broken, with nothing added.

| Field | What it is |
|---|---|
| `name` | Required. Shown in the menus. |
| `version`, `description` | Optional text. The description is shown in the settings dialog. |
| `permissions` | A list of the permission names above. |
| `settings` | A list of `{ key, label, default, min, max }`. File › Extensions › Manage Plugins › *Name* Settings… sets them, and the plugin reads them with `sprixel.setting(key)`. |
| `commands` | A list of `{ name, run = function() … end }`, in File › Extensions › Plugin Commands. Each run is one undo step. |
| `effects` | A list of `{ name, pixel = function(r, g, b, a, x, y) return r, g, b, a end }`, in Edit › Filters › Plugin Effects, applied to each selected pixel (or the whole cel) as one undo step. Returning nothing leaves the pixel as it was. Effects need the `pixels` permission. |
| `tools` | A list of `{ name, on_press, on_drag, on_release }`, in File › Extensions › Plugin Commands as Tool: *name*. Each function gets `(x, y, previous x, previous y, start x, start y)`; a press to its release is one undo step. |

A `README.md` in the plugin's folder is listed as File › Extensions › Manage Plugins › *Name* Help. An example:

```lua
-- plugin.lua
return {
  name = "Starter kit",
  version = "1.0",
  description = "An inverting effect, a checkerboard command and a dot tool",
  permissions = { "pixels" },
  settings = {
    { key = "cell", label = "Checker size", default = 4, min = 1, max = 64 },
  },
  commands = {
    {
      name = "Checkerboard",
      run = function()
        local w, h = sprixel.size()
        local cell = sprixel.setting("cell")
        local n = 0
        for y = 0, h - 1 do
          for x = 0, w - 1 do
            if (x // cell + y // cell) % 2 == 0 then
              sprixel.set_pixel(x, y, 0, 0, 0)
              n = n + 1
            end
          end
        end
        print(n .. " pixels drawn")
      end,
    },
  },
  effects = {
    { name = "Invert", pixel = function(r, g, b, a) return 255 - r, 255 - g, 255 - b, a end },
  },
  tools = {
    {
      name = "Dots",
      on_press = function(x, y) sprixel.set_pixel(x, y, sprixel.primary()) end,
      on_drag = function(x, y) sprixel.set_pixel(x, y, sprixel.primary()) end,
    },
  },
}
```

## File format

A `.sprixel` file has three parts:

1. The magic `SPRX`.
2. A little-endian `u32` version (currently 27).
3. A zlib stream holding the sprite size, the layers, the frames, the background colour (version 3 and later), the guides (version 4 and later), the palette, and the animations (version 5 and later: each name and frame count, in order).
   - Each layer stores its visibility, opacity and name. Version 7 and later add the locked state, version 8 adds the frame mode, and version 9 adds whether the layer appears in the onion skin. Version 10 adds the name of the colour profile the pixels came with, if an import had one. Version 11 adds an indexed flag after the size: in an indexed sprite each cel pixel is a `u16`, 0 for clear or one more than the index of its colour in the palette, instead of four RGBA bytes. Version 12 adds the grayscale mode flag after the colour profile. Version 14 adds the frame tags after the grayscale flag: a count, then each tag's name and its first and last frame. Version 15 adds the palette sections after the tags: a count, then each section's name and the swatch it starts at. Version 16 adds the palette cycles after the sections: a count, then each cycle's first and last swatch and its milliseconds per step. Version 17 adds each frame's palette recolours after the cycles: for every frame, a count, then each swatch index and its RGBA colour. Version 18 adds each layer's blend mode after the recolours: one byte per layer, bottom first, 0 for Normal. Version 19 adds whether each layer is a reference layer, one byte per layer, bottom first. Version 20 adds whether each layer is the background layer, one byte per layer, bottom first; only an ordinary bottom layer can be. Version 22 adds each tag's direction after its frames: 0 forward, 1 reverse, 2 ping-pong. Version 21 adds the tilemaps: the tileset (tile size, count and pixels), whether each layer is a tilemap, and each tilemap layer's grid of tile numbers in every frame. Version 13 adds three bytes to each layer after its onion skin byte: its folder depth (0 for a top-level layer, one deeper for each folder it sits in), whether it is a folder, and whether a folder is collapsed. Version 26 adds the slices: a count, then each slice's name, rectangle and optional pivot and centre points. Version 27 adds each layer's effects at the end: a count (u32), then each effect as a tag byte (0 Sharpen, 1 Blur, 2 Outline, 3 Drop shadow, 4 Glow, 5 Gradient map, 6 Noise, 7 Dither, 8 Pixelate) and its settings (colours as four bytes each, numbers as u32).
   - Each frame has its duration, then one raw RGBA cel per layer, bottom layer first, then the layers hidden in that frame (version 6 and later), then its linked cels (version 8 and later: each layer and link group).
   - Version 4 files load as one animation, and version 5 files with every layer shown in every frame.

Older files still open: version 1 has no layer opacity, version 2 no background colour, version 3 no guides, version 4 no animations, version 5 no per-frame hidden layers, version 6 no locked layers, version 7 no frame modes or linked cels, version 8 no per-layer onion skin choice, version 9 no colour profile name, version 10 no indexed sprites, and version 11 no grayscale mode, version 12 no folders, and version 13 no frame tags. Version 23 adds each cel's opacity, each animation section's Loop setting and each tag's colour; older files open with opaque cels, looping sections and the default tag colour. [src/formats.rs](src/formats.rs) has the exact layout.

## Architecture

The code follows the module plan in [LAYOUT.md](LAYOUT.md), which also lists the modules still to come.

| Module | Responsibility |
|---|---|
| [main.rs](src/main.rs) | Startup, main loop, settings and recovery on exit. |
| [platform.rs](src/platform.rs) | Windows, input, the event loop and file dialogs; owns winit, wgpu presentation (in `platform/gpu.rs`), softbuffer and rfd. |
| [cursor.rs](src/cursor.rs) | The cursor styles the UI asks for; `platform.rs` maps them to the system's cursors. |
| [app.rs](src/app.rs) | Editor state, commands and their dispatch, dialogs, key bindings, opening and saving. |
| [core.rs](src/core.rs) | Shared types: colours, rectangles, blending. |
| [doc.rs](src/doc.rs) | The sprite: layers × frames of RGBA cels, compositing with opacity, transforms. |
| [layers.rs](src/layers.rs) | Adding, removing, reordering and merging layers. |
| [timeline.rs](src/timeline.rs) | Cel operations on the timeline: linking, copying, pasting, duplicating, moving and deleting cels; a cel's opacity and position. |
| [animation.rs](src/animation.rs) | Frame durations and order, animation sections and their loop setting, playback. |
| [selection.rs](src/selection.rs) | Selections, floating pixels, cut, copy and paste, colour changes on selections. |
| [handles.rs](src/handles.rs) | Free Transform and Perspective: the handles on the corners and the turning handle. |
| [align.rs](src/align.rs) | Pixel alignment: moving a selection or a layer onto the grid or another layer's edge. |
| [history.rs](src/history.rs) | Undo and redo (snapshots of the document; cels are shared between steps). |
| [tools.rs](src/tools.rs) | What each tool does on the canvas; lines, rectangles, ellipses and fills. |
| [brushes.rs](src/brushes.rs) | Brush shapes and sizes, mirroring, pixel-perfect strokes. |
| [adjust.rs](src/adjust.rs) | Colour maths for invert, desaturate, brightness, contrast, hue, saturation and gamma. |
| [palette.rs](src/palette.rs) | Default palette, hex, HSV and HSL conversion, harmonies, the colour picker model, recent colours, palette files. |
| [formats.rs](src/formats.rs) | `.sprixel` load/save, PNG, BMP, TGA, JPEG and PCX import/export, Aseprite import, GIF import and export, and batch conversion. |
| [sheet.rs](src/sheet.rs) | Sprite sheet layout, trimming, extrusion and JSON metadata; the texture atlas of slices. |
| [settings.rs](src/settings.rs) | Settings file, history file (recent and open files), recovery files, theme files. |
| [renderer.rs](src/renderer.rs) | Draw list and software renderer with UI scaling: clipping, rounded panels, text, icons from a packed atlas. |
| [fonts.rs](src/fonts.rs) | Fonts for the text tool: the TrueType and OpenType fonts installed on the system, BDF bitmap fonts, and fonts imported into Sprixel's font folder. |
| [scripting.rs](src/scripting.rs) | The Lua script engine: the sandbox, the `sprixel` API and its permissions, the scripts folder. |
| [plugins.rs](src/plugins.rs) | Plugins: finding and checking them, their permissions, settings and saved state, and running their commands, effects and tools. |
| [canvas.rs](src/canvas.rs) | The sprite viewport: zoom, pan, drawing the sprite and its overlays, canvas input. |
| [icons.rs](src/icons.rs) | Icons as small vector drawings, rasterised with anti-aliasing at any size. |
| [ui.rs](src/ui.rs) | Themes, the workspace layout, widgets, panels, menus, popups and dialogs. |

`cargo test` runs the unit tests for the document operations, tools, history, file round-trips, palettes and settings.

The app icons in [data/icons](data/icons) are drawn from the same 12 × 10 cat used in the menu bar (`LOGO` in [src/ui.rs](src/ui.rs)). Each PNG size uses whole-pixel scaling.

To render the UI to an image without opening a window (useful for screenshots), run `sprixel --screenshot out.png [file]`.

## Scope and compatibility

This is an independent implementation inspired by common pixel-art editor workflows. It does not contain source code from other editors. It can import Aseprite `.ase` and `.aseprite` files, written from the public format documentation; it does not write them.

## License

GPL-3.0. See [LICENSE](LICENSE).
