-*-coding:utf-8 -*-
Auto updated?
   Yes
File:
   TODO.md
Author:
   CreativeCodeCat [wayne6324@gmail.com]
Github:
   https://github.com/CreativeCodeCat/

Created:
   Wed 16 December 2026, 06:23:14 PM [GMT]
Modified:
   Wed 16 December 2026, 06:23:22 PM [GMT]

Description:
   <Todo>

Dependencies:
   <None>



/*
=========================================================
 SPRIXEL - MASTER FEATURE SPECIFICATION
 Version: 1.0
 Language: Rust
 UI: Custom wgpu-based desktop UI
 Target: Windows / Linux / macOS

 Inspiration: Aseprite
 Implementation: Independent clean-room implementation

 Status:
 [ ] Not implemented
 [~] In development
 [x] Implemented
=========================================================
*/


PROJECT Sprixel {

    VERSION = "0.1.0";
    ENGINE = "Rust";
    RENDERER = "Custom GPU Renderer";
    UI_FRAMEWORK = "Custom";
    TARGET = ["Windows", "Linux", "macOS"];

}


/*
=========================================================
 01. CORE APPLICATION
=========================================================
*/

FEATURES CoreApplication {

    [ ] Application window
    [ ] Custom title bar
    [ ] Custom menu bar
    [ ] Custom toolbar
    [ ] Custom status bar
    [ ] Dark theme
    [ ] Light theme
    [ ] Custom themes
    [ ] Configurable interface
    [ ] Dockable panels
    [ ] Resizable panels
    [ ] Floating panels
    [ ] Multiple document tabs
    [ ] Multiple editor windows
    [ ] Fullscreen mode
    [ ] Workspace layouts
    [ ] Save workspace layout
    [ ] Restore workspace layout
    [ ] Command search
    [ ] Context menus
    [ ] Tooltips
    [ ] Recent files
    [ ] Reopen closed documents
    [ ] Application preferences
    [ ] Autosave
    [ ] Crash recovery
    [ ] Session restoration

}


/*
=========================================================
 02. SPRITE / DOCUMENT MANAGEMENT
=========================================================
*/

FEATURES SpriteManagement {

    [ ] Create new sprite
    [ ] Open sprite
    [ ] Save sprite
    [ ] Save as
    [ ] Close sprite
    [ ] Duplicate sprite
    [ ] Sprite properties
    [ ] Sprite width
    [ ] Sprite height
    [ ] Custom canvas dimensions
    [ ] Resize canvas
    [ ] Resize sprite
    [ ] Crop sprite
    [ ] Trim transparent pixels
    [ ] Rotate canvas
    [ ] Flip canvas horizontally
    [ ] Flip canvas vertically
    [ ] Clear canvas
    [ ] Background colour
    [ ] Transparent background
    [ ] Canvas borders
    [ ] Canvas grid
    [ ] Pixel grid
    [ ] Custom grid size
    [ ] Grid snapping
    [ ] Guides
    [ ] Rulers
    [ ] Canvas centering
    [ ] Canvas navigation
    [ ] Canvas zoom
    [ ] Canvas pan
    [ ] Multiple canvas views

}


/*
=========================================================
 03. DRAWING TOOLS
=========================================================
*/

FEATURES DrawingTools {

    [ ] Pencil tool
    [ ] Pixel perfect pencil
    [ ] Eraser tool
    [ ] Brush tool
    [ ] Custom brushes
    [ ] Brush size
    [ ] Brush hardness
    [ ] Brush spacing
    [ ] Brush opacity
    [ ] Brush rotation
    [ ] Brush angle
    [ ] Brush preview
    [ ] Brush presets
    [ ] Brush import/export
    [ ] Pixel placement
    [ ] Line tool
    [ ] Rectangle tool
    [ ] Filled rectangle
    [ ] Ellipse tool
    [ ] Filled ellipse
    [ ] Polygon tool
    [ ] Curve tool
    [ ] Bezier tool
    [ ] Freehand tool
    [ ] Spray tool
    [ ] Airbrush tool
    [ ] Bucket fill
    [ ] Contiguous fill
    [ ] Global fill
    [ ] Gradient tool
    [ ] Eyedropper
    [ ] Colour replacement
    [ ] Outline tool
    [ ] Shading tool
    [ ] Blur tool
    [ ] Smudge tool
    [ ] Jumble tool
    [ ] Move tool
    [ ] Hand / pan tool
    [ ] Text tool

}


/*
=========================================================
 04. PIXEL ART SPECIAL TOOLS
=========================================================
*/

FEATURES PixelArtTools {

    [ ] Pixel perfect drawing
    [ ] Pixel alignment
    [ ] Pixel snapping
    [ ] Pixel-level editing
    [ ] Pixel connectivity detection
    [ ] Pixel cluster tools
    [ ] Dithering
    [ ] Dithering brushes
    [ ] Custom dithering patterns
    [ ] Shading ink
    [ ] Colour ramp shading
    [ ] Automatic outlines
    [ ] Inner outlines
    [ ] Outer outlines
    [ ] Contour detection
    [ ] Pixel art rotation (RotSprite-style)
    [ ] Wide pixel support
    [ ] Pixel scaling
    [ ] Nearest-neighbour interpolation
    [ ] Pixel art transformations
    [ ] Symmetry drawing
    [ ] Horizontal symmetry
    [ ] Vertical symmetry
    [ ] Four-way symmetry
    [ ] Custom symmetry axis

}


/*
=========================================================
 05. SELECTION TOOLS
=========================================================
*/

FEATURES SelectionTools {

    [ ] Rectangular marquee
    [ ] Elliptical marquee
    [ ] Freehand lasso
    [ ] Polygonal lasso
    [ ] Magic wand
    [ ] Colour-based selection
    [ ] Contiguous selection
    [ ] Non-contiguous selection
    [ ] Select all
    [ ] Deselect
    [ ] Invert selection
    [ ] Expand selection
    [ ] Contract selection
    [ ] Feather selection
    [ ] Selection masking
    [ ] Selection outline
    [ ] Move selection
    [ ] Copy selection
    [ ] Cut selection
    [ ] Paste selection
    [ ] Transform selection
    [ ] Rotate selection
    [ ] Flip selection
    [ ] Fill selection
    [ ] Stroke selection
    [ ] Selection to new layer

}


/*
=========================================================
 06. TRANSFORMATIONS
=========================================================
*/

FEATURES Transformations {

    [ ] Move pixels
    [ ] Move layers
    [ ] Scale pixels
    [ ] Free transform
    [ ] Rotate pixels
    [ ] Flip horizontal
    [ ] Flip vertical
    [ ] Skew
    [ ] Shear
    [ ] Perspective transform
    [ ] Resize canvas
    [ ] Resize sprite
    [ ] Rotate canvas
    [ ] Transform multiple cels
    [ ] Transform multiple frames
    [ ] Transform multiple layers
    [ ] Transform selection
    [ ] Nearest-neighbour scaling
    [ ] Smooth scaling
    [ ] RotSprite rotation

}


/*
=========================================================
 07. COLOUR MANAGEMENT
=========================================================
*/

FEATURES ColourManagement {

    [ ] Foreground colour
    [ ] Background colour
    [ ] Colour picker
    [ ] RGB colour mode
    [ ] RGBA colour mode
    [ ] Indexed colour mode
    [ ] Grayscale mode
    [ ] Alpha channel
    [ ] Alpha transparency
    [ ] Colour wheel
    [ ] Colour sliders
    [ ] Hex colour input
    [ ] HSV colour selection
    [ ] HSL colour selection
    [ ] Colour history
    [ ] Recent colours
    [ ] Colour harmonies
    [ ] Complementary colours
    [ ] Analogous colours
    [ ] Triadic colours
    [ ] Colour adjustment
    [ ] Brightness adjustment
    [ ] Contrast adjustment
    [ ] Hue adjustment
    [ ] Saturation adjustment
    [ ] Gamma adjustment
    [ ] Invert colours
    [ ] Desaturate
    [ ] Replace colour
    [ ] Colour profile support
    [ ] Colour profile conversion

}


/*
=========================================================
 08. PALETTE MANAGEMENT
=========================================================
*/

FEATURES PaletteManagement {

    [ ] Create palette
    [ ] Delete palette
    [ ] Rename palette
    [ ] Load palette
    [ ] Save palette
    [ ] Import palette
    [ ] Export palette
    [ ] Palette presets
    [ ] Palette editor
    [ ] Palette sorting
    [ ] Palette reordering
    [ ] Palette resizing
    [ ] Palette colour editing
    [ ] Palette colour replacement
    [ ] Palette transparency
    [ ] Palette locking
    [ ] Palette cycling
    [ ] Palette animation
    [ ] Colour ramps
    [ ] Colour grouping
    [ ] Palette history
    [ ] Automatic palette generation
    [ ] Extract palette from sprite
    [ ] Reduce colours
    [ ] Indexed palette support (up to 256 colours)

}


/*
=========================================================
 09. LAYERS
=========================================================
*/

FEATURES Layers {

    [ ] Create layer
    [ ] Delete layer
    [ ] Duplicate layer
    [ ] Rename layer
    [ ] Reorder layers
    [ ] Move layers
    [ ] Merge layers
    [ ] Flatten image
    [ ] Hide layer
    [ ] Show layer
    [ ] Lock layer
    [ ] Unlock layer
    [ ] Layer opacity
    [ ] Layer blend modes
    [ ] Layer properties
    [ ] Layer groups
    [ ] Nested layer groups
    [ ] Collapse groups
    [ ] Expand groups
    [ ] Reference layers
    [ ] Background layers
    [ ] Transparent layers
    [ ] Tilemap layers
    [ ] Layer visibility control
    [ ] Layer selection
    [ ] Layer duplication across frames
    [ ] Layer import/export
    [ ] Layer thumbnails

}


/*
=========================================================
 10. ANIMATION SYSTEM
=========================================================
*/

FEATURES Animation {

    [ ] Animation timeline
    [ ] Create frame
    [ ] Delete frame
    [ ] Duplicate frame
    [ ] Move frame
    [ ] Copy frame
    [ ] Paste frame
    [ ] Reverse frames
    [ ] Reorder frames
    [ ] Frame duration
    [ ] Frame rate
    [ ] Animation playback
    [ ] Play
    [ ] Pause
    [ ] Stop
    [ ] Loop playback
    [ ] Reverse playback
    [ ] Ping-pong playback
    [ ] Playback speed
    [ ] Animation preview
    [ ] Separate preview window
    [ ] Onion skinning
    [ ] Previous frame ghost
    [ ] Next frame ghost
    [ ] Onion skin opacity
    [ ] Onion skin colour
    [ ] Onion skin range
    [ ] Onion skin modes
    [ ] Red/blue onion skin
    [ ] Frame tags
    [ ] Animation sections
    [ ] Loop sections
    [ ] Linked cels
    [ ] Unlinked cels
    [ ] Copy cels
    [ ] Move cels
    [ ] Delete cels
    [ ] Duplicate cels
    [ ] Cel properties
    [ ] Cel opacity
    [ ] Cel positioning
    [ ] Cel linking
    [ ] Cel thumbnails
    [ ] Multiple animation sequences

}


/*
=========================================================
 11. TIMELINE
=========================================================
*/

FEATURES Timeline {

    [ ] Timeline panel
    [ ] Horizontal frame layout
    [ ] Vertical layer layout
    [ ] Frame numbers
    [ ] Layer names
    [ ] Cel thumbnails
    [ ] Timeline zoom
    [ ] Timeline scrolling
    [ ] Frame selection
    [ ] Layer selection
    [ ] Multi-frame selection
    [ ] Multi-layer selection
    [ ] Multi-cel selection
    [ ] Drag and drop frames
    [ ] Drag and drop cels
    [ ] Drag and drop layers
    [ ] Frame insertion
    [ ] Frame deletion
    [ ] Frame duplication
    [ ] Frame duration editing
    [ ] Tag editing
    [ ] Linked cel indicators
    [ ] Timeline visibility toggle
    [ ] Timeline context menu

}


/*
=========================================================
 12. TILEMAP EDITOR
=========================================================
*/

FEATURES Tilemap {

    [ ] Tilemap layers
    [ ] Tile palette
    [ ] Tile selection
    [ ] Tile placement
    [ ] Tile removal
    [ ] Tile editing
    [ ] Tile properties
    [ ] Tile size configuration
    [ ] Tile grid
    [ ] Tile snapping
    [ ] Tile flipping
    [ ] Tile rotation
    [ ] Tile collision metadata
    [ ] Tilemap painting
    [ ] Tilemap erasing
    [ ] Tilemap selection
    [ ] Tilemap transforms
    [ ] Tilemap export
    [ ] Tilemap import
    [ ] Tile atlas generation
    [ ] Repeating tile patterns

}


/*
=========================================================
 13. TILED DRAWING MODE
=========================================================
*/

FEATURES TiledMode {

    [ ] Horizontal tiling
    [ ] Vertical tiling
    [ ] Both-axis tiling
    [ ] 3x3 tiled preview
    [ ] Seamless texture preview
    [ ] Pattern editing
    [ ] Seamless brush strokes
    [ ] Tile boundary guides

}


/*
=========================================================
 14. SLICES AND SPRITE SHEETS
=========================================================
*/

FEATURES Slices {

    [ ] Create slice
    [ ] Delete slice
    [ ] Rename slice
    [ ] Move slice
    [ ] Resize slice
    [ ] Slice boundaries
    [ ] Slice metadata
    [ ] Slice pivot points
    [ ] Slice centre points
    [ ] Slice export
    [ ] Slice import
    [ ] Multiple slices
    [ ] Slice selection
    [ ] Slice properties

}

FEATURES SpriteSheets {

    [ ] Generate sprite sheet
    [ ] Horizontal sprite sheet
    [ ] Vertical sprite sheet
    [ ] Grid sprite sheet
    [ ] Packed sprite sheet
    [ ] Trim transparent pixels
    [ ] Padding configuration
    [ ] Spacing configuration
    [ ] Extrude borders
    [ ] Frame ordering
    [ ] Layer selection
    [ ] Tag selection
    [ ] Texture atlas generation
    [ ] JSON metadata export
    [ ] Sprite sheet preview

}


/*
=========================================================
 15. IMPORT AND EXPORT
=========================================================
*/

FEATURES FileFormats {

    [ ] Native Sprixel format (.sprixel)
    [ ] PNG
    [ ] GIF
    [ ] JPEG
    [ ] BMP
    [ ] TGA
    [ ] PCX
    [ ] FLI
    [ ] FLC
    [ ] Aseprite (.ase)
    [ ] Aseprite (.aseprite)
    [ ] Sprite sheet PNG
    [ ] PNG image sequences
    [ ] JSON metadata
    [ ] Palette formats
    [ ] Batch conversion
    [ ] Drag and drop import
    [ ] Import multiple images
    [ ] Import image sequences
    [ ] Export selected frames
    [ ] Export selected layers
    [ ] Export animations
    [ ] Export sprites
    [ ] Export sprite sheets

}


/*
=========================================================
 16. IMAGE EFFECTS
=========================================================
*/

FEATURES Effects {

    [ ] Brightness
    [ ] Contrast
    [ ] Hue
    [ ] Saturation
    [ ] Colour balance
    [ ] Gamma
    [ ] Invert
    [ ] Grayscale
    [ ] Posterize
    [ ] Colour quantization
    [ ] Blur
    [ ] Sharpen
    [ ] Outline
    [ ] Drop shadow
    [ ] Glow
    [ ] Gradient
    [ ] Pixelation
    [ ] Noise
    [ ] Dithering
    [ ] Convolution filters
    [ ] Custom effect pipeline
    [ ] Effect preview
    [ ] Non-destructive effects

}


/*
=========================================================
 17. HISTORY AND EDITING
=========================================================
*/

FEATURES History {

    [ ] Undo
    [ ] Redo
    [ ] Unlimited undo history
    [ ] Configurable history limit
    [ ] Non-linear undo
    [ ] Operation history
    [ ] History panel
    [ ] History snapshots
    [ ] Undo drawing strokes
    [ ] Undo transformations
    [ ] Undo layer changes
    [ ] Undo frame changes
    [ ] Undo palette changes
    [ ] Undo effects
    [ ] Transaction-based editing

}


/*
=========================================================
 18. TEXT AND TYPOGRAPHY
=========================================================
*/

FEATURES Text {

    [ ] Text tool
    [ ] Bitmap fonts
    [ ] Custom font import
    [ ] Font selection
    [ ] Font size
    [ ] Text alignment
    [ ] Text positioning
    [ ] Text colour
    [ ] Text rendering
    [ ] Convert text to pixels
    [ ] Pixel font preview

}


/*
=========================================================
 19. SCRIPTING AND EXTENSIONS
=========================================================
*/

FEATURES Scripting {

    [ ] Lua scripting
    [ ] Script manager
    [ ] Script execution
    [ ] Script editor
    [ ] Script API
    [ ] Document API
    [ ] Layer API
    [ ] Frame API
    [ ] Palette API
    [ ] Pixel API
    [ ] Selection API
    [ ] Animation API
    [ ] Custom commands
    [ ] Custom tools
    [ ] Custom effects
    [ ] Extension system
    [ ] Plugin manager
    [ ] Plugin settings
    [ ] Plugin permissions
    [ ] Plugin documentation

}


/*
=========================================================
 20. COMMAND LINE INTERFACE
=========================================================
*/

FEATURES CLI {

    [ ] Headless operation
    [ ] Open files
    [ ] Save files
    [ ] Export PNG
    [ ] Export GIF
    [ ] Export sprite sheets
    [ ] Export image sequences
    [ ] Batch conversion
    [ ] Batch resizing
    [ ] Batch processing
    [ ] Script execution
    [ ] Automation pipelines
    [ ] Command line arguments
    [ ] Exit codes
    [ ] Progress reporting

}


/*
=========================================================
 21. KEYBOARD AND WORKFLOW
=========================================================
*/

FEATURES Workflow {

    [ ] Keyboard shortcuts
    [ ] Custom shortcuts
    [ ] Shortcut profiles
    [ ] Mouse wheel configuration
    [ ] Mouse button configuration
    [ ] Tool hotkeys
    [ ] Quick tool switching
    [ ] Command palette
    [ ] Quick colour selection
    [ ] Recent tools
    [ ] Recent palettes
    [ ] Recent brushes
    [ ] Drag and drop
    [ ] Copy and paste
    [ ] Multiple documents
    [ ] Document tabs
    [ ] Tab navigation
    [ ] Quick preview
    [ ] Fullscreen canvas
    [ ] Workspace presets

}


/*
=========================================================
 22. TABLET AND INPUT SUPPORT
=========================================================
*/

FEATURES Input {

    [ ] Mouse input
    [ ] Keyboard input
    [ ] Pen tablet input
    [ ] Pressure sensitivity
    [ ] Pen tilt
    [ ] Pen rotation
    [ ] Stylus eraser
    [ ] Touch input
    [ ] Configurable input mappings
    [ ] Custom mouse bindings

}


/*
=========================================================
 23. DATA SAFETY
=========================================================
*/

FEATURES DataSafety {

    [ ] Autosave
    [ ] Recovery files
    [ ] Crash recovery
    [ ] Backup files
    [ ] Automatic backups
    [ ] Save confirmation
    [ ] Unsaved document indicators
    [ ] Safe file replacement
    [ ] Corrupt file detection
    [ ] File validation
    [ ] Recovery manager
    [ ] Recovery history

}


/*
=========================================================
 24. PERFORMANCE AND RENDERING
=========================================================
*/

FEATURES Rendering {

    [ ] Custom GPU renderer
    [ ] wgpu backend
    [ ] Hardware acceleration
    [ ] Software fallback
    [ ] Texture atlas rendering
    [ ] GPU canvas compositing
    [ ] GPU layer compositing
    [ ] GPU effects
    [ ] Dirty rectangle updates
    [ ] Partial canvas redraw
    [ ] Viewport culling
    [ ] Efficient pixel storage
    [ ] Large canvas support
    [ ] High DPI support
    [ ] VSync configuration
    [ ] Frame rate control
    [ ] Memory management
    [ ] Background processing
    [ ] Multithreaded operations

}


/*
=========================================================
 25. ADVANCED EDITING
=========================================================
*/

FEATURES AdvancedEditing {

    [ ] Reference images
    [ ] Reference layers
    [ ] Image tracing
    [ ] Colour sampling
    [ ] Perspective guides
    [ ] Custom guides
    [ ] Custom grids
    [ ] Grid presets
    [ ] Pixel snapping
    [ ] Layer masks
    [ ] Clipping masks
    [ ] Alpha locking
    [ ] Selection masks
    [ ] Blend modes
    [ ] Layer compositing
    [ ] Frame compositing
    [ ] Colour indexing
    [ ] Palette remapping
    [ ] Animation tagging

}


/*
=========================================================
 26. ACCESSIBILITY AND CUSTOMISATION
=========================================================
*/

FEATURES Accessibility {

    [ ] UI scaling
    [ ] Custom UI scale
    [ ] High contrast theme
    [ ] Custom UI colours
    [ ] Custom icon themes
    [ ] Custom cursor
    [ ] Custom panel layouts
    [ ] Configurable shortcuts
    [ ] Keyboard navigation
    [ ] Screen reader labels where practical
    [ ] Localisation
    [ ] Multiple languages

}


/*
=========================================================
 27. FUTURE / SPRIXEL EXCLUSIVE FEATURES
=========================================================
*/

FEATURES SprixelExclusive {

    [ ] AI-assisted pixel art
    [ ] AI palette suggestions
    [ ] Automatic sprite cleanup
    [ ] Automatic pixel outline
    [ ] Automatic shading
    [ ] Animation interpolation assistance
    [ ] Sprite consistency checker
    [ ] Palette accessibility checker
    [ ] Sprite optimisation analyser
    [ ] Animation onion-skin comparison
    [ ] Procedural pixel patterns
    [ ] Procedural texture generation
    [ ] Custom shader effects
    [ ] Live game-engine preview
    [ ] Asset pipeline integration
    [ ] Project templates
    [ ] Built-in pixel art tutorials

}


/*
=========================================================
 28. QUALITY ASSURANCE
=========================================================
*/

FEATURES QualityAssurance {

    [ ] Unit tests
    [ ] Integration tests
    [ ] Renderer tests
    [ ] File format tests
    [ ] Animation tests
    [ ] Undo/redo tests
    [ ] Memory leak checks
    [ ] Performance benchmarks
    [ ] Cross-platform testing
    [ ] Crash reporting
    [ ] Logging
    [ ] Diagnostic tools

}


/*
=========================================================
  END OF MASTER FEATURE SPECIFICATION
=========================================================
*/