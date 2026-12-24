# Sprixel feature specification

Sprixel is a pixel-art and animation editor written in Rust. It is an independent, clean-room implementation.

| | |
|---|---|
| Version | 0.4.4 |
| Language | Rust |
| Interface | Custom desktop UI |
| Renderer | Software drawing with wgpu presentation and software fallback; GPU drawing is planned under [Performance and rendering](#24-performance-and-rendering) |
| Targets | Windows, Linux, macOS |

**Status:** `[x]` implemented, `[~]` in development or partly done, `[ ]` not started. A note after a dash says what exists so far. Keep these up to date as features land (see `CLAUDE.md`).

## 01. Core application

- [x] Application window
- [x] Custom title bar — window buttons in the top bar; drag to move; resizable edges (Preferences can switch back to the system bar)
- [x] Custom menu bar
- [x] Custom toolbar
- [x] Custom status bar
- [x] Dark theme
- [x] Light theme
- [x] Built-in themes — Arctic, Autumn, Cherry Blossom and Coffee, alongside Dark and Light
- [x] Themed file selector — Preferences › File dialogs can switch Open and Save to Sprixel's own selector, drawn in the current theme
- [x] Custom themes — `.theme` files in the config folder
- [x] Configurable interface — themes, interface scale, resizable and collapsible panels
- [x] Dockable panels — drag a panel header to the left or right column, or to a row under the canvas, in any order
- [x] Resizable panels
- [x] Floating panels — drag a panel out over the canvas; resize from its corner
- [x] Multiple document tabs
- [x] Multiple editor windows — File-independent windows via Window › New Window; each has its own tabs (documents can't move between windows yet)
- [x] Fullscreen mode — F11 or the View menu
- [x] Workspace layouts
- [x] Save workspace layout
- [x] Restore workspace layout
- [x] Command search — Ctrl+K
- [x] Context menus
- [x] Tooltips
- [x] Recent files
- [x] Reopen closed documents — last 10, with their undo history
- [x] Application preferences
- [x] Update check — on launch (Preferences can turn it off) and from About; reads `versions.json` on sprixel.org and shows the download page when a newer release is listed
- [x] Autosave
- [x] Crash recovery
- [x] Session restoration — reopens the tabs that were open

## 02. Sprite / document management

- [x] Create new sprite
- [x] Open sprite
- [x] Save sprite
- [x] Save as
- [x] Close sprite
- [x] Duplicate sprite
- [x] Sprite properties
- [x] Sprite width
- [x] Sprite height
- [x] Custom canvas dimensions
- [x] Resize canvas
- [x] Resize sprite
- [x] Crop sprite
- [x] Trim transparent pixels
- [x] Rotate canvas
- [x] Flip canvas horizontally
- [x] Flip canvas vertically
- [x] Clear canvas — Sprite › Clear Canvas clears every layer of the current frame; Delete clears just the selection
- [x] Background colour
- [x] Transparent background
- [x] Canvas borders
- [x] Canvas grid
- [x] Pixel grid
- [x] Custom grid size
- [x] Grid snapping — View › Snap to Grid (`Ctrl+Shift+G`) snaps guides and moved selections to grid lines
- [x] Guides — pulled from the rulers, moved by pressing near them, saved in the file, and cleared from the View menu
- [x] Rulers
- [x] Canvas centering
- [x] Canvas navigation
- [x] Canvas zoom
- [x] Canvas pan
- [x] Multiple canvas views — View › Split View shows two panes of the sprite, each with its own zoom and pan; hover a pane to work in it

## 03. Drawing tools

- [x] Pencil tool
- [x] Pixel perfect pencil
- [x] Eraser tool
- [x] Brush tool
- [x] Custom brushes
- [x] Brush size
- [x] Brush hardness
- [x] Brush spacing
- [x] Brush opacity
- [x] Brush rotation
- [x] Brush angle
- [x] Brush preview
- [x] Brush presets
- [x] Brush import/export
- [x] Pixel placement
- [x] Line tool
- [x] Rectangle tool
- [x] Filled rectangle
- [x] Ellipse tool
- [x] Filled ellipse
- [x] Polygon tool
- [x] Curve tool
- [x] Bezier tool
- [x] Freehand tool
- [x] Spray tool
- [x] Airbrush tool
- [x] Bucket fill
- [x] Contiguous fill
- [x] Global fill
- [x] Gradient tool
- [x] Eyedropper
- [x] Colour replacement
- [x] Outline tool
- [x] Shading tool
- [x] Blur tool
- [x] Smudge tool
- [x] Jumble tool
- [x] Move tool
- [x] Hand / pan tool
- [x] Text tool

## 04. Pixel art special tools

- [x] Pixel perfect drawing
- [x] Pixel alignment — Select › Align Selection to Grid snaps a selection to the grid; Layer › Align Layer lines a layer up with the one below
- [x] Pixel snapping — View › Snap to Grid snaps guides and moves to grid steps
- [x] Pixel-level editing
- [x] Pixel connectivity detection — the Diagonal option sets 4- or 8-way fill and cluster selection
- [x] Pixel cluster tools — a click with the Select tool selects the cluster of same-coloured pixels under it
- [x] Dithering
- [x] Dithering brushes
- [x] Custom dithering patterns
- [x] Shading ink — the Shading tool's Ramp option steps pixels one colour along a ramp, and off-ramp pixels keep the fixed step
- [x] Colour ramp shading — the palette order is the default ramp; Ramp… sets your own colours, which take priority
- [x] Automatic outlines — the Outline tool outlines every shape on the layer in one click
- [x] Inner outlines
- [x] Outer outlines
- [x] Contour detection — Select › Select Contour picks the outer edge pixels of the current cel
- [x] Pixel art rotation (RotSprite-style) — Sprite › Rotate by Angle… turns every cel; sprites up to 256×256 pixels in total
- [x] Wide pixel support — View › Pixel Aspect shows pixels 1:1, 2:1 or 3:1 for display only; saved pixels are untouched
- [x] Pixel scaling
- [x] Nearest-neighbour interpolation — used for zoom, GIF export and Resize Sprite
- [x] Pixel art transformations — flips, 90° and 180° turns, angle rotation, and whole-pixel skew and shear
- [x] Symmetry drawing
- [x] Horizontal symmetry
- [x] Vertical symmetry
- [x] Four-way symmetry
- [x] Custom symmetry axis

## 05. Selection tools

- [x] Rectangular marquee
- [x] Elliptical marquee — the Select group's Elliptical Marquee
- [x] Freehand lasso — the Select group's Freehand Lasso
- [x] Polygonal lasso — click points, Enter closes, Esc cancels
- [x] Magic wand — click a colour; Tolerance sets how close a match must be
- [x] Colour-based selection — the wand's Global option selects every pixel of the colour in the layer
- [x] Contiguous selection — the wand selects the connected pixels of the colour
- [x] Non-contiguous selection — the wand's Global option also takes matches that are not connected
- [x] Select all
- [x] Deselect
- [x] Invert selection
- [x] Expand selection — Select › Expand Selection… (1 to 16 pixels)
- [x] Contract selection — Select › Contract Selection… (1 to 16 pixels)
- [x] Feather selection — Select › Feather Selection… fades brush strokes over the edge of the selection
- [x] Selection masking — drawing is clipped to the selection
- [x] Selection outline
- [x] Move selection
- [x] Copy selection
- [x] Cut selection
- [x] Paste selection
- [x] Transform selection — Edit › Transform › Scale Selection… resizes the selected pixels, with the flip and rotate commands
- [x] Rotate selection — 90°, 180° and 270°, turning the selected pixels in place
- [x] Flip selection — horizontal and vertical
- [x] Fill selection — with the primary colour
- [x] Stroke selection — a ring along the selection's edge, in the primary colour
- [x] Selection to new layer — this frame's selected pixels move to a new layer

## 06. Transformations

- [x] Move pixels
- [x] Move layers
- [x] Scale pixels — Edit › Transform › Scale Selection… resizes the selected pixels to a typed size
- [x] Free transform — Edit › Transform › Free Transform… shows handles to scale and turn the selection; Enter applies, Esc cancels
- [x] Rotate pixels — Edit › Transform › Rotate Selection by Angle… turns the selection with RotSprite smoothing; quarter turns stay exact
- [x] Flip horizontal
- [x] Flip vertical
- [x] Skew — Sprite › Skew and Shear › Skew Horizontally… and Skew Vertically… shift whole rows or columns, with no blended edges
- [x] Shear — Shear Horizontally… and Shear Vertically… do the same around the middle line
- [x] Perspective transform — Edit › Transform › Perspective… shows a handle on each corner to warp the selection; Enter applies, Esc cancels
- [x] Resize canvas
- [x] Resize sprite
- [x] Rotate canvas
- [x] Transform multiple cels — Sprite › Flips and Turns: Current Cel applies flips and turns to one cel
- [x] Transform multiple frames — Sprite › Flips and Turns: Current Frame or Selected Frames
- [x] Transform multiple layers — Sprite › Flips and Turns: Current Layer (quarter turns need a square canvas)
- [x] Transform selection — Scale Selection…, Free Transform…, flip and rotate of the selected pixels
- [x] Nearest-neighbour scaling — Resize Sprite and Scale Selection keep edges hard
- [x] Smooth scaling — Edit › Transform › Smooth Scale Selection… blends the edges bilinearly (selection only)
- [x] RotSprite rotation — Sprite › Rotate by Angle… and Rotate Selection by Angle…

## 07. Colour management

- [x] Foreground colour — primary colour
- [x] Background colour — secondary colour
- [x] Colour picker
- [x] RGB colour mode
- [x] RGBA colour mode
- [x] Indexed colour mode — Sprite › Indexed Mode, up to 256 palette colours; saved as one palette index per pixel (version 11)
- [x] Grayscale mode — Sprite › Convert to Grayscale, and Sprite › Grayscale Mode, which turns new colours grey; the mode is saved with the sprite (version 12)
- [x] Alpha channel
- [x] Alpha transparency
- [x] Colour wheel
- [x] Colour sliders — hue, alpha and RGB bars
- [x] Hex colour input
- [x] HSV colour selection
- [x] HSL colour selection
- [x] Colour history
- [x] Recent colours
- [x] Colour harmonies
- [x] Complementary colours — Palette ▾ › Add Colours › Add Complementary Colour
- [x] Analogous colours — Palette ▾ › Add Colours › Add Analogous Colours
- [x] Triadic colours — Palette ▾ › Add Colours › Add Triadic Colours
- [x] Colour adjustment — Edit › Colours › Brightness…, Contrast…, Hue…, Saturation… and Gamma…, on the selected pixels
- [x] Brightness adjustment — Edit › Colours › Brightness…
- [x] Contrast adjustment — Edit › Colours › Contrast…
- [x] Hue adjustment — Edit › Colours › Hue…
- [x] Saturation adjustment — Edit › Colours › Saturation…
- [x] Gamma adjustment — Edit › Colours › Gamma…
- [x] Invert colours — Edit › Colours › Invert Colours
- [x] Desaturate — Edit › Colours › Desaturate
- [x] Replace colour — Edit › Colours › Replace Colour… and the Colour replace tool
- [x] Colour profile support — a PNG's embedded profile is converted to sRGB on import when it is an RGB matrix/curve profile; the name of any profile that can't be converted is shown in Sprite Properties and saved in .sprixel (version 10)
- [x] Colour profile conversion — RGB matrix/curve profiles (sRGB, Display P3, Adobe RGB and similar) are converted to sRGB on import; lookup-table, grey and CMYK profiles are not

## 08. Palette management

- [x] Create palette — Palette ▾ › Import & Export › Save as Preset… saves the palette as a new .gpl preset (names must be new)
- [x] Delete palette — right-click a saved preset › Delete… (asks first); built-in palettes cannot be deleted
- [x] Rename palette — right-click a saved preset › Rename…; built-in palettes stay as they are
- [x] Load palette
- [x] Save palette
- [x] Import palette — .gpl, .hex, PNG
- [x] Export palette — .gpl, .hex
- [x] Palette presets
- [x] Palette editor — add, edit, remove, paste, move, sort and reset colours, each one undo step
- [x] Palette sorting — Palette ▾ › Arrange › Sort by Hue and Sort by Lightness
- [x] Palette reordering — drag a swatch onto another place in the palette
- [x] Palette resizing — Palette ▾ › Arrange › Resize Palette… sets 1–256 swatches; shrinking drops the last ones, growing adds opaque black
- [x] Copy and paste palette colours — Palette ▾ › Swatch › Copy Colour and Paste Colour
- [x] Drag and drop palette colours — drop a swatch on the canvas to recolour every pixel of that colour (one undo step)
- [x] Palette colour editing
- [x] Palette editor sliders — RGB, HSV, hex and alpha
- [x] Palette colour replacement — Palette ▾ › Swatch › Replace Swatch with Primary recolours the sprite's pixels to match
- [x] Palette transparency
- [x] Palette entry alpha values — each swatch keeps its alpha in the sprite file, in `.hex` files, and in `.gpl` files (in the hex column after each colour)
- [x] Palette locking — Palette ▾ › Lock Palette refuses palette changes for the session (not saved in the file)
- [x] Palette cycling — Palette ▾ › Animation ▸ Add Cycle…; plays in the Preview panel and in GIF and sprite-sheet exports, saved in the sprite file (format version 16)
- [x] Palette animation — Palette ▾ › Animation ▸ recolours swatches per frame; the Preview and GIF and sprite-sheet exports show them (format version 17)
- [x] Colour ramps — Palette ▾ › Add Colours › Colour Ramp… adds 2–32 steps from the primary to the secondary colour
- [x] Colour grouping — Palette ▾ › Arrange ▸ makes named sections of swatches, saved in the sprite file (format version 15)
- [x] Palette history — Palette ▾ › History brings back a palette this session replaced (session only, newest 10)
- [x] Automatic palette generation — Palette ▾ › Import & Export › Palette from Sprite… picks colours by median cut
- [x] Extract palette from sprite — Palette ▾ › Import & Export › Palette from Sprite…, or import the colours of a PNG file
- [x] Reduce colours — Sprite › Reduce Colours… (median cut)
- [x] Indexed palette support (up to 256 colours) — Sprite › Indexed Mode

## 09. Layers

- [x] Create layer
- [x] Delete layer
- [x] Duplicate layer
- [x] Rename layer
- [x] Reorder layers
- [x] Move layers
- [x] Merge layers — merge down
- [x] Flatten image — Layer › Flatten Image keeps what the visible layers show; hidden layers are dropped
- [x] Hide layer
- [x] Show layer
- [x] Lock layer — the padlock on each layer row; a locked folder locks what is inside it
- [x] Unlock layer — the same padlock
- [x] Layer opacity
- [x] Layer blend modes — Layer › Blend Mode: Normal and 14 separable modes; saved in the sprite file (format version 18)
- [x] Layer properties — Layer › Layer Properties… edits the name and opacity and summarises the rest
- [x] Layer groups — Layer › New Folder; drag layers onto a folder to put them inside; Aseprite groups import as folders
- [x] Nested layer groups — folders can hold folders, as deep as you like
- [x] Collapse groups — the + / − button on a folder row
- [x] Expand groups — the same button
- [x] Reference layers — Layer › Reference Layer: shown on the canvas, left out of exports, thumbnails, onion skin and flattening; saved in the file (format version 19)
- [x] Background layers — Layer › Background Layer: opaque, kept at the bottom, erasing leaves the secondary colour; saved in the file (format version 20)
- [x] Transparent layers
- [x] Tilemap layers — Layer › Convert to Tilemap…; the Tile tool places tiles; painting one copy of a tile changes every copy; saved in the file (format version 21); Aseprite tilemaps come in as tilemaps
- [x] Layer visibility control
- [x] Layer selection
- [x] Layer duplication across frames
- [x] Copy layer — Layer › Copy Layer and Paste Layer, across tabs; cels keep their top-left corner in a sprite of another size
- [x] Drag and drop layers in the layers panel — drag to reorder or into a folder; drop image and sprite files on the panel to import their layers (Wayland drops handled by Sprixel itself)
- [x] Layer import/export — Layer › Import & Export: PNG, .sprixel and Aseprite in, PNG out
- [x] Layer thumbnails
- [x] Confirm deleting a folder — the delete button, menu and shortcut ask first, as the folder takes its layers with it
- [x] New layer outside folders — Layer › New Layer Outside Folder; with a folder selected, the + button asks whether the new layer goes inside it or outside
- [x] Drag layers out of folders — drop a layer on the top or bottom edge of a folder's row to put it above or below the folder; the middle of the row puts it inside; the bottom of the list puts it below every folder
- [x] Tile stamping on ordinary layers — the Tile tool copies a tile's pixels onto a layer that isn't a tilemap; the copy is not linked to the tile, and Alt+click picks the tile that matches the cell's pixels

## 10. Animation system

- [x] Animation timeline — frames strip and layers list; the Advanced view is the combined grid of layers and frames
- [x] Create frame
- [x] Delete frame
- [x] Duplicate frame
- [x] Move frame
- [x] Copy frame — Frame › Copy Frame copies the current frame with every layer's cel
- [x] Paste frame — Frame › Paste Frame adds the copied frame after the current one, unlinked; it works across tabs of the same layer count and size
- [x] Reverse frames — Frame › Reverse Frames flips the order of the selected frames, within one animation; each frame keeps its duration
- [x] Reorder frames
- [x] Frame duration
- [x] Frame rate — Frame › Frame Rate… sets the frames per second of the selected frames, which sets each one's duration
- [x] Animation playback
- [x] Play
- [x] Pause
- [x] Stop — the Stop button, or Frame › Stop, ends playback and returns to the frame it started from
- [x] Loop playback
- [x] Reverse playback — Frame › Play Backwards plays the animation from its last frame when no tag is playing
- [x] Ping-pong playback — Frame › Ping-Pong plays the animation forwards and then backwards again when no tag is playing
- [x] Playback speed — Frame › Playback Speed… plays the frames at 10–400% of their durations, in both the Frames playback and the Preview
- [x] Animation preview — plays on the main canvas, and in the Preview panel
- [x] Separate preview window — Window › Preview in New Window opens the Preview in its own window, playing the sprite of the window it came from
- [x] Onion skinning
- [x] Previous frame ghost
- [x] Next frame ghost
- [x] Onion skin opacity
- [x] Onion skin colour — Colour… in the Onion Skin dialog tints the ghost frames with a #RRGGBB colour, or natural for their own colours; saved in the settings
- [x] Onion skin range — Frames before and Frames after in the Onion Skin dialog, up to 5 frames each side
- [x] Onion skin opacity step — the − and + buttons in the Onion Skin dialog change the opacity by 5% each press, to the next multiple of 5
- [x] Onion skin loop through tag frames — with a frame tag chosen, the onion skin wraps round within the tag when Loop is on, instead of reaching into the rest of the animation
- [x] Onion skin current layer only — the Current layer only checkbox in the Onion Skin dialog, or View › Show › Onion Skin, Current Layer Only, shows the onion skin of the current layer alone; saved in the settings
- [x] Onion skin behind or in front of sprite — the In front of sprite checkbox in the Onion Skin dialog draws the onion skin over the frame's pixels; saved in the settings
- [x] Onion skin merge frames mode — Merged mode in the Onion Skin dialog lays the frames shown over each other as one ghost
- [x] Onion skin reset to defaults — Reset in the Onion Skin dialog puts one frame each side back at 50%
- [x] Onion skin modes — the Mode button in the Onion Skin dialog cycles Normal, Red/blue and Merged; saved in the settings
- [x] Red/blue onion skin — Red/blue mode draws the frames before the current one in red and the frames after it in blue
- [x] Frame tags — Frame › Add Tag from Selection; tags may overlap and are shown in rows above the frames
- [x] Animation sections — Animation Section › Start Section at This Frame splits the animation there; Join with Previous Section merges the section back
- [x] Loop sections — each animation section has its own Loop setting, which Frame › Loop turns on or off; saved in the file (format version 23)
- [x] Linked cels — Cel › Link Cels makes the selected cels share one picture, and linked cels show a chain in the timeline
- [x] Unlinked cels — Cel › Unlink Cels takes the selected cels out of their link; their pictures stay
- [x] Copy cels — Cel › Copy Cels and Cel › Paste Cels, which unlinks the cels it writes
- [x] Move cels — Cel › Move Cels Later and Move Cels Earlier swap the selected cels with the neighbouring cel
- [x] Delete cels — Cel › Delete Cels clears the selected cels
- [x] Duplicate cels — Cel › Duplicate Cels writes the selected cels over the cels after them in the same animation
- [x] Cel properties — Cel › Cel Properties… sets a cel's opacity and its move
- [x] Cel opacity — Cel Properties sets the opacity of the selected cels, applied when compositing; saved in the file (format version 23)
- [x] Cel positioning — Cel Properties' Move X and Y shift the current cel's pixels; the pixels move rather than an offset being stored, so painting stays in sprite coordinates
- [x] Cel linking — Cel › Link Cels joins the selected cels into one link group
- [x] Cel thumbnails
- [x] Multiple animation sequences — animation sections split a sprite into several sequences; the Advanced view shows them as columns, and layers can be hidden per frame
- [x] Frame tag properties — Tag Properties… sets the name and first and last frame; Colour sets the bar colour; saved in the file (format version 23)
- [x] Frame tag direction — forward, reverse, ping-pong per tag, from the tag's right-click Direction submenu; saved in the file (format version 22) and read from Aseprite
- [x] Multiple frame tags in one file — saved with the sprite (format version 14), and Aseprite tags come in
- [x] Preview a single frame tag — click a tag, then Enter or Play Tag, and the Preview plays it
- [x] Loop playback within a frame tag — Loop applies to the tag's frames

## 11. Timeline

- [x] Timeline panel — separate Frames and Layers panels (each a dockable, floating panel)
- [x] Horizontal frame layout
- [x] Vertical layer layout
- [x] Frame numbers
- [x] Layer names
- [x] Cel thumbnails — per layer for the current frame, per frame, and per cel in the grid at a larger zoom
- [x] Timeline zoom — Ctrl and the wheel over the Advanced grid
- [x] Timeline scrolling
- [x] Frame selection
- [x] Layer selection
- [x] Multi-frame selection — Ctrl-click picks frames apart from the range; Frame Rate and Delete Frame act on every selected frame
- [x] Multi-layer selection — Ctrl-click picks layers in the Layers panel; Delete Layer removes them all, and other layer commands act on the current layer
- [x] Multi-cel selection — Ctrl-click picks cels in the grid across layers; Delete Cels clears them all, and the other cel commands act on the current layer's frames
- [x] Drag and drop frames
- [x] Drag and drop cels — press a cel and drag it along its row, one frame at a time
- [x] Drag and drop layers
- [x] Frame insertion
- [x] Frame deletion
- [x] Frame duplication
- [x] Frame duration editing
- [x] Tag editing — rename, delete, select, and drag a bar's ends to change its frames
- [x] Linked cel indicators
- [x] Timeline visibility toggle — panels collapse
- [x] Timeline context menu

## 12. Tilemap editor

- [x] Tilemap layers — see section 09
- [x] Tile palette — the Tile tool's options bar shows the tileset
- [x] Tile selection — click a tile in the palette to choose it; Alt+click picks a cell's tile
- [x] Tile placement — the Tile tool places the chosen tile in cells, and drags across them
- [x] Tile removal — right-click empties a cell; Remove Unused Tiles drops tiles no cell uses
- [x] Tile editing — painting one copy of a tile changes every copy
- [x] Tile properties — a name for each tile, set by right-clicking it on the Tile tool's bar; saved with the sprite (format version 25)
- [x] Tile size configuration — chosen when a layer is converted to a tilemap (1–256 pixels)
- [x] Tile grid — the edges of its cells are drawn on a tilemap layer
- [x] Tile snapping — tiles go in whole cells
- [x] Tile flipping — Flip H and Flip V on the Tile tool's bar; a cell keeps its flip, saved in the file (format version 24)
- [x] Tile rotation — Rotate on the Tile tool's bar turns the tile a quarter clockwise; square tiles only
- [x] Tile collision metadata — a solid flag per tile, set in the same dialog, and written to the tilemap export
- [x] Tilemap painting — the Tile tool and the pixel tools both change the tilemap's tiles
- [x] Tilemap erasing — erasing a cell's pixels empties the cell, and every copy of its tile
- [x] Tilemap selection — the pixel selection selects the cells it touches on a tilemap layer
- [x] Tilemap transforms — Layer › Flip Tilemap Cells and Turn Tilemap Cells act on the selected cells in the current frame
- [x] Tilemap export — a PNG atlas and a JSON file: each tilemap layer's cells in every frame, with their tiles, flips and turns
- [x] Tilemap import — Aseprite tilemap layers come in as Sprixel tilemaps of their tile size (Sprixel numbers the tiles itself; flipped copies are tiles of their own)
- [x] Tileset import — a PNG tile sheet cut into tiles of a chosen size, in one step (Layer › Import & Export › Import Tileset…). The tiles go into the tileset; they are not laid out as a layer
- [x] Tile atlas generation — Export Tilemap… writes the tileset as a PNG atlas, with the tilemap layers as JSON beside it
- [x] Repeating tile patterns — Fill repeats the chosen tile over every cell of the current frame's tilemap (one tile, not a multi-tile pattern)

## 13. Tiled drawing mode

- [x] Horizontal tiling — View › Grid and Rulers › Tile Horizontally: strokes wrap across the width
- [x] Vertical tiling — View › Grid and Rulers › Tile Vertically: strokes wrap across the height
- [x] Both-axis tiling — Tile Both Ways: strokes wrap across both, so a stroke off a corner comes back in at the far corner
- [x] 3x3 tiled preview — View › Grid and Rulers › Tile Preview (3 × 3): the picture faded in the eight places around the sprite
- [x] Seamless texture preview — the 3 × 3 preview shows the seams between edges
- [x] Pattern editing — the 3 × 3 preview redraws as you paint, and the tiling modes paint the pattern across its edges
- [x] Seamless brush strokes — in a tiling mode, brush and pencil strokes that leave the sprite come back in at the other side
- [x] Tile boundary guides — a line along each edge that strokes wrap across
- [x] Repeat cells — View › Grid and Rulers › Repeat Cells…: each stroke is copied into every cell of a width and height you set (0 turns it off); the bucket fill is not copied

## 14. Slices and sprite sheets

### Slices

- [x] Create slice
- [x] Delete slice
- [x] Rename slice
- [x] Move slice
- [x] Resize slice
- [x] Slice boundaries
- [x] Slice metadata
- [x] Slice pivot points
- [x] Slice centre points
- [x] Slice export
- [x] Slice import
- [x] Multiple slices
- [x] Slice selection
- [x] Slice properties

### Sprite sheets

- [x] Generate sprite sheet
- [x] Horizontal sprite sheet
- [x] Vertical sprite sheet — the Column layout
- [x] Grid sprite sheet — the Grid layout, with a chosen number of columns
- [x] Packed sprite sheet — frames of their own sizes, packed onto shelves
- [x] Trim transparent pixels
- [x] Padding configuration
- [x] Spacing configuration
- [x] Extrude borders
- [x] Frame ordering — forward or reverse
- [x] Layer selection — visible layers, or hidden ones included
- [x] Tag selection — every frame, or one animation
- [x] Texture atlas generation
- [x] Pack several animations into one texture atlas
- [x] JSON metadata export — frame rectangles, source rectangles and durations
- [x] Sprite sheet preview
- [x] Sprite sheet export dialog — sheet type, visible layers, frame range, save path
- [x] Open generated sprite sheet after export

## 15. Import and export

- [x] Native Sprixel format (.sprixel)
- [x] PNG — import and export
- [x] Aseprite — import `.ase` and `.aseprite` files: layers, frames, raw, compressed and linked cels, palette and frame durations; group layers are flattened; tilemap layers come in as tilemaps; blend modes come in, apart from the four colour-space ones
- [x] GIF — animated export and import; each frame's delay is kept, and disposal methods are applied
- [x] JPEG — import and export; no alpha, so clear pixels are written white
- [x] BMP — import and export
- [x] TGA — import and export
- [x] PCX — import of 8-bit palette files and 24-bit files; export is 24-bit
- [x] Sprite sheet PNG
- [x] PNG image sequences — File › Export › Export Frames as Images… writes NAME-0001.png and so on
- [x] JSON metadata — sprite sheet, slice and texture atlas metadata
- [x] Palette formats — .gpl, .hex
- [x] Batch conversion — `sprixel --convert FORMAT [--out DIR] FILE...`
- [x] Drag and drop import — dropping an image or project on the window opens it
- [x] Import multiple images — File › Import Image Sequence… takes several files at once, each as a frame
- [x] Import image sequences — the same command, in file name order
- [x] Export selected frames — Export Selected Frames as Images…
- [x] Export selected layers — Layer › Import & Export › Export Selected Layers as Images…
- [x] Export animations — animated GIF
- [x] Export sprites — PNG of the current frame
- [x] Export sprite sheets

## 16. Image effects

- [x] Brightness
- [x] Contrast
- [x] Hue
- [x] Saturation
- [x] Colour balance
- [x] Gamma
- [x] Invert
- [x] Grayscale
- [x] Posterize
- [x] Colour quantization
- [x] Blur
- [x] Sharpen
- [x] Outline
- [x] Drop shadow
- [x] Glow
- [x] Gradient
- [x] Pixelation
- [x] Noise
- [x] Dithering
- [x] Convolution filters
- [x] Custom effect pipeline
- [x] Effect preview
- [x] Non-destructive effects

## 17. History and editing

- [x] Undo
- [x] Redo
- [x] Unlimited undo history
- [x] Configurable history limit
- [x] Non-linear undo
- [x] Operation history
- [x] History panel
- [x] History snapshots
- [x] Shared cel history — each step shares the cels it didn't change, so the step count isn't limited by sprite size
- [x] Undo drawing strokes
- [x] Undo transformations
- [x] Undo layer changes
- [x] Undo frame changes
- [x] Undo palette changes
- [x] Undo effects
- [x] Transaction-based editing

## 18. Text and typography

- [x] Text tool
- [x] Bitmap fonts
- [x] Custom font import
- [x] Font selection
- [x] Font size
- [x] Text alignment
- [x] Text positioning
- [x] Text colour
- [x] Text rendering
- [x] Convert text to pixels
- [x] Pixel font preview

## 19. Scripting and extensions

- [x] Lua scripting
- [x] Script manager
- [x] Script execution
- [x] Script editor
- [x] Script API
- [x] Document API
- [x] Layer API
- [x] Frame API
- [x] Palette API
- [x] Pixel API
- [x] Selection API
- [x] Animation API
- [x] Custom commands
- [x] Custom tools
- [x] Custom effects
- [x] Extension system
- [x] Plugin manager
- [x] Plugin settings
- [x] Plugin permissions
- [x] Plugin documentation

## 20. Command line interface

- [x] Headless operation — `--convert` reads, scripts, resizes and writes files without a window; `--screenshot` renders the UI without one
- [x] Open files
- [x] Save files — `--convert sprixel` writes a project
- [x] Export PNG
- [x] Export GIF
- [x] Export sprite sheets — `--convert sheet`, with layout options and `--json`
- [x] Export image sequences — numbered images, one per frame
- [x] Batch conversion — `sprixel --convert FORMAT [--out DIR] FILE...`, with a status of 0, 1 or 2
- [x] Batch resizing — `--resize WxH` and `--scale N`
- [x] Batch processing
- [x] Script execution — `--script FILE.lua`
- [x] Automation pipelines — several `--script`s run in order, then a resize, then the export
- [x] Command line arguments — file to open, `--convert`, `--screenshot`, `--help`, `--version`
- [x] Exit codes — 0 success, 1 a file failed, 2 a bad command line
- [x] Progress reporting — a numbered line per file and a total; `--quiet` for errors only

## 21. Keyboard and workflow

- [x] Keyboard shortcuts
- [x] Custom shortcuts
- [x] Shortcut profiles
- [x] Mouse wheel configuration
- [x] Mouse button configuration
- [x] Tool hotkeys
- [x] Quick tool switching — Alt picks a colour, Space pans
- [x] Command palette — Ctrl+K
- [x] Quick colour selection
- [x] Recent tools
- [x] Recent palettes
- [x] Recent brushes
- [x] Drag and drop
- [x] Copy and paste
- [x] Multiple documents
- [x] Document tabs
- [x] Tab navigation
- [x] Quick preview
- [x] Fullscreen canvas
- [x] Workspace presets — saved layouts

## 22. Tablet and input support

- [x] Mouse input
- [x] Keyboard input
- [~] Pen tablet input — pen tip contact draws as the left button and uses reported pressure; Wayland tablets also supply tilt, rotation, the eraser end and barrel buttons
- [~] Pressure sensitivity — Preferences › Pen pressure scales the Brush's size and opacity, and the Spray and Airbrush size when the input system reports pressure
- [~] Pen tilt — Wayland tablets; Preferences › Pen tilt and rotation set the nib angle
- [~] Pen rotation — Wayland tablets; the same setting uses the turn when the tablet reports one
- [~] Stylus eraser — Wayland tablets; the eraser end erases with the left button
- [~] Touch input — a finger acts as the left button; two fingers pan the view and pinch to zoom; optional touch pressure is used when the system reports it
- [x] Configurable input mappings — the middle, right, back and forward buttons (Preferences has a row for each)
- [~] Pen barrel button mapping — Wayland tablets; Preferences has a Pen barrel button row (not tried on a pen yet)
- [x] Custom mouse bindings — the middle, right, back and forward buttons (left is fixed by design)

## 23. Data safety

- [x] Autosave
- [x] Recovery files
- [x] Crash recovery
- [x] Backup files — copy `name.sprixel.bak` to a new `.sprixel` filename to open the previous version
- [x] Automatic backups — Save and Save As keep one previous version beside the project when its contents change
- [x] Save confirmation
- [x] Unsaved document indicators
- [x] Safe file replacement — projects, recovery files, exports and settings are written and synced beside the destination before replacement, one file at a time
- [x] Corrupt file detection
- [x] File validation
- [x] Recovery manager — File › Recovery Manager… or Manage… at startup opens individual copies as unsaved tabs and asks before deleting a copy
- [x] Recovery history — keeps the 20 most recent archived autosaves across documents, separate from pending crash recovery

## 24. Performance and rendering

- [~] Custom GPU renderer — presents the software framebuffer through wgpu
- [x] wgpu backend — window presentation through Vulkan, Metal or DX12
- [~] Hardware acceleration — each frame's draw list is replayed on the GPU; the CPU framebuffer is only built for the software fallback and screenshots. Layers and effects now run on the GPU for the sprite too; the zoomed-out view and the tiling preview still build their colours on the CPU, for the pixels they show only
- [x] Software fallback — uses softbuffer when no hardware adapter is available or the GPU fails; set SPRIXEL_RENDERER=software to force it
- [x] Texture atlas rendering — icon masks at each size and the interface's pixel-font glyphs are packed into one texture that the GPU draws from. The text tool and outline fonts draw into the document's pixels, not each frame, so they stay on the CPU
- [~] GPU canvas compositing — with a GPU, the sprite is drawn from its parts on the GPU (layer effects, layer blending, checker, background and onion skin) as one picture, not one draw per pixel. The zoomed-out view (below 100%) is drawn as one picture of the screen pixels, but still works out its colours on the CPU each frame, only for the sprite pixels it shows, and the tiling preview does too, but it composites only the part of the sprite its copies show, and draws each row's neighbouring cells of one colour as one block. Not yet checked in a live window
- [~] GPU layer compositing — the GPU blends layers with all 15 blend modes, matching the CPU to within one colour level, and composites the sprite's layers when a GPU is present
- [~] GPU effects — the GPU runs all nine effect filters, matching the CPU to within one colour level; the sprite's layer effects run on the GPU, and each cel's filtered result is kept until the cel changes
- [~] Dirty rectangle updates — software presentation copies only changed pixels to the window. The GPU replays the whole frame list each frame instead, so it no longer uses dirty rectangles
- [~] Partial canvas redraw — with a GPU, an edit to a cel's plain pixels copies only the tiles it changed and composes again only the part of the sprite they reach; an unchanged sprite is not composed again. Filtered layers are filtered in full, and changes to layer order, opacity, mode, filters or the checker and background redraw the whole sprite. The software path blends only the visible part of the sprite each frame and reuses filtered layers until they change (a cache of 8), but still redraws all of it. The interface is built again in full each frame by design: keeping widgets between frames is not planned, since the whole frame costs about 2 ms at 100% scale and 7 ms at 200% on a 2560 × 1640 window. Thumbnails (the preview, frames, layers and sheets) blend each row's neighbouring pixels of one colour as one operation
- [x] Viewport culling
- [x] Efficient pixel storage — each picture is kept in 16 × 16 tiles; a tile of clear pixels takes no memory, and an edit copies only the tiles it changes, so undo steps share the rest
- [~] Large canvas support — up to 2048 × 2048 new, 8192 × 8192 imported. A sprite whose GPU textures would take more than 1 GiB is drawn from its CPU pixels instead of the GPU. That fallback is not yet checked in a live GPU window
- [x] High DPI support — interface scale 100–200%
- [x] VSync configuration
- [x] Frame rate control
- [~] Memory management — undo history is capped at 512 MiB per document, and closed tabs share a 512 MiB budget with their pixels and history; the oldest go first. The software canvas keeps filtered layer cels within 256 MiB, and a sprite whose GPU textures would take more than 1 GiB is drawn from its CPU pixels
- [x] Background processing — saving a project, every image export, slice and palette files, and autosave recovery copies write on threads of their own; batch conversion runs on several threads. Only the small brush preset file is still written on the main thread
- [~] Multithreaded operations — batch conversion (`--convert`) runs files on several threads; the software canvas shades large views in bands of rows on several threads (about 5× faster for a 1500 × 1100 view on a 16-thread machine); image, sequence and layer exports composite their pictures on their own thread; the texture atlas is packed on its export thread; sprite sheets are packed on their export thread, or reuse the preview's sheet when it is current, and the blur, sharpen, outline, glow, drop shadow, desaturate and invert commands run on a worker thread when they cover at least 256 × 256 pixels, and their result goes in as one undo step, with other edits refused meanwhile; the other edits still run on the main thread

## 25. Advanced editing

- [x] Reference images — Layer › Import & Export › Import as Reference…; shown as a reference layer (see section 09)
- [x] Reference layers — see section 09
- [ ] Image tracing
- [x] Colour sampling
- [ ] Perspective guides
- [ ] Custom guides
- [ ] Custom grids
- [ ] Grid presets
- [ ] Pixel snapping
- [ ] Layer masks
- [ ] Clipping masks
- [ ] Alpha locking
- [x] Selection masks
- [x] Blend modes — see Layer blend modes
- [x] Layer compositing
- [ ] Frame compositing
- [ ] Colour indexing
- [ ] Palette remapping
- [ ] Animation tagging

## 26. Accessibility and customisation

- [x] UI scaling
- [~] Custom UI scale — 100%, 125%, 150% and 200%
- [ ] High contrast theme
- [x] Custom UI colours — custom themes
- [ ] Custom icon themes
- [ ] Custom cursor
- [x] Custom panel layouts
- [ ] Configurable shortcuts
- [ ] Keyboard navigation
- [ ] Screen reader labels where practical
- [ ] Localisation
- [ ] Multiple languages

## 27. Future / Sprixel exclusive features

- [ ] AI-assisted pixel art
- [ ] AI palette suggestions
- [ ] Automatic sprite cleanup
- [ ] Automatic pixel outline
- [ ] Automatic shading
- [ ] Animation interpolation assistance
- [ ] Sprite consistency checker
- [ ] Palette accessibility checker
- [ ] Sprite optimisation analyser
- [ ] Animation onion-skin comparison
- [ ] Procedural pixel patterns
- [ ] Procedural texture generation
- [ ] Custom shader effects
- [ ] Live game-engine preview
- [ ] Asset pipeline integration
- [ ] Project templates
- [ ] Built-in pixel art tutorials

## 28. Quality assurance

- [x] Unit tests
- [ ] Integration tests
- [ ] Renderer tests
- [x] File format tests
- [x] Animation tests
- [x] Undo/redo tests
- [ ] Memory leak checks
- [ ] Performance benchmarks
- [~] Cross-platform testing — CI builds and tests on Linux only
- [ ] Crash reporting
- [ ] Logging
- [ ] Diagnostic tools
