//! Editor state and behaviour: commands, tools, undo history, selection,
//! clipboard, playback and the modal dialogs' logic.

use crate::core::{IRect, Rect, Rgba, CLEAR};
use crate::doc::{Frame, FrameMode, Guide, Image, Layer, Sprite};
use crate::formats;
use crate::palette::{hex, parse_hex, PalettePreset, Picker, DEFAULT_PALETTE};
use crate::platform::Chord;
use crate::platform::{self, Input, Key, WindowRequest};
use crate::selection::{Floating, SelOp};
use crate::sheet::{self, Sheet};
use crate::tools::{Drag, Tool};
use crate::ui::{Dock, PanelDrag, PanelKind, SplitDrag, Theme, WorkspaceLayout};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;

impl Document {
    /// Bytes of pixels and undo history this closed tab keeps. Pixels shared between states are counted once per tab.
    fn bytes(&self) -> usize {
        let pixels: usize = self.doc.frames.iter().flat_map(|f| &f.cels).map(|c| c.stored_bytes()).sum();
        pixels + self.history.bytes()
    }
}

/// An image export running on a thread of its own. `success` is the status line shown once it has written.
pub(crate) struct ExportJob {
    pub(crate) success: String,
    /// A file to open in the default app once the export has written it.
    pub(crate) open: Option<PathBuf>,
    pub(crate) done: Receiver<Result<(), String>>,
}

/// A project save running on a thread of its own. `done` yields the outcome once the file is written.
pub(crate) struct SaveJob {
    pub(crate) path: PathBuf,
    pub(crate) done: Receiver<Result<(), String>>,
}

pub const MAX_SIDE: usize = 2048;

/// The choices in the Preferences dialog that open a list.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PrefField {
    Theme,
    FileDialogs,
    InterfaceSize,
    FrameRate,
    MouseWheel,
    MiddleButton,
    RightButton,
    BackButton,
    ForwardButton,
    PenBarrel,
    PenBarrel2,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    /// Writes the slices as JSON.
    ExportSlices,
    /// Adds the slices of a JSON file written by ExportSlices.
    ImportSlices,
    /// Adds one frame for each image file chosen, after the current frame.
    ImportSequence,
    /// Writes a texture atlas of every slice in every frame, as a PNG with JSON beside it.
    ExportAtlas,
    /// Opens the properties of the selected slice.
    SliceProperties,
    /// Deletes the selected slice.
    SliceDelete,
    /// Makes a slice of the pixel selection's bounds.
    SliceFromSelection,
    New,
    Open,
    Save,
    SaveAs,
    ExportPng,
    /// Every frame as numbered image files, or only the selected frames when the flag is set.
    ExportSequence(bool),
    ExportSheet,
    ExportGif,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
    SelectContour,
    Deselect,
    /// Moves the selection (or its floating pixels) so its corner sits on the grid.
    AlignSelectionToGrid,
    /// Moves the current layer's contents to line an edge up with the layer below.
    AlignCel(crate::align::Edge),
    /// Selects everything not selected now.
    InvertSelection,
    /// Opens the dialog that grows the selection by some pixels.
    ExpandSelection,
    /// Opens the dialog that shrinks the selection by some pixels.
    ContractSelection,
    /// Paints the selected pixels with the primary colour.
    FillSelection,
    /// Paints a ring along the edge of the selection with the primary colour.
    StrokeSelection,
    /// Inverts the colours of the selected pixels, or of the whole cel with no selection.
    InvertColours,
    /// Turns the colours of the selected pixels to grey by their brightness.
    Desaturate,
    /// Sharpens the selected pixels, or the whole cel with no selection.
    Sharpen,
    /// Blurs the selected pixels, or the whole cel with no selection.
    Blur,
    /// Outlines the selected transparent edges with the primary colour, where they touch artwork.
    Outline,
    /// Adds a dark shadow one pixel down and right of the artwork.
    DropShadow,
    /// Adds a soft glow of the primary colour around the artwork.
    Glow,
    /// Asks for an amount, then adds grain to the selected pixels.
    Noise,
    /// Asks for the red, green and blue offsets, then adds them to the selected pixels.
    ColourBalance,
    /// Adds a filter to the end of the effect pipeline.
    PipelineAdd(crate::effects::Filter),
    /// Removes the last step of the effect pipeline.
    PipelineRemoveLast,
    /// Runs every step of the effect pipeline, in order, on the selection as one undo step.
    PipelineRun,
    /// Empties the effect pipeline.
    PipelineClear,
    /// Opens the dialog that lists the effect pipeline's steps.
    PipelineShow,
    /// Goes to a state in the undo history, on this branch or another.
    HistoryGoto(usize),
    /// Adds a filter to the current layer's effects, which are drawn over every frame of the layer.
    LayerEffectAdd(crate::effects::Filter),
    /// Removes the last of the current layer's effects.
    LayerEffectRemoveLast,
    /// Removes all of the current layer's effects, without changing its pixels.
    LayerEffectClear,
    /// Applies the current layer's effects to its pixels in every frame, and removes them.
    LayerEffectApply,
    /// Maps each colour's brightness onto a ramp from the primary colour to the secondary colour.
    GradientMap,
    /// Asks for a number of levels per channel, then dithers the selected pixels to them.
    Dither,
    /// Asks for a 3 by 3 kernel and a divisor, then convolves the selected pixels with it.
    Convolve,
    /// Asks for a block size, then pixelates the selected pixels by it.
    Pixelate,
    /// Turns every cel of every frame to grey, as one undo step.
    GrayscaleSprite,
    /// Asks how many colours the sprite should keep, then reduces it to that many.
    ReduceColours,
    /// Asks how many colours to take from the sprite into the palette.
    PaletteFromSprite,
    /// Turns the grayscale lock on or off.
    ToggleGrayscaleMode,
    /// Turns indexed colour mode on or off. Turning it on snaps every pixel to the palette.
    ToggleIndexed,
    /// Opens the dialog that replaces one exact colour with another.
    ReplaceColour,
    /// Opens the dialog that adjusts the colours of the selected pixels by an amount.
    AdjustColours(crate::adjust::Kind),
    FlipSelectionH,
    FlipSelectionV,
    RotateSelectionCw,
    RotateSelectionHalf,
    RotateSelectionCcw,
    /// Moves the selected pixels of this frame onto a new layer.
    SelectionToNewLayer,
    /// Changes the magic wand's tolerance by this many steps.
    AdjustWandTolerance(i32),
    ToggleWandGlobal,
    /// Opens the dialog that softens the selection's edge by some pixels.
    FeatherSelection,
    /// Opens the dialog that scales the selected pixels to a typed size.
    ScaleSelection,
    /// Like ScaleSelection, but blends the edges (bilinear) instead of keeping them hard.
    SmoothScaleSelection,
    /// Opens the dialog that turns the selected pixels by an angle.
    RotateSelectionByAngle,
    /// Shows handles on the selection to scale and turn it; Enter applies, Esc cancels.
    FreeTransform,
    /// Opens the dialog that scales and turns the selected pixels from typed values.
    FreeTransformValues,
    /// Shows handles on the selection's corners to warp it; Enter applies, Esc cancels.
    PerspectiveSelection,
    /// Opens the dialog that warps the selected pixels by four typed corners.
    PerspectiveValues,
    /// Chooses which cels flips and turns apply to.
    SetTransformScope(TransformScope),
    CanvasSize,
    ResizeSprite,
    CropSprite,
    TrimSprite,
    ClearCanvas,
    FlipH,
    FlipV,
    RotateCw,
    RotateCcw,
    /// Turns every cel upside down (two flips, with no blending).
    Rotate180,
    /// Opens the skew or shear dialog. `vertical` slants columns, `centred` keeps the middle still.
    SlantDialog {
        vertical: bool,
        centred: bool,
    },
    /// Opens the dialog that asks for an angle and rotates every cel by it.
    RotateAngle,
    LayerNew,
    /// Adds a layer at the root, above the outermost folder the current layer is in.
    LayerNewOutside,
    /// Adds a folder above the current layer, at its depth.
    LayerNewFolder,
    LayerDuplicate,
    /// Copies the current layer (a folder with everything inside it) to the layer clipboard.
    LayerCopy,
    /// Pastes the layer clipboard above the current layer, in this sprite or another tab.
    LayerPaste,
    /// Asks for a PNG, .sprixel or Aseprite file and adds its layers above the current one.
    LayerImport,
    /// Asks for a PNG and adds it above the current layer as a reference layer.
    LayerImportReference,
    /// Imports a PNG sheet of tiles into the tileset.
    LayerImportTileset,
    /// Exports the tileset as an atlas and the tilemap layers as JSON.
    LayerExportTilemap,
    /// Fills the current frame's cells of the current tilemap layer with the chosen tile.
    TileFill,
    /// Flips or turns the block of cells under the selection on the current tilemap layer.
    TilemapFlipX,
    TilemapFlipY,
    TilemapTurn,
    /// Saves the current layer's cel in the current frame as a PNG.
    LayerExport,
    /// Saves the cel of each selected layer in the current frame as an image, one file per layer.
    LayerExportSelected,
    LayerDelete,
    /// Opens or closes a folder's list of layers.
    LayerCollapse(usize),
    LayerRename,
    LayerUp,
    LayerDown,
    LayerToggle(usize),
    LayerMergeDown,
    /// Sets the current layer's blend mode.
    LayerBlend(crate::core::BlendMode),
    /// Flattens every layer into one, keeping what the visible layers show.
    LayerFlatten,
    LayerSelect(usize),
    /// Hides or shows a layer in the current frame only.
    FrameLayerToggle(usize, usize),
    /// Locks or unlocks a layer, so it can't be painted on.
    LayerLockToggle(usize),
    /// Puts a layer in or out of the onion skin.
    LayerOnionToggle(usize),
    /// Makes the current layer a reference layer, or an ordinary one again.
    LayerReferenceToggle,
    /// Makes the current layer the background layer, or an ordinary one again.
    LayerBackgroundToggle,
    /// Asks for a tile size, then makes the current layer a tilemap.
    LayerToTilemap,
    /// Makes the current tilemap layer an ordinary layer, keeping its pixels.
    LayerToPixels,
    /// Drops the tiles no cell uses from the tileset.
    RemoveUnusedTiles,
    /// Flips the chosen tile left to right, or top to bottom, or turns it a quarter clockwise.
    TileFlipX,
    TileFlipY,
    TileRotate,
    /// Sets how a layer's frames are continued.
    LayerModeSet(usize, FrameMode),
    /// Selects the frames from the anchor to this one (Shift-click).
    FrameExtend(usize),
    /// Adds a frame to the selection, or takes it out again (Ctrl-click).
    FramePick(usize),
    /// Adds a layer to the selection, or takes it out again (Ctrl-click in the Layers panel).
    LayerPick(usize),
    /// Adds the cel of layer `.1` in frame `.0` to the picked cels, or takes it out (Ctrl-click in the grid).
    CelPick(usize, usize),
    /// Continues the selected frames for each layer, by the layer's mode.
    ContinueFrames,
    FrameNew,
    FrameDuplicate,
    /// Copies the current frame, with every layer's cel, to the frame clipboard.
    FrameCopy,
    /// Pastes the frame clipboard as a new frame after the current one.
    FramePaste,
    /// Cel commands, on the selected frames of the current layer. See `timeline.rs`.
    CelLink,
    CelUnlink,
    CelCopy,
    CelPaste,
    CelDuplicate,
    CelDelete,
    /// Moves the selected cels one frame later, or earlier, within their animation.
    CelMoveLater,
    CelMoveEarlier,
    /// Opens the Cel Properties dialog: the opacity of the selected cels, and a move of the current one.
    CelProperties,
    /// Starts a new animation section at the current frame, or joins the current section to the one before.
    AnimationSplit,
    AnimationJoin,
    /// Sets the colour of tag `i`, or None for the default.
    TagColour(usize, Option<u8>),
    /// Reverses the order of the selected frames, within one animation.
    FrameReverse,
    FrameDelete,
    FramePrev,
    FrameNext,
    FrameFirst,
    FrameLast,
    FrameSelect(usize),
    /// Adds a tag over the selected frames.
    TagAdd,
    /// Selects the frames of a tag, and makes it the one playback plays.
    TagSelect(usize),
    /// Selects a tag's frames and plays them.
    TagPlay(usize),
    TagRename(usize),
    TagDelete(usize),
    /// Sets how the tag at this index plays: forwards, backwards or ping-pong.
    SetTagDirection(usize, crate::doc::TagDirection),
    PlayToggle,
    /// Stops the Frames playback and returns to the frame it started from.
    PlayStop,
    /// Sets how the whole animation plays when no tag is playing.
    SetPlayMode(crate::doc::TagDirection),
    /// Plays or pauses the Preview on its own, without moving the Frames.
    PreviewPlayToggle,
    LoopToggle,
    FrameDuration,
    /// Sets the frames per second of the selected frames, which sets each one's duration.
    FrameRate,
    /// Opens the dialog for the playback speed.
    PlaySpeed,
    SetDuration(u32),
    ZoomIn,
    ZoomOut,
    ZoomFit,
    ZoomActual,
    SetZoom(f32),
    /// Sets the display pixel aspect ratio (1, 2 or 3 times as wide as tall).
    SetPixelAspect(u32),
    SetUiScale(f32),
    SetTheme(usize),
    /// Opens the list of one Preferences choice, or closes the open list when None.
    OpenPrefMenu(Option<PrefField>),
    Preferences,
    /// Opens the onion skin settings dialog.
    OnionSkinSettings,
    ToggleRestoreSession,
    ResetLayout,
    SaveLayout,
    UseLayout(usize),
    DeleteLayout,
    CommandSearch,
    CloseTab,
    CloseTabAt(usize),
    ReopenClosed,
    RecoveryManager,
    SwitchTab(usize),
    NextTab,
    PrevTab,
    DuplicateSprite,
    ToggleFullscreen,
    ToggleMaximize,
    Minimize,
    ToggleTitleBar,
    /// Float a docked panel, or dock a floating one in the right column.
    TogglePanelFloat(PanelKind),
    TogglePanelVisible(PanelKind),
    NewWindow,
    /// Opens the Preview in a window of its own, which plays the sprite of this window.
    PreviewWindow,
    ToggleGrid,
    /// Shows or hides the edges of tilemap cells.
    ToggleTileGrid,
    /// Opens the dialog that cuts every tilemap layer at a new tile size.
    TileSize,
    RepeatCells,
    ToggleSnapGrid,
    /// Turns tiled drawing on for one axis or both, or off again when that one is already on.
    SetTiling(Tiling),
    ToggleTilePreview,
    ToggleSplitView,
    ToggleRulers,
    ClearGuides,
    GridSize,
    SpriteProperties,
    /// Shows the current layer's properties, with its name and opacity to edit.
    LayerProperties,
    BackgroundColour,
    ToggleTransparent,
    ToggleOnion,
    ToggleOnionCurrentOnly,
    /// Moves the onion skin to its next mode: normal, red/blue, then merged.
    CycleOnionMode,
    ToggleOnionInFront,
    AdjustOnionBefore(i32),
    AdjustOnionAfter(i32),
    /// Moves the onion skin opacity one step up or down, to the next multiple of `ONION_OPACITY_STEP`.
    AdjustOnionOpacity(i32),
    /// Puts the onion skin settings back to their first values: one frame each side, at 50%, untinted.
    OnionReset,
    /// Opens the dialog for the onion skin's tint colour.
    OnionColour,
    Shortcuts,
    About,
    OpenDocs,
    OpenWebsite,
    OpenIssues,
    CheckForUpdates,
    /// Opens the download page of the newer release the last check found.
    OpenRelease,
    SetCheckUpdates(bool),
    /// Waits for the display's refresh when presenting (VSync).
    SetVsync(bool),
    /// Frames drawn per second; 0 for unlimited.
    SetFrameRate(u32),
    SetTool(Tool),
    SwapColors,
    BrushSmaller,
    BrushBigger,
    AdjustBrush(crate::brushes::BrushField, i32),
    ApplyBrushPreset(usize),
    SaveBrushPreset,
    DeleteBrushPreset,
    ClearBrushTip,
    ImportBrushTip,
    ExportBrushPresets,
    ImportBrushPresets,
    AdjustDither(i32),
    ImportDitherPattern,
    ResetDitherPattern,
    ToggleFillDiagonal,
    /// Turns ramp shading on or off for the Shading tool.
    ToggleShadeInk,
    /// Opens the dialog that sets the manual shading ramp.
    EditShadeRamp,
    AdjustMirrorAxisX(i32),
    AdjustMirrorAxisY(i32),
    ResetMirrorAxes,
    ToggleOutlineInner,
    ToggleMirrorX,
    ToggleMirrorY,
    ToggleFilled,
    TogglePixelPerfect,
    TextSmaller,
    TextBigger,
    ToggleTextBackground,
    /// Index 0 is the built-in pixel font; index i is `fonts.files[i - 1]`.
    SetTextFont(usize),
    /// Runs the script at this place in the scripts folder's list.
    RunScript(usize),
    /// Asks for a Lua script file and runs it.
    RunScriptFile,
    /// Runs the last script run again.
    RunLastScript,
    /// Opens the scripts folder in the file manager, making it first if need be.
    OpenScriptsFolder,
    /// Hides or shows everything but the canvas.
    ToggleCanvasOnly,
    /// Puts every shortcut back to its built-in one.
    ResetShortcuts,
    /// Opens the dialog that lists the commands whose shortcuts can be changed.
    ChangeShortcuts,
    /// Starts changing the shortcut of rebindable command number `i` in `REBINDABLE`: the next key press is it.
    ShortcutChange(usize),
    /// Asks for a name and saves the current shortcuts as a profile.
    SaveShortcutProfile,
    /// Uses the saved shortcut profile at this index in the list.
    UseShortcutProfile(usize),
    /// Deletes the saved shortcut profile at this index in the list.
    DeleteShortcutProfile(usize),
    /// Goes back to the tool used before this one.
    PreviousTool,
    /// Sets whether the mouse wheel scrolls (true) or zooms (false).
    SetWheelScrolls(bool),
    /// Sets whether dialogs are Sprixel's own file selector (true) or the system's (false).
    SetFileDialogs(bool),
    SetPressureSize(bool),
    SetPenNibAngle(bool),
    /// Sets what the middle and right mouse buttons do on the canvas.
    SetMiddleButton(crate::tools::ButtonAction),
    SetBackButton(crate::tools::ButtonAction),
    SetForwardButton(crate::tools::ButtonAction),
    SetSideButtons(bool),
    SetRightButton(crate::tools::ButtonAction),
    /// What the pen's barrel button does with the tip on the canvas (see Preferences).
    SetPenBarrel(crate::tools::ButtonAction),
    /// What the pen's second barrel button does with the tip on the canvas.
    SetPenBarrel2(crate::tools::ButtonAction),
    /// Makes a new script in the scripts folder and opens it in the system's text editor.
    NewScript,
    /// Opens the last script run in the system's text editor.
    EditLastScript,
    /// Turns a plugin on or off.
    PluginToggle(usize),
    /// Finds the plugins in the plugins folder again.
    PluginReload,
    /// Opens the plugins folder in the file manager, making it first if need be.
    OpenPluginsFolder,
    /// Opens a plugin's settings dialog.
    PluginSettings(usize),
    /// Opens a plugin's README.
    PluginDocs(usize),
    /// Runs a plugin's command: (plugin, command).
    PluginCommand(usize, usize),
    /// Applies a plugin's effect to the selection: (plugin, effect).
    PluginEffect(usize, usize),
    /// Chooses a plugin's tool for the canvas: (plugin, tool).
    PluginTool(usize, usize),
    /// Asks for a TrueType, OpenType or BDF font file, copies it into Sprixel's font folder and uses it.
    ImportFont,
    /// Sets how text sits on the point it is placed at, and restyles the text being typed.
    SetTextAlign(crate::tools::TextAlign),
    ToggleContiguous,
    PaletteAdd,
    /// Adds the colours of a harmony for the primary colour to the palette.
    PaletteHarmony(crate::palette::Harmony),
    /// Asks how many steps to put in a ramp from the primary to the secondary colour.
    PaletteRamp,
    /// Asks how many swatches the palette should have.
    PaletteResize,
    PaletteRemove,
    /// Copies the selected palette colour to the palette clipboard.
    PaletteCopy,
    /// Pastes the palette clipboard colour as a new swatch after the selected one.
    PalettePaste,
    /// Changes the selected swatch to the primary colour, and every pixel of that swatch's colour in
    /// the sprite to match.
    PaletteReplace,
    PaletteEdit,
    PaletteReset,
    /// The swatch at this index was dropped on the canvas at this sprite pixel: every pixel of that
    /// pixel's colour (in the selection, if there is one) takes the swatch's colour, as one undo step.
    PaletteDropOnCanvas(usize, i32, i32),
    /// Moves the palette colour at the first index to the second index.
    PaletteMove(usize, usize),
    /// Sorts the palette by hue or by lightness.
    PaletteSort(crate::palette::SortBy),
    SetDefaultPalette,
    ResetDefaultPalette,
    /// Replaces the palette with the built-in preset at this index.
    PalettePreset(usize),
    PaletteImport,
    PaletteExport,
    /// Asks for the name of a new palette section that starts at the selected swatch.
    PaletteSectionNew,
    /// Asks for a new name for the section that holds the selected swatch.
    PaletteSectionRename,
    /// Removes the section that holds the selected swatch, so its colours join the section before it.
    PaletteSectionRemove,
    /// Removes every palette section.
    PaletteSectionClear,
    /// Brings back the palette at this index in the history.
    PaletteHistory(usize),
    /// Asks for the swatches and speed of a new colour cycle.
    PaletteCycleAdd,
    /// Removes the colour cycle at this index.
    PaletteCycleRemove(usize),
    /// Starts or stops the colour cycles in the Preview panel.
    ToggleCyclesPlaying,
    /// Asks for the colour the selected swatch shows on the current frame.
    FrameRecolour,
    /// Removes the current frame's recolours.
    FrameRecolourClear,
    /// Asks for a new name for the saved palette at this index in the presets.
    PresetRename(usize),
    /// Asks to delete the saved palette at this index in the presets.
    PresetDelete(usize),
    /// Asks for a name, then saves the palette as a new preset in the user's palette folder.
    PaletteSaveAsPreset,
    /// Locks or unlocks the palette for this session, so its colours cannot be changed.
    TogglePaletteLock,
    Nudge(i32, i32),
    OpenRecent(usize),
    ClearRecent,
    /// A layer or folder dropped before the index in the second field, at the depth in the third (see
    /// `Sprite::insertion`).
    LayerDrop(usize, usize, u8),
    FrameMove(usize, usize),
}

/// A section name: trimmed, not empty, and at most 40 characters.
pub fn section_name(raw: &str) -> Result<String, String> {
    let t = raw.trim();
    if t.is_empty() {
        Err("Give the section a name".into())
    } else if t.chars().count() > 40 {
        Err("Section names are at most 40 characters".into())
    } else {
        Ok(t.to_string())
    }
}

/// How many replaced palettes the history keeps.
const PALETTE_HISTORY_MAX: usize = 10;

/// A picture as one frame of a `w` × `h` sprite: shrunk to fit if it is bigger, and centred on a clear cel.
fn fit_to_sprite(img: &Image, w: usize, h: usize) -> Image {
    let fitted;
    let img = if img.w > w || img.h > h {
        let s = (w as f64 / img.w as f64).min(h as f64 / img.h as f64);
        let nw = ((img.w as f64 * s).round() as usize).clamp(1, w);
        let nh = ((img.h as f64 * s).round() as usize).clamp(1, h);
        fitted = img.shrunk(nw, nh);
        &fitted
    } else {
        img
    };
    let mut cel = Image::new(w, h);
    cel.stamp(img, (w as i32 - img.w as i32) / 2, (h as i32 - img.h as i32) / 2);
    cel
}

/// The filters of the image export dialogs. The extension chosen decides the format.
const IMAGE_FILTERS: &[(&str, &[&str])] = &[
    ("PNG image", &["png"]),
    ("BMP image", &["bmp"]),
    ("TGA image", &["tga"]),
    ("JPEG image", &["jpg", "jpeg"]),
    ("PCX image", &["pcx"]),
];

/// The status shown when a locked palette refuses a change.
/// The in-repository documentation, opened by Help › Documentation.
pub const DOCS_URL: &str = "https://sprixel.org/docs/";
/// The project website, opened by Help › Sprixel Website.
pub const WEBSITE_URL: &str = "https://sprixel.org/";
/// The GitHub issue tracker, opened by Help › Report an Issue.
pub const ISSUES_URL: &str = "https://github.com/Sprixel-Org/Sprixel/issues";

pub const PALETTE_LOCKED_MSG: &str = "The palette is locked (Palette ▾ › Lock Palette unlocks it)";

/// What a file dialog is open for. Its path is dealt with when the dialog closes (see `dialog_done`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DialogFor {
    Open,
    /// Save As; `then` runs once the sprite is saved (closing a tab or quitting, for example).
    Save {
        then: Option<Pending>,
    },
    ExportPng,
    /// Numbered image files of every frame, or of the selected frames when the flag is set.
    ExportSequence(bool),
    ExportSheet,
    ExportLayer,
    /// The cels of the selected layers, one image file each.
    ExportLayers,
    /// An animated GIF at this scale.
    ExportGif(usize),
    ImportPalette,
    ImportFont,
    RunScript,
    ExportPalette,
    ImportLayers,
    /// A PNG sheet of tiles, to cut into the tileset.
    ImportTileset,
    /// The tileset as a PNG atlas, and the tilemap layers as JSON.
    ExportTilemap,
    ExportSlices,
    ImportSlices,
    /// One frame per image file, after the current frame (see `import_sequence`).
    ImportSequence,
    ExportAtlas,
    /// A PNG to add as a reference layer.
    ImportReference,
    ImportDither,
    ImportBrushTip,
    ExportBrushPresets,
    ImportBrushPresets,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pending {
    New,
    Open,
    OpenRecent(usize),
    CloseTab,
    Quit,
    /// Rebindable command `target` asked for the shortcut `chord`, which command `other` has. Accepting gives it
    /// to `target` and clears `other`'s shortcut.
    ReassignShortcut {
        target: usize,
        other: usize,
        chord: Chord,
    },
}

/// Which cels the flips and turns change: the whole sprite by default, or part of it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TransformScope {
    Sprite,
    Layer,
    Frame,
    Frames,
    Cel,
}

impl TransformScope {
    /// Whether the cel at `frame` and `layer` is changed, given the current frame and layer and
    /// the selected frames.
    pub fn covers(self, frame: usize, layer: usize, current: (usize, usize), frames: &std::ops::Range<usize>) -> bool {
        match self {
            TransformScope::Sprite => true,
            TransformScope::Layer => layer == current.1,
            TransformScope::Frame => frame == current.0,
            TransformScope::Frames => frames.contains(&frame),
            TransformScope::Cel => (frame, layer) == current,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum ModalKind {
    /// Sprixel's own file selector (see `platform::FileSelector`); its name field, in a save, is field 0.
    FileSelector,
    /// The amount dialog for a colour adjustment.
    AdjustColours(crate::adjust::Kind),
    /// The tile width and height for a sheet being imported as a tileset.
    TilesetSize,
    /// The name and solid flag of tile `.0`.
    TileProperties(u32),
    /// The properties of slice `i`: name, rectangle, pivot and centre.
    SliceProperties(usize),
    /// The name, and the first and last frame, of frame tag `i`.
    TagProperties(usize),
    /// The opacity of the selected cels, and the move of the current cel, in pixels.
    CelProperties,
    /// Two hex fields, From and To: exact matches of From become To.
    ReplaceColour,
    /// The number of colours to reduce the sprite to.
    ReduceColours,
    /// The number of colours to take from the sprite into the palette.
    PaletteFromSprite,
    /// The name for a palette saved as a preset.
    SavePalette,
    /// The new name for the saved palette at this index in the presets.
    RenamePreset(usize),
    /// Confirms deleting the saved palette at this index in the presets.
    DeletePreset(usize),
    /// Confirms deleting the folder at this index, and the layers inside it.
    DeleteFolder(usize),
    /// The playback speed as a percentage of the frames' own durations.
    PlaySpeed,
    /// The colour the onion skin frames are tinted, as #RRGGBB, or natural.
    OnionColour,
    /// The frames per second for the selected frames.
    FrameRate,
    /// The name for a new palette section.
    PaletteSectionNew,
    /// The new name for the palette section at this index.
    PaletteSectionRename(usize),
    /// The first and last swatch and the speed of a new colour cycle.
    PaletteCycle,
    /// The colour the swatch at this index shows on the current frame.
    FrameRecolour(usize),
    /// The number of steps in a ramp from the primary to the secondary colour.
    PaletteRamp,
    /// The number of swatches the palette should have.
    PaletteResize,
    NewSprite,
    CanvasSize,
    ResizeSprite,
    GridSize,
    SpriteProperties,
    /// The name and opacity of the layer at this index, with a summary of the rest.
    LayerProperties(usize),
    /// The tile size for making the layer at this index a tilemap.
    TilemapSize(usize),
    /// The tile size every tilemap layer is cut at again.
    TileSize,
    RepeatCells,
    Background,
    Rename,
    Duration,
    EditColor(usize),
    GifScale,
    Confirm(Pending),
    /// Offer to restore work found in the recovery files.
    Recover,
    RecoveryManager(Vec<crate::settings::RecoveryEntry>),
    DeleteRecovery(crate::settings::RecoveryEntry),
    Preferences,
    /// The onion skin settings, from the Frames header.
    OnionSkin,
    /// The sprite sheet export options, with a preview.
    SheetExport,
    /// The manual shading ramp: colours in order, lightest last.
    ShadeRamp,
    /// Grows the selection by some pixels, or shrinks it when `contract` is set.
    GrowSelection {
        contract: bool,
    },
    /// Softens the selection's edge by some pixels.
    FeatherSelection,
    /// Scales the selected pixels to a width and height (smoothly when `smooth` is set).
    ScaleSelection {
        smooth: bool,
    },
    /// Turns the selected pixels by an angle, in degrees clockwise.
    RotateSelection,
    /// Scales and turns the selected pixels together.
    FreeTransform,
    /// The four corners the selected pixels are warped onto, as `x,y` pairs.
    Perspective,
    /// Rotate the whole sprite by an angle in degrees.
    RotateAngle,
    /// Asks for a block size, then pixelates the selected pixels by it.
    Pixelate,
    Noise,
    ColourBalance,
    Dither,
    Convolve,
    /// The settings of the plugin at this index.
    PluginSettings(usize),
    /// The name of a shortcut profile to save.
    SaveShortcutProfile,
    /// Lists the effect pipeline's steps; Run applies them.
    Pipeline,
    /// Skew (`centred` false) or shear (`centred` true) the whole sprite by whole pixels.
    Slant {
        vertical: bool,
        centred: bool,
    },
    SaveLayout,
    /// Find and run any menu command by name (the UI runs the choice).
    CommandSearch,
    Shortcuts,
    /// Lists the rebindable commands; a click on one starts changing its shortcut.
    ChangeShortcuts,
    About,
}

/// The values of the slice properties dialog: name, rectangle, pivot and centre. A blank pivot or centre is
/// not set; each present point needs both its X and Y.
/// A slice's name, rectangle, pivot and centre, as the properties dialog gives them.
type SliceValues = (String, IRect, Option<(i32, i32)>, Option<(i32, i32)>);

fn slice_fields(fields: &[String]) -> Result<SliceValues, String> {
    let whole = |k: usize| {
        fields[k]
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|v| *v >= 0)
            .ok_or_else(|| "Position and size must be whole numbers, not negative".to_string())
    };
    let point = |a: usize, b: usize| -> Result<Option<(i32, i32)>, String> {
        match (fields[a].trim().is_empty(), fields[b].trim().is_empty()) {
            (true, true) => Ok(None),
            (false, false) => Ok(Some((whole(a)?, whole(b)?))),
            _ => Err("A pivot or centre needs both its X and Y".into()),
        }
    };
    let name = crate::doc::clean_slice_name(&fields[0])?;
    let rect = IRect::new(whole(1)?, whole(2)?, whole(3)?, whole(4)?);
    Ok((name, rect, point(5, 6)?, point(7, 8)?))
}

pub struct Modal {
    pub kind: ModalKind,
    pub fields: Vec<String>,
    pub focus: usize,
    pub error: Option<String>,
    /// The focused field's text is selected: typing replaces it.
    pub fresh: bool,
    /// HSV picker state for the Edit Colour dialog.
    pub picker: Option<Picker>,
    /// Highlighted row in a list (command search).
    pub choice: usize,
    /// Where the text caret is in the focused field, in characters.
    pub caret: usize,
    /// The other end of the selection from `caret`, in characters. Equal to `caret` when nothing is selected.
    pub anchor: usize,
    /// The mouse is selecting text in the focused field.
    pub dragging: bool,
    /// First row shown of a list too long for the dialog.
    pub scroll: usize,
}

impl Modal {
    pub(crate) fn new(kind: ModalKind, fields: Vec<String>) -> Self {
        Self {
            kind,
            fields,
            focus: 0,
            error: None,
            fresh: true,
            picker: None,
            choice: 0,
            caret: 0,
            anchor: 0,
            dragging: false,
            scroll: 0,
        }
    }

    /// Length of the focused field, in characters.
    fn focused_len(&self) -> usize {
        self.fields.get(self.focus).map_or(0, |f| f.chars().count())
    }

    /// Where the caret is: at the end of the field while all of it is selected.
    pub fn caret_pos(&self) -> usize {
        if self.fresh {
            self.focused_len()
        } else {
            self.caret.min(self.focused_len())
        }
    }

    /// The selected characters of the focused field, as a range. All of the field when it is `fresh`.
    pub fn selection(&self) -> (usize, usize) {
        let n = self.focused_len();
        if self.fresh {
            return (0, n);
        }
        let (a, b) = (self.anchor.min(n), self.caret.min(n));
        (a.min(b), a.max(b))
    }

    /// Puts the caret at `pos` in the focused field, with nothing selected.
    pub fn place(&mut self, pos: usize) {
        let p = pos.min(self.focused_len());
        self.fresh = false;
        self.caret = p;
        self.anchor = p;
    }

    /// Moves the caret to `pos`, extending the selection from where it was if `extend` is set.
    pub fn move_caret(&mut self, pos: usize, extend: bool) {
        let p = pos.min(self.focused_len());
        let anchor = if extend { self.anchor.min(self.focused_len()) } else { p };
        self.fresh = false;
        self.caret = p;
        self.anchor = anchor;
    }

    /// Selects the whole focused field.
    pub fn select_all(&mut self) {
        self.fresh = true;
    }

    /// Removes the selected characters, leaving the caret where they were. Returns that position.
    fn delete_selection(&mut self) -> usize {
        let (a, b) = self.selection();
        if a < b {
            if let Some(f) = self.fields.get_mut(self.focus) {
                *f = f.chars().enumerate().filter(|(i, _)| *i < a || *i >= b).map(|(_, c)| c).collect();
            }
        }
        self.place(a);
        a
    }

    /// Types `ch` at the caret, replacing any selection. Fields hold at most 40 characters.
    fn type_char(&mut self, ch: char) {
        let at = self.delete_selection();
        if let Some(f) = self.fields.get_mut(self.focus) {
            if f.chars().count() < 40 {
                let mut chars: Vec<char> = f.chars().collect();
                chars.insert(at, ch);
                *f = chars.into_iter().collect();
                self.place(at + 1);
            }
        }
    }

    /// Backspace: removes the selection, or the character before the caret.
    fn backspace(&mut self) {
        if self.selection().0 < self.selection().1 {
            self.delete_selection();
        } else {
            let at = self.caret_pos();
            if at > 0 {
                if let Some(f) = self.fields.get_mut(self.focus) {
                    let mut chars: Vec<char> = f.chars().collect();
                    chars.remove(at - 1);
                    *f = chars.into_iter().collect();
                }
                self.place(at - 1);
            }
        }
    }

    /// Delete: removes the selection, or the character after the caret.
    fn delete_forward(&mut self) {
        if self.selection().0 < self.selection().1 {
            self.delete_selection();
        } else {
            let at = self.caret_pos();
            if let Some(f) = self.fields.get_mut(self.focus) {
                if at < f.chars().count() {
                    let mut chars: Vec<char> = f.chars().collect();
                    chars.remove(at);
                    *f = chars.into_iter().collect();
                }
            }
            self.place(at);
        }
    }
    pub fn numeric(&self) -> bool {
        matches!(
            self.kind,
            ModalKind::NewSprite
                | ModalKind::CanvasSize
                | ModalKind::ResizeSprite
                | ModalKind::GridSize
                | ModalKind::GrowSelection { .. }
                | ModalKind::FeatherSelection
                | ModalKind::RotateSelection
                | ModalKind::RotateAngle
                | ModalKind::Pixelate
                | ModalKind::Noise
                | ModalKind::ColourBalance
                | ModalKind::Dither
                | ModalKind::Convolve
                | ModalKind::Duration
                | ModalKind::FrameRate
                | ModalKind::PlaySpeed
                | ModalKind::GifScale
                | ModalKind::TilesetSize
                | ModalKind::TileProperties(_)
                | ModalKind::TileSize
                | ModalKind::RepeatCells
                | ModalKind::SliceProperties(_)
                | ModalKind::Preferences
                | ModalKind::AdjustColours(_)
        )
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PopupKind {
    Menu(usize),
    /// The Panels submenu of the View menu.
    Panels,
    /// Adding colours to the palette, under Palette ▾.
    PaletteAddColours,
    /// Changing the selected swatch, under Palette ▾.
    PaletteSwatch,
    /// Sorting the palette, under Palette ▾.
    /// Sorting, resizing and sectioning the palette.
    PaletteArrange,
    /// Importing and exporting palettes, and making one from the sprite.
    PaletteFiles,
    /// The palettes that were replaced in this session, newest first.
    PaletteHistory,
    /// Palette animation: the colour cycles and the current frame's recolours.
    PaletteAnimation,
    /// Resetting the palette and its defaults, under Palette ▾.
    PaletteDefaults,
    /// The + button of the Layers panel, when a folder is selected: a new layer inside it or outside.
    NewLayer,
    /// The recent files, under File.
    Recent,
    /// The selection commands, under Edit.
    EditSelect,
    /// The transforms of the selection, under Edit.
    EditTransform,
    /// The colour changes of the selection, under Edit.
    EditColours,
    /// The filters of the selection, under Edit.
    EditFilters,
    /// Adding, running and clearing the effect pipeline, under Edit › Filters.
    EditPipeline,
    /// Filters drawn over the current layer, under Layer.
    LayerEffects,
    /// The undo history, under Edit: every state, on every branch.
    EditHistory,
    /// The tools used lately, under View.
    ViewRecentTools,
    /// The scripts in the scripts folder, and running a script, under File.
    FileScripts,
    /// The plugin manager, under File: turning plugins on and off, and their settings.
    FilePlugins,
    /// The commands and tools of the enabled plugins, under File › Extensions.
    EditPlugins,
    /// The Import submenu of the File menu.
    FileImport,
    /// The Extensions submenu of the File menu: scripts, the plugin manager and the plugins' commands.
    FileExtensions,
    /// The effects of the enabled plugins, under Edit › Filters.
    PluginEffects,
    /// Keyboard shortcuts, under Edit: changing them and the saved profiles.
    EditShortcuts,
    /// The saved shortcut profiles, and saving the current ones.
    ShortcutProfiles,
    /// The saved profiles, to delete one.
    ShortcutProfileDelete,
    /// Grayscale and indexed modes, under Sprite.
    SpriteColourMode,
    /// The canvas and crop commands, under Sprite.
    SpriteCanvas,
    /// Flips and turns of the sprite, under Sprite.
    SpriteFlips,
    /// Skew and shear of the sprite, under Sprite.
    SpriteSkew,
    /// Aligning the current layer, under Layer.
    LayerAlign,
    /// Background, reference and tilemap: what kind of layer it is, under Layer.
    LayerType,
    /// Moving, merging and flattening layers, under Layer.
    LayerArrange,
    /// The export commands, under File.
    FileExport,
    /// Importing and exporting layers, under Layer.
    LayerFiles,
    /// Split view, transparency and the onion skin, under View.
    ViewShow,
    /// The open tabs, under Window.
    WindowTabs,
    /// The current layer's blend mode, under Layer.
    LayerBlend,
    /// Moving between frames, under Frame.
    FrameNavigate,
    /// Zoom levels, under View.
    ViewZoom,
    /// The grid, snapping, rulers and guides, under View.
    ViewGrid,
    /// Pixel aspect ratios, under View.
    ViewAspect,
    /// Interface scale, under View.
    ViewInterface,
    /// Themes, under View.
    ViewThemes,
    /// Docking and floating panels, under Window.
    WindowPanels,
    /// Saved panel layouts, under Window.
    WindowLayouts,
    Zoom,
    /// The mode menu of a layer: how its frames are continued.
    LayerMode(usize),
    Palette,
    /// The side menu of a tool set in the tool column.
    ToolSet(usize),
    /// The presets submenu of the palette menu.
    PalettePresets,
    /// The Font menu of the text tool.
    TextFont,
    BrushPresets,
    LayerCtx,
    FrameCtx,
    /// The menu of frame tag `i`.
    TagCtx(usize),
    /// How the tag at this index plays.
    TagDirections(usize),
    /// The colour of the tag at this index.
    TagColours(usize),
    /// The cel commands, under a frame's menu.
    CelMenu,
    /// The animation section commands, under a frame's menu.
    Sections,
    /// The menu of the palette preset at this index.
    PresetCtx(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Popup {
    pub kind: PopupKind,
    pub x: i32,
    pub y: i32,
}

/// A submenu open beside a menu, and how far its list is scrolled.
#[derive(Clone, Copy, Debug)]
pub struct OpenSubmenu {
    pub at: Popup,
    pub scroll: usize,
}

/// Tiled drawing: how strokes wrap around the sprite's edges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tiling {
    #[default]
    Off,
    /// Strokes that leave one side come back in at the other, across the sprite's width.
    Horizontal,
    /// Likewise across its height.
    Vertical,
    /// Both: a stroke that leaves a side or a corner comes back in across the sprite, so it is seamless.
    Both,
}

impl Tiling {
    /// Whether strokes wrap across the sprite's width.
    pub fn wraps_x(self) -> bool {
        matches!(self, Tiling::Horizontal | Tiling::Both)
    }

    /// Whether strokes wrap across the sprite's height.
    pub fn wraps_y(self) -> bool {
        matches!(self, Tiling::Vertical | Tiling::Both)
    }
}

/// A layer row or frame tile being dragged to a new position.
#[derive(Clone, Copy, Debug)]
pub struct Reorder {
    pub frames: bool,
    pub from: usize,
    pub target: usize,
    pub start: (i32, i32),
    /// Becomes true once the pointer has moved far enough to count as a drag.
    pub active: bool,
    /// Where a layer drop would go: the index it is inserted before, and the depth it takes (see
    /// `Sprite::insertion`). Unused for frames.
    pub slot: usize,
    pub depth: u8,
}

/// A palette swatch held down, possibly dragged to another place in the palette.
#[derive(Clone, Copy, Debug)]
pub struct PaletteDrag {
    pub from: usize,
    pub target: usize,
    pub start: (i32, i32),
    /// Becomes true once the pointer has moved far enough to count as a drag.
    pub active: bool,
}

#[derive(Clone, Default)]
pub struct PanelState {
    pub layout: WorkspaceLayout,
    pub layer_scroll: i32,
    pub frame_scroll: i32,
    /// How far the Advanced grid of animations is scrolled down.
    pub grid_scroll: i32,
    /// How far the layer list beside the Advanced grid is scrolled down.
    pub layer_list_scroll: i32,
    pub palette_scroll: i32,
    pub tab_scroll: i32,
    pub split: Option<SplitDrag>,
    pub panel_drag: Option<PanelDrag>,
    pub opacity_drag: bool,
    pub reorder: Option<Reorder>,
    /// The Advanced timeline's zoom: 1.0 is the normal size. Zero means not yet set (see `timeline_scale`).
    pub timeline_zoom: f32,
    /// A tag bar's edge being dragged to move the tag's first or last frame.
    pub tag_drag: Option<TagDrag>,
    /// A cel being dragged along its layer.
    pub cel_drag: Option<CelDrag>,
    /// The first row of tiles the Tiles panel shows, when the tileset is taller than the panel.
    pub tiles_scroll: usize,
    /// The first row shown in the History panel, counted from the newest step.
    pub history_scroll: usize,
}

impl PanelState {
    /// The Advanced timeline's zoom, with 1.0 as the default.
    pub fn timeline_scale(&self) -> f32 {
        if self.timeline_zoom > 0.0 {
            self.timeline_zoom
        } else {
            1.0
        }
    }
}

/// A tag bar's edge being dragged. `changed` is set once the drag has moved it, so that undo is pushed once.
#[derive(Clone, Copy)]
pub struct TagDrag {
    pub tag: usize,
    pub left: bool,
    pub changed: bool,
}

/// A cel being dragged along its layer: `frame` is where it is now, and `changed` as for `TagDrag`.
#[derive(Clone, Copy)]
pub struct CelDrag {
    pub layer: usize,
    pub frame: usize,
    pub changed: bool,
}

/// An open document's own state. The active document lives in `App`'s own
/// fields; the other open documents wait in `App::tabs` (see `switch_tab`).
pub struct Document {
    pub(crate) doc: Sprite,
    pub(crate) layer: usize,
    pub(crate) frame: usize,
    pub(crate) palette: Vec<Rgba>,
    pub(crate) palette_sel: usize,
    pub(crate) zoom: f32,
    pub(crate) pan: (f32, f32),
    pub(crate) split_view: bool,
    pub(crate) active_pane: usize,
    pub(crate) other_view: (f32, (f32, f32)),
    pub(crate) fit_pending: bool,
    pub(crate) playing: bool,
    pub(crate) play_acc: f64,
    pub(crate) preview_playing: bool,
    pub(crate) preview_frame: usize,
    pub(crate) preview_acc: f64,
    pub(crate) selection: Option<IRect>,
    pub(crate) floating: Option<Floating>,
    pub(crate) history: crate::history::History,
    pub(crate) placed_texts: Vec<crate::tools::PlacedText>,
    pub(crate) last_paint: Option<(i32, i32)>,
    pub(crate) path: Option<PathBuf>,
    pub(crate) name: String,
    pub(crate) dirty: bool,
    pub(crate) file: Option<PathBuf>,
    /// Layer list, frame strip and palette scroll positions.
    pub(crate) scroll: (i32, i32, i32),
}

/// A read-only view of an open document, for code that handles every tab.
pub(crate) struct DocRef<'a> {
    pub doc: &'a Sprite,
    pub palette: &'a [Rgba],
    /// The project file it was opened from or saved to.
    pub path: Option<&'a PathBuf>,
    pub name: &'a str,
    pub dirty: bool,
}

/// Closed tabs kept for Reopen Closed.
const MAX_CLOSED: usize = 10;

/// Memory the closed tabs may hold together, counting their pixels and undo history. The oldest go first.
const MAX_CLOSED_BYTES: usize = 512 << 20;
/// How close, in sprite pixels, a ruler press must be to grab an existing guide.
const GUIDE_GRAB: i32 = 2;

/// The most frames the onion skin shows on each side of the current one.
pub const ONION_MAX: i32 = 5;
/// How far the onion skin opacity moves for each press of its − or + buttons, in percent.
pub const ONION_OPACITY_STEP: i32 = 5;

pub struct App {
    pub doc: Sprite,
    pub layer: usize,
    pub frame: usize,
    pub tool: Tool,
    /// Brush diameter in pixels (1–8).
    pub brush: i32,
    /// Brush tool settings: hardness, opacity and spacing in percent, angle in degrees,
    /// rotation as a percent of 90 degrees.
    pub brush_hardness: i32,
    pub brush_opacity: i32,
    pub brush_spacing: i32,
    pub brush_angle: i32,
    pub brush_rotation: i32,
    /// A custom brush tip (from a PNG), used by the Brush tool in place of the flat nib.
    pub brush_tip: Option<crate::brushes::BrushTip>,
    /// The saved brush presets, kept in `brushes.json`.
    pub brush_presets: Vec<crate::brushes::BrushPreset>,
    /// Text tool options: pixels per font pixel (1 to 3), and whether text gets a background.
    /// Pixel font: pixels per font pixel. Outline font: size in pixels.
    pub text_size: i32,
    /// How new text sits on the point it is placed at.
    pub text_align: crate::tools::TextAlign,
    /// The script run last, for File › Extensions › Scripts › Run Last Script.
    pub(crate) last_script: Option<PathBuf>,
    /// Everything but the canvas is hidden (Tab).
    pub(crate) canvas_only: bool,
    /// The animation playing over the canvas while its key is held.
    pub(crate) quick_preview: Option<crate::animation::QuickPreview>,
    /// The tools used before the current one, newest first; the palette presets and brush presets used
    /// lately, by name, newest first. Kept for the session.
    pub(crate) recent_tools: Vec<Tool>,
    pub(crate) recent_presets: Vec<String>,
    pub(crate) recent_brushes: Vec<String>,
    /// The mouse settings: whether the wheel scrolls rather than zooms, and the middle and right buttons.
    pub wheel_scrolls: bool,
    /// Whether Open and Save use Sprixel's own file selector rather than the system's dialogs.
    pub file_dialogs: bool,
    /// Whether pen pressure sets the Brush's size, and the pressure of the contact now (1 for a mouse).
    pub pressure_size: bool,
    pub pen_pressure: f32,
    /// Whether a pen's tilt or rotation sets the Brush's nib angle, and the angle it sets now, if any.
    pub pen_nib_angle: bool,
    pub pen_nib: Option<f32>,
    pub middle_button: crate::tools::ButtonAction,
    /// What the back and forward mouse buttons do on the canvas.
    pub back_button: crate::tools::ButtonAction,
    pub forward_button: crate::tools::ButtonAction,
    /// Whether Preferences shows the back and forward rows (see settings). None until decided.
    pub side_buttons: Option<bool>,
    /// Whether Sprixel checks for a newer release when it starts (see update.rs).
    pub check_updates: bool,
    /// Presentation waits for the display's refresh (VSync).
    pub vsync: bool,
    /// Frames drawn per second; 0 draws as often as the loop allows.
    pub frame_rate: u32,
    /// The background update check and its most recent result.
    pub updates: crate::update::Checker,
    /// What holding the pen's barrel button with the tip does on the canvas; None leaves it as it was.
    pub pen_barrel: Option<crate::tools::ButtonAction>,
    /// What the second Wayland pen barrel button does with the tip on the canvas.
    pub pen_barrel2: Option<crate::tools::ButtonAction>,
    /// Shortcuts changed from their built-in ones, by the names in `REBINDABLE`.
    pub shortcut_overrides: Vec<(String, Option<Chord>)>,
    /// A dialog that stays open under a question asked over it, and comes back when the question is answered.
    pub modal_behind: Option<Modal>,
    /// The command whose shortcut the next key press changes, as its index in `REBINDABLE`.
    pub(crate) shortcut_change: Option<usize>,
    /// The saved shortcut profiles (names), and the folder they are kept in (None in tests, so none is written).
    pub(crate) shortcut_profiles: Vec<String>,
    pub shortcut_profile_dir: Option<PathBuf>,
    pub right_button: crate::tools::ButtonAction,
    /// The plugins found, which are enabled and their settings, and where that is saved (None in tests).
    pub(crate) plugins: Vec<crate::plugins::Plugin>,
    pub(crate) plugin_state: crate::plugins::PluginState,
    pub(crate) plugin_state_path: Option<PathBuf>,
    /// The plugin tool in use, as (plugin, tool), and its press-to-release in progress.
    pub(crate) plugin_tool: Option<(usize, usize)>,
    pub(crate) plugin_gesture: Option<crate::plugins::Gesture>,
    pub text_background: bool,
    /// The outline font the text tool draws with, or None for the built-in pixel font.
    pub text_font: Option<std::path::PathBuf>,
    /// Outline fonts installed on this machine.
    pub fonts: crate::fonts::Library,
    pub pixel_perfect: bool,
    pub mirror_x: bool,
    pub mirror_y: bool,
    /// Custom mirror lines: the sum of a column and its mirror (None is the centre).
    pub mirror_axis_x: Option<i32>,
    pub mirror_axis_y: Option<i32>,
    /// Tiled drawing: strokes wrap across the sprite's edges (see `mirrored`).
    pub tiling: Tiling,
    /// The size of the cell each stroke is copied into across the sprite, or None when off.
    pub repeat_cell: Option<(i32, i32)>,
    /// Shows the sprite's picture faded in the eight places around it, to check a tile's edges.
    pub tile_preview: bool,
    /// Outline tool: draw inside the shapes' edges instead of outside.
    pub outline_inner: bool,
    pub fill_shapes: bool,
    pub contiguous: bool,
    /// Whether a contiguous fill also spreads through pixels that touch only at a corner.
    pub fill_diagonal: bool,
    /// Dither density: the share of the primary colour in the pattern, in percent.
    pub dither: i32,
    /// A custom dithering pattern (from a PNG), or None for the Bayer matrix.
    pub dither_pattern: Option<crate::brushes::DitherPattern>,
    /// The palette presets, read from the palette files at startup.
    pub palette_presets: Vec<PalettePreset>,
    /// The palette new sprites and Reset Palette use, set from the palette menu. Empty means the built-in one.
    pub default_palette: Vec<Rgba>,
    /// While set, commands that would change the palette are refused. Lasts for the session only.
    pub palette_locked: bool,
    /// The file dialog that is open, and what it is for.
    pub file_dialog: Option<(DialogFor, platform::FileDialog)>,
    /// The tile the Tile tool places.
    pub tile_brush: u32,
    /// Palettes this session replaced, oldest first. Session only: they are not saved with the sprite.
    pub palette_history: Vec<Vec<Rgba>>,
    /// Milliseconds since the start, which the colour cycles step by.
    pub cycle_clock: f64,
    /// Whether the Preview panel shows the colour cycles moving.
    pub cycles_playing: bool,
    pub primary: Rgba,
    pub secondary: Rgba,
    pub palette: Vec<Rgba>,
    pub palette_sel: usize,
    /// The colour the palette's Copy Colour command took, for Paste Colour.
    pub palette_clip: Option<Rgba>,
    /// Layers copied with Layer › Copy Layer, kept across tabs.
    pub layer_clip: Option<Vec<crate::layers::StackedLayer>>,
    /// The frame copied with Frame › Copy Frame, kept across tabs.
    pub frame_clip: Option<Frame>,
    /// The cels copied with Cel › Copy Cels: the picture of each selected frame, in order.
    pub cel_clip: Option<Vec<crate::doc::Image>>,
    /// A swatch being dragged to a new place in the palette.
    pub palette_drag: Option<PaletteDrag>,
    /// The sheet of tiles waiting for its tile size, after Import Tileset.
    pub tileset_sheet: Option<Image>,
    /// The slice the Slice tool has selected, by its index in the sprite's slices.
    pub slice_sel: Option<usize>,
    /// Colours recently painted with, newest first. Not saved with the document.
    pub recent_colours: Vec<Rgba>,
    /// Colours set as the primary colour, newest first. Not saved with the document.
    pub colour_history: Vec<Rgba>,
    /// Grayscale lock: new colours are turned to grey. Session only, not saved with the file.
    /// Set by a command or the end of a drag: an indexed sprite is snapped to its palette when this is
    /// set and no drag is running.
    pub snap_due: bool,
    pub zoom: f32,
    /// Display only: how many screen pixels wide each pixel is, relative to its height (1, 2 or 3).
    /// Never changes the saved pixels.
    pub pixel_aspect: u32,
    /// Size of the interface (not the sprite): 1.0 = 100%.
    pub ui_scale: f32,
    pub pan: (f32, f32),
    /// Split canvas: whether two panes show the sprite side by side.
    pub split_view: bool,
    /// 0 for the left pane, 1 for the right. The active pane's zoom and pan are `zoom` and `pan`.
    pub active_pane: usize,
    /// The inactive pane's zoom and pan.
    pub other_view: (f32, (f32, f32)),
    pub view: Rect,
    pub fit_pending: bool,
    pub show_grid: bool,
    /// Whether the edges of tilemap cells are drawn.
    pub show_tile_grid: bool,
    /// Spacing of the stronger grid lines, in sprite pixels.
    pub grid_size: u32,
    /// Guides and moved selections snap to grid lines.
    pub snap_to_grid: bool,
    pub show_transparent: bool,
    /// Rulers along the top and left edges of the canvas.
    pub show_rulers: bool,
    pub onion: bool,
    /// Frames shown before and after the current one in the onion skin (0 to `ONION_MAX`).
    pub onion_before: i32,
    pub onion_after: i32,
    /// How strong the onion skin is for a frame next to the current one, in percent (0 to 100).
    pub onion_opacity: i32,
    /// Set while the onion skin opacity slider is being dragged.
    pub onion_drag: bool,
    pub playing: bool,
    /// The Preview's own playback: its frame and time, separate from the Frames playback.
    pub preview_playing: bool,
    pub preview_frame: usize,
    pub preview_acc: f64,
    /// Whether the Preview's playback is on the way back of a ping-pong tag.
    pub preview_back: bool,
    /// Zoom of the Preview panel, relative to fitting the frame in it (1.0 = fit).
    pub preview_zoom: f32,
    /// Set by Window › Preview in New Window; the window code opens the window and clears it.
    pub open_preview_window: bool,
    /// For a preview window: the window it previews, by its slot. None for an editor window.
    pub preview_source: Option<usize>,
    /// The sprite sheet export options, kept between dialogs.
    pub sheet: sheet::SheetOptions,
    /// The sheet built for `sheet` options, rebuilt when they change.
    pub sheet_cache: Option<(sheet::SheetOptions, Sheet)>,
    /// Filtered layer cels for the software canvas, so a frame does not filter them again.
    pub filter_cache: std::rc::Rc<std::cell::RefCell<crate::canvas::FilterCache>>,
    /// Offset of the Preview panel's frame, in screen pixels, while zoomed in.
    pub preview_pan: (i32, i32),
    /// The pointer's last position while dragging the Preview's frame.
    pub preview_drag: Option<(i32, i32)>,
    pub(crate) play_acc: f64,
    /// Whether the Frames playback is on the way back of a ping-pong tag.
    pub(crate) play_back: bool,
    /// The frame the last Frames playback started from; Stop returns to it.
    pub play_start: usize,
    /// How the whole animation plays when no tag is playing: forwards, backwards or ping-pong.
    pub play_mode: crate::doc::TagDirection,
    /// Playback speed as a percentage: 100 plays at the frames' own durations.
    pub play_speed: u32,
    /// The colour the onion skin frames are tinted, or None for their own colours.
    pub onion_tint: Option<Rgba>,
    /// Whether the onion skin shows only the current layer.
    pub onion_current_only: bool,
    /// How the onion skin draws the frames around the current one.
    pub onion_mode: crate::animation::OnionMode,
    /// Whether the onion skin is drawn over the frame's pixels rather than behind them.
    pub onion_in_front: bool,
    pub selection: Option<IRect>,
    /// Ramp shading: the Shading tool steps pixels along a colour ramp rather than by a fixed amount.
    pub shade_ink: bool,
    /// The manual ramp, lightest last. Empty means the palette's order is the ramp.
    pub shade_ramp: Vec<Rgba>,
    /// The picked pixels of a non-rectangular selection; ignored once the rectangle changes.
    pub selection_mask: Option<crate::selection::SelectionMask>,
    /// Index of the guide being dragged out of a ruler.
    pub guide_drag: Option<usize>,
    pub(crate) floating: Option<Floating>,
    /// The cel as the open filter dialog would leave it, drawn on the canvas until the dialog closes.
    pub(crate) preview: Option<Preview>,
    /// The effect pipeline: filters run in this order by Run.
    pub(crate) pipeline: Vec<crate::effects::Filter>,
    pub(crate) clipboard: Option<(Image, i32, i32)>,
    pub(crate) history: crate::history::History,
    pub drag: Option<Drag>,
    /// A slow change that a worker thread is still working out; see `selection.rs`.
    pub(crate) pending_change: Option<crate::selection::PendingChange>,
    pub(crate) last_paint: Option<(i32, i32)>,
    pub path: Option<PathBuf>,
    pub name: String,
    pub dirty: bool,
    pub status: String,
    pub status_age: f64,
    pub modal: Option<Modal>,
    pub popup: Option<Popup>,
    /// Show the start page in place of the canvas: no sprite is open.
    pub start_page: bool,
    /// First row shown of a top-level menu too tall for the window.
    pub popup_scroll: usize,
    /// Whether the Frames panel shows every animation as a column (Advanced) rather than one strip (Basic).
    pub frames_advanced: bool,
    /// The frame where the current selection started; Shift-click extends from it.
    pub frame_anchor: usize,
    /// Frames picked with Ctrl-click, besides the contiguous range. See `selected_frames`.
    pub frame_picks: BTreeSet<usize>,
    /// Layers picked with Ctrl-click, besides the current layer. See `selected_layers`.
    pub layer_picks: BTreeSet<usize>,
    /// Cels picked with Ctrl-click in the Advanced grid, as (frame, layer), besides the current cel.
    pub cel_picks: BTreeSet<(usize, usize)>,
    /// The tag playback plays, if one was chosen. Selecting frames by hand clears it.
    pub play_tag: Option<usize>,
    /// The submenus open from the popup menu, each beside the one before it: the first is beside the
    /// popup, and a submenu of a submenu is the next one in the list.
    pub submenus: Vec<OpenSubmenu>,
    /// When the pointer first moved from the submenu's row onto another row of
    /// the menu. The submenu closes only after a short pause there.
    pub submenu_leave: Option<std::time::Instant>,
    /// The polygon being drawn with clicks, if any.
    pub polygon: Option<crate::tools::PolygonDraft>,
    /// The Free Transform or Perspective handles being dragged over the selection, if any.
    pub transform: Option<crate::handles::Draft>,
    /// The polygonal lasso's points so far, if one is being drawn.
    pub lasso: Option<Vec<(i32, i32)>>,
    /// The magic wand's tolerance, 0 (exact colour) to 255, and whether it selects every match.
    pub wand_tolerance: u8,
    pub wand_global: bool,
    /// Which cels flips and turns change.
    pub transform_scope: TransformScope,
    /// The tool each tool-column button shows: the last one used from its set.
    pub tool_set_shown: Vec<Tool>,
    /// The curve being drawn or bent, if any.
    pub curve: Option<crate::tools::CurveDraft>,
    pub bezier: Option<crate::tools::BezierDraft>,
    /// The text being typed onto the canvas, if any.
    pub text_draft: Option<crate::tools::TextDraft>,
    /// Placed text that a click can reopen for editing.
    pub placed_texts: Vec<crate::tools::PlacedText>,
    pub panels: PanelState,
    pub hover_px: Option<(i32, i32)>,
    pub recent: Vec<PathBuf>,
    /// Set when something stored in the settings file changed.
    pub settings_dirty: bool,
    /// A project save of the active document running on a thread of its own.
    pub(crate) save_job: Option<SaveJob>,
    /// Image exports running on threads of their own.
    pub(crate) export_jobs: Vec<ExportJob>,
    /// The recovery write of the autosave, while it runs on a thread of its own.
    pub(crate) recovery_write: Option<Receiver<Result<(), String>>>,
    /// Write recovery copies of unsaved work (off in tests).
    pub autosave: bool,
    pub(crate) autosave_age: f64,
    /// Available themes: the built-in Dark and Light, then custom theme files.
    pub themes: Vec<(String, Theme)>,
    /// Name of the theme in use.
    pub theme: String,
    /// The Preferences choice whose list is open, if any.
    pub pref_menu: Option<PrefField>,
    /// Seconds between recovery autosaves; 0 turns the timer off.
    pub autosave_secs: f64,
    /// Most undo steps kept.
    pub undo_limit: usize,
    /// The name the next undo step gets in the history list: the command, dialog or tool that is running.
    pub(crate) step_label: &'static str,
    /// Reopen the last file at startup.
    pub restore_session: bool,
    /// File the current document was opened from or last saved to.
    pub file: Option<PathBuf>,
    /// Named panel layouts (Window menu).
    pub saved_layouts: Vec<(String, WorkspaceLayout)>,
    /// The saved layout last used or saved, if any.
    pub layout_name: Option<String>,
    /// Open documents in tab order; `None` marks the active one, whose state
    /// is in the fields above.
    pub(crate) tabs: Vec<Option<Document>>,
    pub active_tab: usize,
    /// Recently closed tabs, newest last.
    pub(crate) closed: Vec<Document>,
    /// Names this window's recovery files (see `settings::recovery_files_of`).
    pub recovery_tag: String,
    pub(crate) recovery_prompt: String,
    /// Draw Sprixel's own title bar (window buttons in the top bar, drag to
    /// move, resizable edges) instead of the system one.
    pub custom_title_bar: bool,
    /// The window's state, updated every frame.
    pub maximized: bool,
    pub fullscreen: bool,
    /// Requests for the window, carried out after the frame.
    pub window_requests: Vec<WindowRequest>,
    pub quit: bool,
}

impl App {
    pub fn new() -> Self {
        Self {
            doc: Sprite::new(64, 64),
            layer: 0,
            frame: 0,
            tool: Tool::Pencil,
            brush: 1,
            brush_hardness: 100,
            brush_opacity: 100,
            brush_spacing: 25,
            brush_angle: 0,
            brush_rotation: 0,
            brush_tip: None,
            brush_presets: Vec::new(),
            text_size: 1,
            text_align: Default::default(),
            last_script: None,
            canvas_only: false,
            quick_preview: None,
            recent_tools: Vec::new(),
            recent_presets: Vec::new(),
            recent_brushes: Vec::new(),
            wheel_scrolls: false,
            file_dialogs: false,
            pressure_size: false,
            pen_pressure: 1.0,
            pen_nib_angle: false,
            pen_nib: None,
            shortcut_overrides: Vec::new(),
            shortcut_change: None,
            modal_behind: None,
            shortcut_profiles: Vec::new(),
            shortcut_profile_dir: None,
            middle_button: crate::tools::ButtonAction::Pan,
            back_button: crate::tools::ButtonAction::Nothing,
            forward_button: crate::tools::ButtonAction::Nothing,
            side_buttons: None,
            check_updates: true,
            vsync: true,
            frame_rate: 60,
            updates: Default::default(),
            pen_barrel: None,
            pen_barrel2: None,
            right_button: crate::tools::ButtonAction::Secondary,
            plugins: Vec::new(),
            plugin_state: Default::default(),
            plugin_state_path: None,
            plugin_tool: None,
            plugin_gesture: None,
            text_background: false,
            text_font: None,
            fonts: crate::fonts::Library::discover(),
            pixel_perfect: false,
            mirror_x: false,
            mirror_y: false,
            mirror_axis_x: None,
            mirror_axis_y: None,
            tiling: Tiling::Off,
            repeat_cell: None,
            tile_preview: false,
            outline_inner: false,
            fill_shapes: false,
            contiguous: true,
            fill_diagonal: false,
            dither: 50,
            dither_pattern: None,
            palette_presets: Vec::new(),
            default_palette: Vec::new(),
            palette_locked: false,
            file_dialog: None,
            tile_brush: 1,
            palette_history: Vec::new(),
            cycle_clock: 0.0,
            cycles_playing: true,
            primary: DEFAULT_PALETTE[2],
            secondary: CLEAR,
            palette: DEFAULT_PALETTE.to_vec(),
            palette_sel: 2,
            palette_clip: None,
            layer_clip: None,
            frame_clip: None,
            cel_clip: None,
            palette_drag: None,
            tileset_sheet: None,
            slice_sel: None,
            recent_colours: Vec::new(),
            colour_history: Vec::new(),
            snap_due: false,
            zoom: 8.0,
            pixel_aspect: 1,
            ui_scale: 1.0,
            pan: (0.0, 0.0),
            split_view: false,
            active_pane: 0,
            other_view: (1.0, (0.0, 0.0)),
            view: Rect::default(),
            fit_pending: true,
            show_grid: true,
            show_tile_grid: true,
            grid_size: 8,
            snap_to_grid: false,
            show_transparent: true,
            show_rulers: false,
            onion: false,
            onion_before: 1,
            onion_after: 1,
            onion_opacity: 50,
            onion_drag: false,
            playing: false,
            preview_playing: false,
            preview_frame: 0,
            preview_acc: 0.0,
            preview_zoom: 1.0,
            open_preview_window: false,
            preview_source: None,
            sheet: sheet::SheetOptions::default(),
            sheet_cache: None,
            filter_cache: Default::default(),
            preview_pan: (0, 0),
            preview_drag: None,
            play_back: false,
            play_start: 0,
            play_mode: crate::doc::TagDirection::Forward,
            play_speed: 100,
            onion_tint: None,
            onion_current_only: false,
            onion_mode: crate::animation::OnionMode::Normal,
            onion_in_front: false,
            preview_back: false,
            play_acc: 0.0,
            selection: None,
            shade_ink: false,
            shade_ramp: Vec::new(),
            selection_mask: None,
            guide_drag: None,
            floating: None,
            preview: None,
            pipeline: Vec::new(),
            clipboard: None,
            history: Default::default(),
            drag: None,
            pending_change: None,
            last_paint: None,
            path: None,
            name: "Untitled".into(),
            dirty: false,
            status: "Ready".into(),
            status_age: 0.0,
            modal: None,
            popup: None,
            start_page: true,
            popup_scroll: 0,
            submenus: Vec::new(),
            submenu_leave: None,
            polygon: None,
            transform: None,
            lasso: None,
            wand_tolerance: 0,
            wand_global: false,
            transform_scope: TransformScope::Sprite,
            tool_set_shown: Tool::GROUPS.iter().map(|g| g[0]).collect(),
            curve: None,
            bezier: None,
            text_draft: None,
            placed_texts: Vec::new(),
            frames_advanced: false,
            frame_anchor: 0,
            frame_picks: BTreeSet::new(),
            layer_picks: BTreeSet::new(),
            cel_picks: BTreeSet::new(),
            play_tag: None,
            panels: PanelState::default(),
            hover_px: None,
            recent: Vec::new(),
            settings_dirty: false,
            save_job: None,
            export_jobs: Vec::new(),
            recovery_write: None,
            autosave: false,
            autosave_age: 0.0,
            themes: Theme::built_in(),
            theme: "Dark".into(),
            pref_menu: None,
            autosave_secs: 30.0,
            undo_limit: 200,
            step_label: "Edit",
            restore_session: true,
            file: None,
            saved_layouts: Vec::new(),
            layout_name: None,
            tabs: vec![None],
            active_tab: 0,
            closed: Vec::new(),
            recovery_tag: "0-0".into(),
            recovery_prompt: String::new(),
            custom_title_bar: true,
            maximized: false,
            fullscreen: false,
            window_requests: Vec::new(),
            quit: false,
        }
    }

    /// Colours of the current theme (Dark if its name isn't found).
    pub fn theme(&self) -> Theme {
        self.themes.iter().find(|(n, _)| *n == self.theme).map(|(_, t)| *t).unwrap_or(Theme::DARK)
    }

    pub fn title(&self) -> String {
        format!("{}{} — Sprixel", self.name, if self.dirty { " •" } else { "" })
    }

    /// Makes `c` the secondary colour.
    pub fn set_secondary(&mut self, c: Rgba) {
        self.secondary = self.indexed_colour(self.locked(c));
    }

    /// Turns indexed mode on or off. Turning it on needs a palette of 256 colours or fewer, and snaps
    /// the whole sprite to the palette as one undo step. Turning it off keeps the colours as they are.
    pub(crate) fn toggle_indexed(&mut self) {
        self.commit_floating();
        if self.doc.indexed {
            self.doc.indexed = false;
            self.dirty = true;
            self.set_status("Indexed mode off");
            return;
        }
        let n = self.palette.len();
        if n == 0 || n > crate::formats::MAX_INDEXED {
            self.set_status(format!("Indexed mode needs a palette of 1 to 256 colours (this one has {n})"));
            return;
        }
        self.push_undo();
        self.doc.indexed = true;
        self.snap_document();
        self.dirty = true;
        self.set_status(format!("Indexed mode on: {n} palette colours"));
    }

    /// Snaps every cel of an indexed sprite to the palette. Does nothing for other sprites.
    pub(crate) fn snap_document(&mut self) {
        if !self.doc.indexed {
            return;
        }
        for f in &mut self.doc.frames {
            for img in &mut f.cels {
                let cel = Arc::make_mut(img);
                let (w, h) = (cel.w, cel.h);
                let mut px = cel.to_pixels();
                crate::palette::snap_to_palette(&mut px, &self.palette);
                *cel = Image::from_pixels(w, h, px);
            }
        }
    }

    /// The colour to use for `c`: in an indexed sprite, the nearest palette colour.
    fn indexed_colour(&self, c: Rgba) -> Rgba {
        if !self.doc.indexed || c[3] < 128 || self.palette.is_empty() {
            return c;
        }
        let q = self.palette[crate::palette::nearest_index(c, &self.palette)];
        [q[0], q[1], q[2], 255]
    }

    /// `c`, turned to grey while the grayscale lock is on.
    pub(crate) fn locked(&self, c: Rgba) -> Rgba {
        if self.doc.grayscale {
            crate::adjust::desaturate(c)
        } else {
            c
        }
    }

    /// The opaque colours of the sprite, each with how many pixels use it, sorted so that the same sprite
    /// always gives the same list.
    fn sprite_colours(&self) -> Vec<(Rgba, usize)> {
        let mut counts: std::collections::HashMap<Rgba, usize> = std::collections::HashMap::new();
        for img in self.doc.frames.iter().flat_map(|f| f.cels.iter()) {
            for p in img.pixels().filter(|p| p[3] >= 128) {
                *counts.entry([p[0], p[1], p[2], 255]).or_insert(0) += 1;
            }
        }
        let mut list: Vec<(Rgba, usize)> = counts.into_iter().collect();
        list.sort();
        list
    }

    /// The index of the section that holds swatch `i`, if the palette has sections.
    pub(crate) fn section_at(&self, i: usize) -> Option<usize> {
        self.doc.palette_sections.iter().rposition(|s| s.start <= i)
    }

    /// Moves the section starts after a swatch inserted at `at`. Call `tidy_sections` once the change is done.
    pub(crate) fn sections_inserted(&mut self, at: usize) {
        for s in &mut self.doc.palette_sections {
            if s.start > at {
                s.start += 1;
            }
        }
        for f in &mut self.doc.frames {
            for (i, _) in &mut f.recolours {
                if *i >= at {
                    *i += 1;
                }
            }
        }
        // A colour inserted inside a cycle joins it; one inserted before it moves it along.
        for c in &mut self.doc.palette_cycles {
            if at <= c.from {
                c.from += 1;
                c.to += 1;
            } else if at <= c.to {
                c.to += 1;
            }
        }
    }

    /// Moves the section starts after a swatch removed at `at`. Call `tidy_sections` once the change is done.
    pub(crate) fn sections_removed(&mut self, at: usize) {
        for s in &mut self.doc.palette_sections {
            if s.start > at {
                s.start -= 1;
            }
        }
        for c in &mut self.doc.palette_cycles {
            if at < c.from {
                c.from -= 1;
                c.to -= 1;
            } else if at <= c.to {
                c.to -= 1;
            }
        }
        for f in &mut self.doc.frames {
            f.recolours.retain(|(i, _)| *i != at);
            for (i, _) in &mut f.recolours {
                if *i > at {
                    *i -= 1;
                }
            }
        }
    }

    /// Keeps the sections valid for the palette: in order, one start each, none past the end, and the
    /// first at 0. When two start at the same swatch, the later one keeps it.
    pub(crate) fn tidy_sections(&mut self) {
        let n = self.palette.len();
        let mut secs = std::mem::take(&mut self.doc.palette_sections);
        secs.retain(|s| s.start < n);
        secs.sort_by_key(|s| s.start);
        let mut out: Vec<crate::doc::PaletteSection> = Vec::new();
        for s in secs {
            if out.last().is_some_and(|l| l.start == s.start) {
                out.pop();
            }
            out.push(s);
        }
        if let Some(first) = out.first_mut() {
            first.start = 0;
        }
        self.doc.palette_sections = out;
        // A cycle needs two swatches, all inside the palette.
        self.doc.palette_cycles.retain(|c| c.from < c.to && c.to < n);
        for f in &mut self.doc.frames {
            f.recolours.retain(|(i, _)| *i < n);
        }
    }

    /// Forgets the sections and colour cycles of a palette that has just been replaced as a whole.
    fn palette_replaced(&mut self) {
        self.doc.palette_sections.clear();
        self.doc.palette_cycles.clear();
        for f in &mut self.doc.frames {
            f.recolours.clear();
        }
    }

    /// Adds each of `list` that the palette doesn't have yet, while there is room, and selects the last one
    /// added. Sets the status to say what happened.
    fn add_palette_colours(&mut self, list: impl IntoIterator<Item = Rgba>) {
        let mut fresh: Vec<Rgba> = Vec::new();
        for c in list {
            if self.palette.len() + fresh.len() < 256 && !self.palette.contains(&c) && !fresh.contains(&c) {
                fresh.push(c);
            }
        }
        let added = fresh.len();
        if added > 0 {
            self.push_undo_with_palette();
            self.palette.extend(fresh);
        }
        if added > 0 {
            self.palette_sel = self.palette.len() - 1;
            self.dirty = true;
            self.set_status(format!("Added {added} colours"));
        } else {
            self.set_status("Nothing new to add (the palette is full or already has these)");
        }
    }

    /// Makes the palette `n` colours chosen by median cut from the sprite's colours. The pixels stay as
    /// they are, so this is one undo step for the palette alone. Returns the status to show.
    pub(crate) fn palette_from_sprite(&mut self, n: usize) -> String {
        self.commit_floating();
        let list = self.sprite_colours();
        if list.is_empty() {
            return "The sprite has no pixels to take colours from".into();
        }
        let reps = crate::palette::median_cut(&list, n);
        self.push_undo_with_palette();
        self.remember_palette();
        self.palette = reps;
        self.palette_replaced();
        self.palette_sel = 0;
        self.dirty = true;
        format!("Palette of {} colours from the sprite", self.palette.len())
    }

    /// Recolours every pixel of the colour at sprite pixel (`x`, `y`) in the current cel to swatch `i`,
    /// inside the selection if there is one, as one undo step. A clear pixel is refused.
    pub(crate) fn recolour_from_swatch(&mut self, i: usize, x: i32, y: i32) {
        let Some(&to) = self.palette.get(i) else { return };
        if !self.doc.bounds().contains(x, y) {
            return;
        }
        let from = self.cel().get(x, y);
        if from[3] == 0 {
            self.set_status("Drop the colour on a pixel that has a colour");
        } else if from == to {
            self.set_status("That pixel is already this colour");
        } else {
            match self.adjust_colours(move |c| if c == from { to } else { c }) {
                Ok(0) => self.set_status("No pixels of that colour in the selection"),
                Ok(n) => self.set_status(format!("Recoloured {n} pixels to {}", hex(to))),
                Err(e) => self.set_status(e),
            }
        }
    }

    /// Keeps the palette about to be replaced, so it can be brought back from Palette ▾ › History.
    pub(crate) fn remember_palette(&mut self) {
        if self.palette.is_empty() || self.palette_history.last() == Some(&self.palette) {
            return;
        }
        self.palette_history.push(self.palette.clone());
        if self.palette_history.len() > PALETTE_HISTORY_MAX {
            self.palette_history.remove(0);
        }
    }

    /// Gives the palette exactly `n` swatches. Shrinking drops the colours at the end; growing adds opaque
    /// black. The pixels do not change. Undoes in one step. Returns the status to show.
    pub(crate) fn palette_resize(&mut self, n: usize) -> String {
        if n == self.palette.len() {
            return format!("The palette already has {n} colours");
        }
        self.push_undo_with_palette();
        self.palette.resize(n, [0, 0, 0, 255]);
        self.tidy_sections();
        self.palette_sel = self.palette_sel.min(n - 1);
        self.dirty = true;
        format!("Palette now has {n} colours")
    }

    /// Reduces the sprite to at most `n` colours, chosen by median cut, and makes them the palette.
    /// Pixels that are not fully transparent move to the nearest chosen colour, keeping their alpha.
    /// Returns the status to show.
    pub(crate) fn reduce_colours(&mut self, n: usize) -> String {
        self.commit_floating();
        let list = self.sprite_colours();
        if list.len() <= n {
            return format!("The sprite already has {} colours or fewer", list.len());
        }
        let reps = crate::palette::median_cut(&list, n);
        let to_rep: std::collections::HashMap<Rgba, Rgba> =
            list.iter().map(|&(c, _)| (c, reps[crate::palette::nearest_index(c, &reps)])).collect();
        self.push_undo_with_palette();
        for img in self.doc.frames.iter_mut().flat_map(|f| f.cels.iter_mut()) {
            Arc::make_mut(img).map_pixels(|p| {
                if p[3] < 128 {
                    return p;
                }
                let r = to_rep[&[p[0], p[1], p[2], 255]];
                [r[0], r[1], r[2], p[3]]
            });
        }
        self.remember_palette();
        self.palette = reps;
        self.palette_replaced();
        self.palette_sel = 0;
        self.dirty = true;
        format!("Reduced to {} colours", self.palette.len())
    }

    /// Turns every pixel of every cel to grey, keeping alpha. Returns how many pixels changed; a sprite
    /// that is already grey is left alone, with no undo step.
    pub(crate) fn grayscale_sprite(&mut self) -> usize {
        self.commit_floating();
        let changed: usize = self
            .doc
            .frames
            .iter()
            .flat_map(|f| f.cels.iter())
            .map(|img| img.pixels().filter(|&p| crate::adjust::desaturate(p) != p).count())
            .sum();
        if changed == 0 {
            return 0;
        }
        self.push_undo();
        for f in &mut self.doc.frames {
            for img in &mut f.cels {
                Arc::make_mut(img).map_pixels(crate::adjust::desaturate);
            }
        }
        changed
    }

    /// Makes `c` the primary colour and logs it in the colour history.
    pub fn set_primary(&mut self, c: Rgba) {
        let c = self.indexed_colour(self.locked(c));
        self.primary = c;
        crate::palette::remember_within(&mut self.colour_history, c, crate::palette::HISTORY_MAX);
    }

    pub fn set_status(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0.0;
    }

    /// Runs a flip or turn of the selected pixels, and reports what happened.
    fn selection_op(&mut self, op: SelOp) {
        match self.transform_selection(op) {
            Ok(()) => self.set_status("Selection changed"),
            Err(e) => self.set_status(e),
        }
    }

    /// Rotates every cel of every frame by `degrees` clockwise (RotSprite method), keeping
    /// the canvas size. Fails, without changing anything, when the sprite is too large.
    fn rotate_sprite(&mut self, degrees: f64) -> Result<(), String> {
        let (w, h) = (self.doc.w, self.doc.h);
        if w * h > crate::doc::ROTATE_MAX_PIXELS {
            return Err("Rotation by angle works on sprites up to 256×256 pixels in total".into());
        }
        self.push_undo();
        self.doc.map_cels(w, h, |img| img.rotated_by(degrees).unwrap_or_else(|| img.clone()));
        self.selection = None;
        self.set_status(format!("Rotated {degrees}°"));
        Ok(())
    }

    /// Skews or shears every cel of every frame by whole pixels. The canvas grows to hold the
    /// slanted pixels, and every cel moves by the same amount so layers stay aligned.
    fn slant_sprite(&mut self, vertical: bool, centred: bool, amount: i32, period: u32) -> Result<(), String> {
        if amount == 0 {
            self.set_status("A shift of 0 pixels changes nothing");
            return Ok(());
        }
        let lines = if vertical { self.doc.w } else { self.doc.h };
        let anchor = if centred { lines / 2 } else { 0 };
        let (_, extra) = crate::doc::slant_offsets(lines, amount, period, anchor);
        let (w, h) = if vertical {
            (self.doc.w, self.doc.h + extra as usize)
        } else {
            (self.doc.w + extra as usize, self.doc.h)
        };
        if w > MAX_SIDE || h > MAX_SIDE {
            return Err(format!("That would make the sprite more than {MAX_SIDE} pixels on one side"));
        }
        self.push_undo();
        self.doc.map_cels(w, h, |img| img.slant(amount, period, vertical, centred));
        self.selection = None;
        self.fit_pending = true;
        let what = match (vertical, centred) {
            (false, false) => "Skewed horizontally",
            (true, false) => "Skewed vertically",
            (false, true) => "Sheared horizontally",
            (true, true) => "Sheared vertically",
        };
        self.set_status(what);
        Ok(())
    }

    /// Why effects can't be added to the current layer, if they can't: folders and tilemaps have no pixels to draw on.
    fn layer_effects_unavailable(&self) -> Option<&'static str> {
        let layer = &self.doc.layers[self.layer];
        if layer.folder {
            Some("A folder has no pixels for effects")
        } else if layer.tilemap {
            Some("Effects can't be added to a tilemap layer")
        } else {
            None
        }
    }

    /// Runs the effect pipeline on the selection (or the whole cel) as one undo step.
    pub(crate) fn run_pipeline(&mut self) {
        if self.pipeline.is_empty() {
            self.set_status("The pipeline is empty: add filters from Edit › Filters › Pipeline");
            return;
        }
        let steps = self.pipeline.clone();
        self.filter_command(move |img| crate::effects::run_pipeline(&steps, img));
    }

    /// Recomputes the preview of the open filter dialog when its values, the cel or the selection changed.
    /// Cheap when nothing has changed. The preview is skipped while a floating selection is being moved.
    pub(crate) fn refresh_preview(&mut self) {
        let Some(m) = &self.modal else {
            self.preview = None;
            return;
        };
        let key = format!("{:?}|{:?}|{}|{}|{:?}", m.kind, m.fields, self.frame, self.layer, self.selection);
        if self.preview.as_ref().is_some_and(|p| p.key == key) {
            return;
        }
        let (kind, fields) = (m.kind.clone(), m.fields.clone());
        self.preview = None;
        if self.floating.is_some() {
            return;
        }
        let Some(Ok(filter)) = modal_filter(&kind, &fields) else {
            return;
        };
        let filtered = filter(self.cel());
        let changes = self.selection_changes(|x, y, _| filtered.get(x, y));
        let mut cel = self.cel().clone();
        for (x, y, c) in changes {
            cel.set(x, y, c);
        }
        self.preview = Some(Preview { key, frame: self.frame, layer: self.layer, cel });
    }

    /// The composite the canvas draws: the sprite, with the open dialog's preview in place of its cel.
    #[cfg(test)]
    pub(crate) fn display_composite(&self) -> Image {
        if self.modal.is_some() {
            if let Some(p) = self.preview.as_ref().filter(|p| p.frame == self.frame && p.layer == self.layer) {
                let mut doc = self.doc.clone();
                *doc.cel_mut(p.frame, p.layer) = p.cel.clone();
                return doc.composite(self.frame);
            }
        }
        self.doc.composite(self.frame)
    }

    pub fn cel(&self) -> &Image {
        self.doc.cel(self.frame, self.layer)
    }
    pub(crate) fn cel_mut(&mut self) -> &mut Image {
        self.doc.cel_mut(self.frame, self.layer)
    }

    // ------------------------------------------------------------ playback

    pub fn tick(&mut self, dt_ms: f64) {
        self.poll_save(false);
        self.finish_pending_change(false);
        self.poll_exports();
        self.poll_file_dialog();
        if let Some((outcome, manual)) = self.updates.poll() {
            // A newer release is worth a line on launch; "up to date" only matters when asked for.
            let newer = matches!(outcome, crate::update::Outcome::Newer(_));
            if manual || newer {
                self.set_status(crate::update::describe(&outcome));
            }
        }
        self.status_age += dt_ms / 1000.0;
        self.autosave_age += dt_ms / 1000.0;
        let due = self.autosave_secs > 0.0 && self.autosave_age >= self.autosave_secs;
        // A write still running is left alone; the next one starts once it has finished.
        if self.autosave && self.any_dirty() && self.drag.is_none() && due && self.recovery_write.is_none() {
            self.autosave_age = 0.0;
            self.start_recovery_write();
        }
        self.poll_recovery(false);
        self.advance_playback(dt_ms);
        self.advance_preview(dt_ms);
        self.advance_quick_preview(dt_ms);
        self.cycle_clock += dt_ms;
        // Brush strokes edit the current frame without a command, so sync linked cels here too.
        self.doc.sync_links(self.frame);
        self.sync_tiles();
    }

    // ------------------------------------------------------------ tabs

    /// Moves the active document's state out of `App`, leaving placeholders
    /// until another document is loaded. The palette is copied, so a new
    /// document starts with the current colours.
    fn stash(&mut self) -> Document {
        self.finish_pending_change(true);
        self.poll_save(true);
        self.finish_polygon();
        self.finish_curve();
        self.finish_bezier();
        self.finish_text();
        Document {
            doc: std::mem::replace(&mut self.doc, Sprite::new(1, 1)),
            layer: std::mem::take(&mut self.layer),
            frame: std::mem::take(&mut self.frame),
            palette: self.palette.clone(),
            palette_sel: self.palette_sel,
            zoom: self.zoom,
            pan: self.pan,
            split_view: self.split_view,
            active_pane: self.active_pane,
            other_view: self.other_view,
            fit_pending: self.fit_pending,
            playing: std::mem::take(&mut self.playing),
            play_acc: std::mem::take(&mut self.play_acc),
            preview_playing: std::mem::take(&mut self.preview_playing),
            preview_frame: self.preview_frame,
            preview_acc: std::mem::take(&mut self.preview_acc),
            selection: self.selection.take(),
            floating: self.floating.take(),
            history: std::mem::take(&mut self.history),
            placed_texts: std::mem::take(&mut self.placed_texts),
            last_paint: self.last_paint.take(),
            path: self.path.take(),
            name: std::mem::take(&mut self.name),
            dirty: std::mem::take(&mut self.dirty),
            file: self.file.take(),
            scroll: (self.panels.layer_scroll, self.panels.frame_scroll, self.panels.palette_scroll),
        }
    }

    /// Makes `d` the active document.
    fn load(&mut self, d: Document) {
        self.poll_save(true);
        self.start_page = false;
        self.doc = d.doc;
        self.layer = d.layer;
        self.frame = d.frame;
        self.frame_anchor = d.frame;
        self.frame_picks.clear();
        self.play_tag = None;
        self.palette = d.palette;
        self.palette_sel = d.palette_sel;
        self.zoom = d.zoom;
        self.pan = d.pan;
        self.split_view = d.split_view;
        self.active_pane = d.active_pane;
        self.other_view = d.other_view;
        self.fit_pending = d.fit_pending;
        self.playing = d.playing;
        self.preview_playing = d.preview_playing;
        self.preview_frame = d.preview_frame;
        self.preview_acc = d.preview_acc;
        self.play_acc = d.play_acc;
        self.selection = d.selection;
        self.floating = d.floating;
        self.history = d.history;
        self.placed_texts = d.placed_texts;
        self.last_paint = d.last_paint;
        self.path = d.path;
        self.name = d.name;
        self.dirty = d.dirty;
        self.file = d.file;
        (self.panels.layer_scroll, self.panels.frame_scroll, self.panels.palette_scroll) = d.scroll;
        self.drag = None;
        self.hover_px = None;
    }

    /// (name, unsaved changes, file) for each tab, in order.
    pub fn tab_titles(&self) -> Vec<(String, bool, Option<PathBuf>)> {
        self.tabs
            .iter()
            .map(|t| match t {
                Some(d) => (d.name.clone(), d.dirty, d.file.clone()),
                None => (self.name.clone(), self.dirty, self.file.clone()),
            })
            .collect()
    }

    pub fn any_dirty(&self) -> bool {
        self.dirty || self.tabs.iter().flatten().any(|d| d.dirty)
    }

    pub fn has_closed_tabs(&self) -> bool {
        !self.closed.is_empty()
    }

    /// Every open document, in tab order.
    pub(crate) fn documents(&self) -> Vec<DocRef<'_>> {
        self.tabs
            .iter()
            .map(|t| match t {
                Some(d) => {
                    DocRef { doc: &d.doc, palette: &d.palette, path: d.path.as_ref(), name: &d.name, dirty: d.dirty }
                }
                None => DocRef {
                    doc: &self.doc,
                    palette: &self.palette,
                    path: self.path.as_ref(),
                    name: &self.name,
                    dirty: self.dirty,
                },
            })
            .collect()
    }

    pub(crate) fn switch_tab(&mut self, i: usize) {
        if i == self.active_tab || i >= self.tabs.len() {
            return;
        }
        self.commit_floating();
        let current = self.stash();
        self.tabs[self.active_tab] = Some(current);
        let next = self.tabs[i].take().expect("inactive tabs hold their document");
        self.load(next);
        self.active_tab = i;
    }

    /// An untouched blank document, which a newly opened one replaces.
    fn pristine(&self) -> bool {
        self.file.is_none() && self.path.is_none() && !self.dirty && self.history.is_untouched()
    }

    /// Makes room for a new document: a new tab after the current one, or
    /// (unless `always_new`) the current tab if it's untouched. The caller
    /// then fills the active document (usually with `reset_document`).
    pub(crate) fn open_tab_slot(&mut self, always_new: bool) {
        if !always_new && self.pristine() {
            return;
        }
        self.commit_floating();
        let current = self.stash();
        self.tabs[self.active_tab] = Some(current);
        self.active_tab += 1;
        self.tabs.insert(self.active_tab, None);
    }

    /// The tab whose document came from `path`, if any.
    fn tab_with_file(&self, path: &Path) -> Option<usize> {
        let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let target = canon(path);
        self.tab_titles().iter().position(|(_, _, f)| f.as_deref().is_some_and(|f| canon(f) == target))
    }

    /// Drops the oldest closed tabs until the ones kept fit in `budget` bytes.
    fn trim_closed(&mut self, budget: usize) {
        while !self.closed.is_empty() && self.closed.iter().map(Document::bytes).sum::<usize>() > budget {
            self.closed.remove(0);
        }
    }

    /// Closes the active tab (unsaved changes already dealt with). The last
    /// few closed tabs can be brought back with Reopen Closed.
    pub(crate) fn close_tab(&mut self) {
        self.commit_floating();
        let blank = self.pristine();
        let closed = self.stash();
        if !blank {
            self.closed.push(closed);
            if self.closed.len() > MAX_CLOSED {
                self.closed.remove(0);
            }
            self.trim_closed(MAX_CLOSED_BYTES);
        }
        self.tabs.remove(self.active_tab);
        if self.tabs.is_empty() {
            self.tabs.push(None);
            self.active_tab = 0;
            self.reset_document(Sprite::new(64, 64), None, "Untitled".into());
            self.use_default_palette();
            self.start_page = true;
        } else {
            self.active_tab = self.active_tab.min(self.tabs.len() - 1);
            let next = self.tabs[self.active_tab].take().expect("inactive tabs hold their document");
            self.load(next);
        }
    }

    pub(crate) fn reopen_closed(&mut self) {
        if let Some(d) = self.closed.pop() {
            self.open_tab_slot(false);
            self.load(d);
            self.set_status(format!("Reopened {}", self.name));
        }
    }

    // ------------------------------------------------------------ documents

    pub(crate) fn reset_document(&mut self, doc: Sprite, path: Option<PathBuf>, name: String) {
        self.finish_pending_change(true);
        self.poll_save(true);
        self.doc = doc;
        self.start_page = false;
        self.layer = self.doc.layers.len() - 1;
        self.frame = 0;
        self.selection = None;
        self.floating = None;
        self.history = Default::default();
        self.placed_texts.clear();
        self.drag = None;
        self.last_paint = None;
        self.playing = false;
        self.file = path.clone();
        self.path = path;
        self.name = name;
        self.dirty = false;
        self.fit_pending = true;
        self.panels.layer_scroll = 0;
        self.panels.frame_scroll = 0;
        self.panels.palette_scroll = 0;
    }

    /// The palette new sprites start with: the one set from the palette menu, else the built-in one.
    fn default_colours(&self) -> Vec<Rgba> {
        if self.default_palette.is_empty() {
            DEFAULT_PALETTE.to_vec()
        } else {
            self.default_palette.clone()
        }
    }

    /// Gives the active document the default palette, as a new sprite starts with.
    /// The primary colour is kept, and selected if it is in the default palette.
    pub(crate) fn use_default_palette(&mut self) {
        self.palette = self.default_colours();
        self.palette_sel = self.palette.iter().position(|&c| c == self.primary).unwrap_or(usize::MAX);
    }

    pub(crate) fn stem(path: &Path) -> String {
        path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled".into())
    }

    fn open_dialog(&mut self) {
        let filters: &[(&str, &[&str])] = &[
            ("Sprites", &["sprixel", "png", "ase", "aseprite", "gif", "bmp", "tga", "jpg", "jpeg", "pcx"]),
            ("Sprixel project", &["sprixel"]),
            ("PNG image", &["png"]),
            ("Other images", &["bmp", "tga", "jpg", "jpeg", "pcx"]),
            ("Aseprite file", &["ase", "aseprite"]),
        ];
        self.ask_file(DialogFor::Open, || platform::open_file_dialog("Open", filters));
    }

    /// Opens a file dialog for `purpose`, unless one is open already.
    pub(crate) fn ask_file(&mut self, purpose: DialogFor, open: impl FnOnce() -> platform::FileDialog) -> bool {
        if self.file_dialog.is_some() {
            self.set_status("A file dialog is already open");
            return false;
        }
        let dialog = open();
        if let platform::FileDialog::Sprixel(selector) = &dialog {
            let fields = if selector.save { vec![selector.suggested.clone()] } else { Vec::new() };
            // The selector is a dialog of its own: whatever was open comes back when it closes.
            if let Some(behind) = self.modal.take() {
                self.modal_behind = Some(behind);
            }
            self.modal = Some(Modal::new(ModalKind::FileSelector, fields));
        }
        self.file_dialog = Some((purpose, dialog));
        true
    }

    /// Deals with the file dialog once it has closed.
    pub(crate) fn poll_file_dialog(&mut self) {
        // Escape closes Sprixel's selector without choosing: that is a cancel.
        let selector_open = matches!(self.modal, Some(ref m) if m.kind == ModalKind::FileSelector);
        if let Some((_, platform::FileDialog::Sprixel(selector))) = self.file_dialog.as_mut() {
            if !selector_open && selector.done.is_none() {
                selector.cancel();
            }
        }
        let Some(paths) = self.file_dialog.as_mut().and_then(|(_, d)| d.poll_all()) else { return };
        let Some((purpose, _)) = self.file_dialog.take() else { return };
        // Only an image sequence takes several files; every other dialog uses the first one chosen.
        if purpose == DialogFor::ImportSequence {
            self.import_sequence(&paths);
        } else if let Some(path) = paths.first() {
            self.dialog_done(purpose, path.clone());
        }
    }

    /// `path` as it is when its extension names an image format (see `formats::IMAGE_EXTENSIONS`), else with
    /// a .png extension.
    fn with_image_ext(path: PathBuf) -> PathBuf {
        let known = formats::IMAGE_EXTENSIONS.contains(&formats::extension_of(&path).as_str());
        if known {
            path
        } else {
            Self::with_ext(path, "png")
        }
    }

    /// `path` with extension `ext`, unless it already has it.
    fn with_ext(mut path: PathBuf, ext: &str) -> PathBuf {
        if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case(ext)) {
            path.set_extension(ext);
        }
        path
    }

    /// Does what a file dialog was opened for, with the file chosen in it.
    pub(crate) fn dialog_done(&mut self, purpose: DialogFor, path: PathBuf) {
        match purpose {
            DialogFor::Open => self.open_path(&path),
            DialogFor::Save { then } => {
                if self.save_to(Self::with_ext(path, "sprixel")) {
                    if let Some(action) = then {
                        self.proceed(action);
                    }
                }
            }
            DialogFor::ExportPng => {
                let p = Self::with_image_ext(path);
                // The frame is composited on the export's thread, from a copy of the sprite.
                let (doc, frame) = (self.doc.clone(), self.frame);
                let success = format!("Exported {}", p.display());
                self.export_in_background(success, move || formats::save_image(&p, &doc.artwork(frame)));
            }
            DialogFor::ExportLayers => self.export_layers_to(&Self::with_image_ext(path)),
            DialogFor::ExportSequence(selected) => {
                let p = Self::with_image_ext(path);
                let frames = if selected { self.selected_frames() } else { (0..self.doc.frames.len()).collect() };
                let n = frames.len();
                let s = if n == 1 { "" } else { "s" };
                let success = format!("Exported {n} frame{s} as images beside {}", p.display());
                // The frames are composited on the export's thread, from a copy of the sprite.
                let doc = self.doc.clone();
                self.export_in_background(success, move || {
                    let images: Vec<Image> = frames.iter().map(|&f| doc.artwork(f)).collect();
                    formats::save_sequence(&p, &images).map(|_| ())
                });
            }
            DialogFor::ExportSheet => {
                self.export_sheet_to(&Self::with_ext(path, "png"));
                if self.modal.as_ref().is_some_and(|m| m.kind == ModalKind::SheetExport) {
                    self.modal = None;
                }
            }
            DialogFor::ExportLayer => {
                if !self.doc.layers[self.layer].folder {
                    let p = Self::with_ext(path, "png");
                    let cel = self.doc.cel(self.frame, self.layer).clone();
                    let success = format!("Exported the layer to {}", p.display());
                    self.export_in_background(success, move || formats::save_png(&p, &cel));
                }
            }
            DialogFor::ExportGif(scale) => {
                let p = Self::with_ext(path, "gif");
                let (doc, palette) = (self.doc.clone(), self.palette.clone());
                let success = format!("Exported GIF {}", p.display());
                self.export_in_background(success, move || formats::save_gif(&p, &doc, &palette, scale));
            }
            DialogFor::ImportPalette => self.import_palette_from(&path),
            DialogFor::ImportFont => self.import_font_from(&path),
            DialogFor::RunScript => self.run_script_file(&path),
            DialogFor::ExportPalette => {
                let mut p = path;
                if p.extension().is_none_or(|e| e != "gpl" && e != "hex") {
                    p.set_extension("gpl");
                }
                let colours = self.palette.clone();
                let success = format!("Exported palette {}", p.display());
                self.export_in_background(success, move || crate::palette::save_palette(&p, &colours));
            }
            DialogFor::ImportLayers => self.import_layers(&path),
            DialogFor::ImportTileset => self.import_tileset_sheet(&path),
            DialogFor::ExportTilemap => {
                let p = Self::with_ext(path, "png");
                let doc = self.doc.clone();
                let success = format!("Exported the tilemap to {}", p.display());
                self.export_in_background(success, move || formats::export_tilemaps(&p, &doc).map(|_| ()));
            }
            DialogFor::ExportSlices => {
                let p = Self::with_ext(path, "json");
                let json = formats::slices_json(&self.doc.slices);
                let success = format!("Exported the slices to {}", p.display());
                self.export_in_background(success, move || {
                    formats::write_atomically(&p, json.as_bytes()).map_err(|e| e.to_string())
                });
            }
            DialogFor::ImportSlices => self.import_slices(&path),
            DialogFor::ImportSequence => self.import_sequence(std::slice::from_ref(&path)),
            DialogFor::ExportAtlas => self.export_atlas_to(&Self::with_ext(path, "png")),
            DialogFor::ImportReference => self.import_layers_as(&path, true),
            DialogFor::ImportDither => self.import_dither_pattern_from(&path),
            DialogFor::ImportBrushTip => self.import_brush_tip_from(&path),
            DialogFor::ExportBrushPresets => self.export_brush_presets_to(&Self::with_ext(path, "json")),
            DialogFor::ImportBrushPresets => self.import_brush_presets_from(&path),
        }
    }

    /// Opens a `.sprixel` project or imports a PNG as a new document.
    pub fn open_path(&mut self, path: &Path) {
        if let Some(i) = self.tab_with_file(path) {
            self.run(Cmd::SwitchTab(i));
            self.set_status(format!("{} is already open", path.display()));
            return;
        }
        let path = path.to_path_buf();
        let ext = |e: &str| path.extension().is_some_and(|x| x.eq_ignore_ascii_case(e));
        let is_image = formats::IMAGE_EXTENSIONS.iter().any(|e| ext(e));
        // Imported files (images, Aseprite) have no .sprixel path yet, so Save asks where to put one.
        let is_gif = ext("gif");
        let is_import = is_image || is_gif || ext("ase") || ext("aseprite");
        let mut profile = None;
        let mut converted_from = None;
        let result = if is_image {
            formats::load_image_profiled(&path).map(|import| {
                profile = import.profile;
                converted_from = import.converted_from;
                (Sprite::from_image(import.image), None)
            })
        } else if is_gif {
            formats::load_gif(&path).map(|sprite| (sprite, None))
        } else if is_import {
            formats::load_aseprite(&path)
        } else {
            formats::load_project(&path)
        };
        match result {
            Ok((mut doc, palette)) => {
                if is_image {
                    doc.colour_profile = profile;
                }
                let name = Self::stem(&path);
                // Only a project keeps its own palette; an import gets the colours its pixels use.
                let palette = if is_import {
                    let colours = doc.colours_used();
                    Some(if colours.is_empty() { self.default_colours() } else { colours })
                } else {
                    palette
                };
                self.open_tab_slot(false);
                self.reset_document(doc, if is_import { None } else { Some(path.clone()) }, name);
                if let Some(p) = palette {
                    self.palette = p;
                    self.palette_sel = 0;
                    self.tidy_sections();
                }
                self.add_recent(&path);
                self.file = Some(path.clone());
                match converted_from {
                    Some(from) => self.set_status(format!("Opened {}, converted from {from} to sRGB", path.display())),
                    None => self.set_status(format!("Opened {}", path.display())),
                }
            }
            Err(e) => self.set_status(format!("Could not open {}: {e}", path.display())),
        }
    }

    /// Saves to the current project path. With none, or with `ask`, opens a Save As dialog instead and
    /// returns false: the sprite is saved, and `then` run, once a file is chosen.
    /// Returns true when the document was written now.
    fn save(&mut self, ask: bool, then: Option<Pending>) -> bool {
        self.commit_floating();
        match (&self.path, ask) {
            (Some(p), false) => {
                let p = p.clone();
                // Nothing waits for the result here, so the write can run in the background. A save that
                // must finish first (before quitting or closing) keeps `then` and runs in the foreground.
                if then.is_none() {
                    self.save_in_background(p);
                    false
                } else {
                    self.save_to(p)
                }
            }
            _ => {
                let name = format!("{}.sprixel", self.name);
                self.ask_file(DialogFor::Save { then }, || {
                    platform::save_file_dialog("Save As", &[("Sprixel project", &["sprixel"])], &name)
                });
                false
            }
        }
    }

    /// Writes the sprite to `path` and makes it the sprite's file, waiting for the write. Returns whether it was
    /// written.
    fn save_to(&mut self, path: PathBuf) -> bool {
        self.commit_floating();
        self.poll_save(true);
        let result = formats::save_project_with_backup(&path, &self.doc, &self.palette);
        if result.is_ok() {
            self.dirty = false;
        }
        self.record_save(path, result)
    }

    /// Writes the sprite to `path` on a thread of its own, so a large sprite does not stall the window while it is
    /// compressed and written. The unsaved marker clears as the save starts, so an edit made while it runs keeps
    /// the marker; a failed save brings it back when it is recorded (see `poll_save`).
    fn save_in_background(&mut self, path: PathBuf) {
        self.commit_floating();
        self.poll_save(true);
        let (sprite, palette) = (self.doc.clone(), self.palette.clone());
        let job_path = path.clone();
        let (tx, done) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("sprixel-save".into()).spawn(move || {
            // If the app has gone, nothing is left to report to.
            tx.send(formats::save_project_with_backup(&job_path, &sprite, &palette)).ok();
        });
        match spawned {
            Ok(_) => {
                self.dirty = false;
                self.set_status(format!("Saving {}…", path.display()));
                self.save_job = Some(SaveJob { path, done });
            }
            Err(e) => {
                self.record_save(path, Err(format!("could not start the save: {e}")));
            }
        }
    }

    /// Runs an image export on a thread of its own. `success` is the status line shown once the file is written,
    /// or the error instead.
    fn export_in_background(&mut self, success: String, write: impl FnOnce() -> Result<(), String> + Send + 'static) {
        self.start_export(success, None, write);
    }

    /// `export_in_background`, opening `open` in the default app once it has been written.
    fn start_export(
        &mut self,
        success: String,
        open: Option<PathBuf>,
        write: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        let (tx, done) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("sprixel-export".into()).spawn(move || {
            // If the app has gone, nothing is left to report to.
            tx.send(write()).ok();
        });
        match spawned {
            Ok(_) => {
                self.set_status("Exporting…");
                self.export_jobs.push(ExportJob { success, open, done });
            }
            Err(e) => self.set_status(format!("Export failed: could not start the export: {e}")),
        }
    }

    /// Writes the autosave recovery copies on a thread of its own.
    pub(crate) fn start_recovery_write(&mut self) {
        let job = match self.recovery_job() {
            Ok(job) => job,
            Err(e) => return self.set_status(format!("Autosave failed: {e}")),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("sprixel-recovery".into()).spawn(move || {
            // If the app has gone, nothing is left to report to.
            tx.send(job.run()).ok();
        });
        match spawned {
            Ok(_) => self.recovery_write = Some(rx),
            Err(e) => self.set_status(format!("Autosave failed: could not start the write: {e}")),
        }
    }

    /// Reports the autosave write if it has finished. With `wait`, blocks until it has.
    pub(crate) fn poll_recovery(&mut self, wait: bool) {
        let Some(rx) = self.recovery_write.take() else { return };
        let outcome = if wait {
            rx.recv().ok()
        } else {
            match rx.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => {
                    self.recovery_write = Some(rx);
                    return;
                }
                Err(TryRecvError::Disconnected) => None,
            }
        };
        match outcome {
            Some(Ok(())) => {}
            Some(Err(e)) => self.set_status(format!("Autosave failed: {e}")),
            None => self.set_status("Autosave failed: the write stopped unexpectedly"),
        }
    }

    /// Reports the exports that have finished, and keeps the rest for later.
    pub(crate) fn poll_exports(&mut self) {
        let mut jobs = std::mem::take(&mut self.export_jobs);
        jobs.retain(|job| {
            let outcome = match job.done.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => Err("the export stopped unexpectedly".to_string()),
            };
            self.finish_export(job.success.clone(), job.open.clone(), outcome);
            false
        });
        self.export_jobs = jobs;
    }

    fn finish_export(&mut self, success: String, open: Option<PathBuf>, result: Result<(), String>) {
        match result {
            Ok(()) => {
                self.set_status(success);
                if let Some(path) = open {
                    if let Err(e) = platform::open_with_default_app(&path) {
                        self.set_status(format!("Could not open {}: {e}", path.display()));
                    }
                }
            }
            Err(e) => self.set_status(format!("Export failed: {e}")),
        }
    }

    /// Waits for every save and export still running, and records each one. Called before the window closes, so
    /// no file is left half written.
    pub(crate) fn finish_background(&mut self) {
        self.finish_pending_change(true);
        self.poll_save(true);
        self.poll_recovery(true);
        for job in std::mem::take(&mut self.export_jobs) {
            let result = job.done.recv().unwrap_or_else(|_| Err("the export stopped unexpectedly".to_string()));
            self.finish_export(job.success, job.open, result);
        }
    }

    /// Records a background save that has finished. With `wait`, blocks until it has. Does nothing while the save
    /// still runs, unless waiting.
    pub(crate) fn poll_save(&mut self, wait: bool) {
        let Some(job) = self.save_job.take() else { return };
        let outcome = if wait {
            job.done.recv().ok()
        } else {
            match job.done.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => {
                    self.save_job = Some(job);
                    return;
                }
                Err(TryRecvError::Disconnected) => None,
            }
        };
        let result = outcome.unwrap_or_else(|| Err("the save stopped unexpectedly".to_string()));
        self.record_save(job.path, result);
    }

    /// Makes a written save the sprite's file, or reports a failed one and brings back the unsaved marker.
    /// Returns whether the file was written.
    fn record_save(&mut self, path: PathBuf, result: Result<(), String>) -> bool {
        match result {
            Ok(()) => {
                self.name = Self::stem(&path);
                self.set_status(format!("Saved {}", path.display()));
                self.add_recent(&path);
                self.file = Some(path.clone());
                self.path = Some(path);
                // The write below must not overlap an autosave write still running.
                self.poll_recovery(true);
                if self.autosave && !crate::settings::recovery_files_of(&self.recovery_tag).is_empty() {
                    if let Err(e) = self.write_recovery() {
                        self.set_status(format!("Project saved, but could not update recovery files: {e}"));
                    }
                }
                true
            }
            Err(e) => {
                self.dirty = true;
                self.set_status(format!("Save failed: {e}"));
                false
            }
        }
    }

    /// Moves the selection so its top-left corner lies on the nearest grid line.
    pub(crate) fn align_selection_to_grid(&mut self) {
        let origin = match (&self.floating, self.selection) {
            (Some(f), _) => (f.x, f.y),
            (None, Some(s)) => (s.x, s.y),
            (None, None) => {
                self.set_status("Select something to align to the grid");
                return;
            }
        };
        let (dx, dy) = crate::align::to_grid(origin, self.grid_size as i32);
        if (dx, dy) == (0, 0) {
            self.set_status("Already on the grid");
        } else {
            self.move_floating(dx, dy);
            self.set_status(format!("Aligned to the {} px grid", self.grid_size));
        }
    }

    /// Moves the current layer's contents so `edge` lines up with the layer below (or the
    /// canvas, on the bottom layer). Refused if pixels would leave the canvas.
    pub(crate) fn align_cel(&mut self, edge: crate::align::Edge) {
        if self.layer_blocked() {
            return;
        }
        let Some(content) = self.cel().content_bounds() else {
            self.set_status("This layer is empty");
            return;
        };
        let reference = if self.layer == 0 {
            IRect::new(0, 0, self.doc.w as i32, self.doc.h as i32)
        } else {
            match self.doc.cel(self.frame, self.layer - 1).content_bounds() {
                Some(r) => r,
                None => {
                    self.set_status("The layer below is empty");
                    return;
                }
            }
        };
        let (dx, dy) = crate::align::offset_for(content, reference, edge);
        if (dx, dy) == (0, 0) {
            self.set_status(format!("Already aligned: {}", edge.label()));
            return;
        }
        match crate::align::shifted(self.cel(), dx, dy) {
            Some(moved) => {
                self.push_undo();
                *self.cel_mut() = moved;
                self.set_status(format!("Aligned layer: {}", edge.label()));
            }
            None => self.set_status("Moving the layer would push pixels off the canvas"),
        }
    }

    /// The sheet for the current options, rebuilt only when they change.
    pub(crate) fn sheet_preview(&mut self) -> Option<&Sheet> {
        let fresh = matches!(&self.sheet_cache, Some((opts, _)) if *opts == self.sheet);
        if !fresh {
            let built = sheet::build_with_palette(&self.doc, &self.palette, &self.name, &self.sheet);
            self.sheet_cache = Some((self.sheet.clone(), built));
        }
        self.sheet_cache.as_ref().map(|(_, s)| s)
    }

    /// Writes the sheet to `path` as a PNG, plus the JSON metadata when asked.
    /// The selected slice, if it is still there.
    pub fn slice_selected(&self) -> Option<usize> {
        self.slice_sel.filter(|&i| i < self.doc.slices.len())
    }

    /// Opens the properties dialog of slice `i`.
    pub fn open_slice_properties(&mut self, i: usize) {
        let Some(s) = self.doc.slices.get(i) else { return };
        let point =
            |p: Option<(i32, i32)>| p.map_or((String::new(), String::new()), |(x, y)| (x.to_string(), y.to_string()));
        let (px, py) = point(s.pivot);
        let (cx, cy) = point(s.centre);
        let fields = vec![
            s.name.clone(),
            s.rect.x.to_string(),
            s.rect.y.to_string(),
            s.rect.w.to_string(),
            s.rect.h.to_string(),
            px,
            py,
            cx,
            cy,
        ];
        self.modal = Some(Modal::new(ModalKind::SliceProperties(i), fields));
    }

    /// Writes the cel of each selected layer (folders left out) in the current frame as `NAME-NN-LAYER.EXT`, where
    /// NN is the layer's place in the stack and LAYER its name with characters that are awkward in file names
    /// replaced.
    pub(crate) fn export_layers_to(&mut self, path: &Path) {
        let dir = path.parent().unwrap_or_else(|| Path::new("")).to_path_buf();
        let stem = Self::stem(path);
        let ext = formats::extension_of(path);
        let layers: Vec<usize> = self.selected_layers().into_iter().filter(|&li| !self.doc.layers[li].folder).collect();
        if layers.is_empty() {
            self.set_status("Pick a layer with pixels to export");
            return;
        }
        // The file names are worked out now; the cels are composited and the files written in one background job, in
        // order, from a copy of the sprite.
        let mut files = Vec::with_capacity(layers.len());
        for li in layers {
            let tidy: String = self.doc.layers[li]
                .name
                .chars()
                .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' })
                .collect();
            let file = dir.join(format!("{stem}-{:02}-{}.{ext}", li + 1, tidy.trim()));
            files.push((file, li));
        }
        let written = files.len();
        let s = if written == 1 { "" } else { "s" };
        let success = format!("Exported {written} layer{s} as images beside {}", path.display());
        let (doc, frame) = (self.doc.clone(), self.frame);
        self.export_in_background(success, move || {
            for (file, li) in &files {
                formats::save_image(file, &doc.shown_cel(frame, *li))?;
            }
            Ok(())
        });
    }

    /// Adds one frame after the current frame for each image in `paths`, in file name order. Each picture goes on
    /// the current layer, shrunk to fit if it is bigger than the sprite and centred. Nothing changes if a file
    /// can't be read, or if the current layer is a folder or a tilemap.
    pub(crate) fn import_sequence(&mut self, paths: &[PathBuf]) {
        let layer = &self.doc.layers[self.layer];
        if layer.folder || layer.tilemap {
            self.set_status("Pick a picture layer to import the frames into");
            return;
        }
        if paths.is_empty() {
            return;
        }
        let mut paths = paths.to_vec();
        paths.sort();
        let mut images = Vec::with_capacity(paths.len());
        for path in &paths {
            match formats::load_image(path) {
                Ok(img) => images.push(img),
                Err(e) => {
                    self.set_status(format!("Could not import {}: {e}", path.display()));
                    return;
                }
            }
        }
        self.push_undo();
        let (w, h, n_layers) = (self.doc.w, self.doc.h, self.doc.layers.len());
        let duration = self.doc.frames[self.frame].duration;
        let first = self.frame + 1;
        let mut at = self.frame;
        for img in &images {
            let mut cels = crate::doc::blank_cels(w, h, n_layers);
            cels[self.layer] = Arc::new(fit_to_sprite(img, w, h));
            let frame = Frame {
                duration,
                cels,
                hidden: Vec::new(),
                links: Vec::new(),
                recolours: Vec::new(),
                grids: Vec::new(),
                cel_opacity: Vec::new(),
            };
            at = self.doc.insert_frame_after(at, frame);
        }
        self.frame = first;
        let n = images.len();
        let s = if n == 1 { "" } else { "s" };
        self.set_status(format!("Imported {n} frame{s} from {} files", paths.len()));
    }

    /// Adds the slices of a JSON file written by Export Slices. Nothing changes if the file is wrong.
    pub(crate) fn import_slices(&mut self, path: &Path) {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                self.set_status(format!("Could not read the slices: {e}"));
                return;
            }
        };
        match formats::slices_from_json(&text, self.doc.w, self.doc.h) {
            Err(e) => self.set_status(format!("Could not import the slices: {e}")),
            Ok(list) if list.is_empty() => self.set_status("The file has no slices"),
            Ok(list) => {
                self.push_undo();
                let n = list.len();
                self.doc.slices.extend(list);
                self.slice_sel = Some(self.doc.slices.len() - 1);
                let s = if n == 1 { "" } else { "s" };
                self.set_status(format!("Imported {n} slice{s}"));
            }
        }
    }

    /// Writes the texture atlas of the slices as a PNG, with its JSON beside it.
    pub(crate) fn export_atlas_to(&mut self, path: &Path) {
        if self.doc.slices.is_empty() {
            self.set_status("Make some slices first: the Slice tool draws them");
            return;
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let path = path.to_path_buf();
        let success = format!("Exported the texture atlas to {}", path.display());
        // The slices are packed and the atlas written on the export's thread, from a copy of the sprite.
        let doc = self.doc.clone();
        self.export_in_background(success, move || {
            let sheet = sheet::atlas(&doc).ok_or("Make some slices first: the Slice tool draws them")?;
            let json = sheet::atlas_metadata(&sheet, &name);
            formats::save_png(&path, &sheet.image)?;
            formats::write_atomically(&path.with_extension("json"), json.as_bytes()).map_err(|e| e.to_string())
        });
    }

    pub(crate) fn export_sheet_to(&mut self, path: &Path) {
        let opts = self.sheet.clone();
        let path = path.to_path_buf();
        let image_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let success = format!("Exported sprite sheet {}", path.display());
        // The sheet opens in the default app once it is written, if the options ask for that.
        let open = opts.open.then(|| path.clone());
        // The sheet is the preview's, when that is up to date; otherwise it is built on the export's thread from
        // copies of the sprite, palette and name.
        let cached = match &self.sheet_cache {
            Some((cached_opts, sheet)) if *cached_opts == opts => Some(sheet.clone()),
            _ => None,
        };
        let (doc, palette, name) = (self.doc.clone(), self.palette.clone(), self.name.clone());
        self.start_export(success, open, move || {
            let sheet = cached.unwrap_or_else(|| sheet::build_with_palette(&doc, &palette, &name, &opts));
            formats::save_png(&path, &sheet.image)?;
            if !opts.json {
                return Ok(());
            }
            let json = sheet::metadata(&sheet, &doc, &opts, &image_name);
            formats::write_atomically(&path.with_extension("json"), json.as_bytes()).map_err(|e| e.to_string())
        });
    }

    /// Starts a check for a newer release in the background. `manual` is true for the About button.
    pub fn start_update_check(&mut self, manual: bool) {
        self.updates.start(env!("CARGO_PKG_VERSION"), manual);
    }

    /// Opens a web address in the default browser, reporting a failure in the status line.
    fn open_link(&mut self, url: &str) {
        if let Err(e) = platform::open_with_default_app(std::path::Path::new(url)) {
            self.set_status(format!("Could not open {url}: {e}"));
        }
    }

    /// Opens a save dialog for an export of type `ext`, suggesting the sprite's name with `suffix`.
    fn export_dialog(&mut self, purpose: DialogFor, title: &str, suffix: &str, ext: &str) -> bool {
        let upper = ext.to_uppercase();
        let name = format!("{}{suffix}.{ext}", self.name);
        self.ask_file(purpose, || platform::save_file_dialog(title, &[(&upper, &[ext])], &name))
    }

    /// Adds the layers of a file above the current layer: a PNG as one layer holding the image, centred
    /// and shrunk to fit if it is bigger than the sprite, in the current frame; or every layer of a
    /// .sprixel or Aseprite file, fitted like pasted layers.
    pub(crate) fn import_layers(&mut self, path: &Path) {
        self.import_layers_as(path, false);
    }

    /// `import_layers`, with a PNG's layer made a reference layer when `reference` is set.
    pub(crate) fn import_layers_as(&mut self, path: &Path, reference: bool) {
        let name = path.file_stem().map_or_else(|| "Imported".to_string(), |s| s.to_string_lossy().into_owned());
        let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let mut note = String::new();
        let items: Result<Vec<crate::layers::StackedLayer>, String> = match ext.as_str() {
            "png" => formats::load_image(path).map(|mut img| {
                let (w, h, nf) = (self.doc.w, self.doc.h, self.doc.frames.len());
                if img.w > w || img.h > h {
                    // Shrink it to fit, keeping its shape.
                    let s = (w as f64 / img.w as f64).min(h as f64 / img.h as f64);
                    let nw = ((img.w as f64 * s).round() as usize).clamp(1, w);
                    let nh = ((img.h as f64 * s).round() as usize).clamp(1, h);
                    note = format!(" (the {} × {} image is shrunk to {nw} × {nh} to fit)", img.w, img.h);
                    img = img.shrunk(nw, nh);
                }
                // The image goes in the middle of the sprite.
                let mut cel = Image::new(w, h);
                cel.stamp(&img, (w as i32 - img.w as i32) / 2, (h as i32 - img.h as i32) / 2);
                let mut cels = crate::doc::blank_cels(w, h, nf);
                cels[self.frame] = Arc::new(cel);
                vec![crate::layers::StackedLayer {
                    layer: Layer { reference, ..Layer::new(name) },
                    cels,
                    hidden: vec![false; nf],
                    links: vec![None; nf],
                    grids: vec![None; nf],
                    cel_opacity: vec![255; nf],
                }]
            }),
            "sprixel" => formats::load_project(path).map(|(s, _)| s.copy_layers(0..s.layers.len())),
            "ase" | "aseprite" => formats::load_aseprite(path).map(|(s, _)| s.copy_layers(0..s.layers.len())),
            _ => Err("layers come from image, .sprixel and Aseprite files".into()),
        };
        match items {
            Ok(items) if !items.is_empty() => {
                self.push_undo();
                let at = self.doc.block(self.layer).end;
                let depth = self.doc.layers[self.layer].depth;
                let n = items.len();
                self.layer = self.doc.paste_layers(at, depth, items);
                let s = if n == 1 { "" } else { "s" };
                self.set_status(format!("Imported {n} layer{s} from {}{note}", path.display()));
            }
            Ok(_) => self.set_status("That file has no layers"),
            Err(e) => self.set_status(format!("Could not import layers: {e}")),
        }
    }

    /// Flips or turns the cells under the selection on the current tilemap layer, in the current frame.
    pub(crate) fn turn_tilemap_block(&mut self, op: u32) {
        if !self.doc.layers[self.layer].tilemap {
            self.set_status("Select a tilemap layer first");
            return;
        }
        let Some(rect) = self.selection else {
            self.set_status("Select some cells first");
            return;
        };
        let Some(block) = self.doc.cells_in(rect) else {
            self.set_status("The selection covers no cells");
            return;
        };
        self.push_undo();
        match self.doc.turn_block(self.frame, self.layer, block, op) {
            Ok(()) => self.set_status("Moved the selected cells"),
            Err(e) => {
                // Nothing changed, so the step pushed for it is dropped again.
                self.discard_undo_step();
                self.set_status(e);
            }
        }
    }

    /// Turns the chosen tile by `op` (a flip, or a quarter turn), keeping its tile. The orientation is kept
    /// for the next tile chosen. A turn needs square tiles.
    pub(crate) fn turn_tile_brush(&mut self, op: u32) {
        let Some(ts) = &self.doc.tileset else {
            self.set_status("There is no tileset: Layer › Convert to Tilemap… makes one");
            return;
        };
        if op & crate::tilemap::TILE_TURN != 0 && ts.w != ts.h {
            self.set_status("Turning a tile needs square tiles");
            return;
        }
        let idx = crate::tilemap::tile_index(self.tile_brush);
        self.tile_brush = idx | crate::tilemap::then(self.tile_brush, op);
    }

    /// Reads a PNG sheet of tiles, then asks for the tile size to cut it into.
    pub(crate) fn import_tileset_sheet(&mut self, path: &Path) {
        match formats::load_image(path) {
            Ok(sheet) => {
                self.tileset_sheet = Some(sheet);
                self.modal = Some(Modal::new(ModalKind::TilesetSize, vec!["16".into(), "16".into()]));
            }
            Err(e) => self.set_status(format!("Could not import tileset: {e}")),
        }
    }

    /// Puts `tool`, which was just left, at the front of the recent tools.
    pub(crate) fn remember_tool(&mut self, tool: Tool) {
        let current = self.tool;
        self.recent_tools.retain(|&t| t != tool && t != current);
        self.recent_tools.insert(0, tool);
        self.recent_tools.truncate(5);
    }

    /// Whether the text font is an outline font, sized in pixels, rather than one scaled by whole blocks.
    pub(crate) fn text_font_is_outline(&self) -> bool {
        self.text_font.as_deref().is_some_and(|p| !crate::fonts::is_bitmap(p))
    }

    /// Uses `font` for text (None is the built-in pixel font), keeping the size meaningful for its kind.
    pub(crate) fn set_text_font(&mut self, font: Option<std::path::PathBuf>) {
        self.text_font = font;
        if self.text_font_is_outline() && self.text_size < crate::tools::OUTLINE_SIZE_MIN {
            self.text_size = crate::tools::OUTLINE_SIZE_DEFAULT;
        } else if !self.text_font_is_outline() && self.text_size > crate::tools::PIXEL_SIZE_MAX {
            self.text_size = 1;
        }
        self.restyle_text();
    }

    fn import_font_from(&mut self, path: &Path) {
        let Some(dir) = crate::fonts::imported_dir() else {
            self.set_status("There is no folder to keep imported fonts in");
            return;
        };
        match self.fonts.import(path, &dir) {
            Ok(dest) => {
                let name = crate::fonts::label(&dest);
                self.set_text_font(Some(dest));
                self.set_status(format!("Imported the font {name}"));
            }
            Err(e) => self.set_status(e),
        }
    }

    pub(crate) fn import_palette(&mut self) {
        self.ask_file(DialogFor::ImportPalette, || {
            platform::open_file_dialog("Import Palette", &[("Palettes", &["gpl", "hex", "png"])])
        });
    }

    fn import_palette_from(&mut self, path: &Path) {
        match crate::palette::load_palette(path) {
            Ok(p) => {
                self.push_undo_with_palette();
                self.set_status(format!("Imported {} colours", p.len()));
                self.remember_palette();
                self.palette = p;
                self.palette_replaced();
                self.palette_sel = 0;
                self.dirty = true;
            }
            Err(e) => self.set_status(format!("Could not import palette: {e}")),
        }
    }

    pub(crate) fn export_palette(&mut self) {
        let filters: &[(&str, &[&str])] = &[("GIMP palette", &["gpl"]), ("Hex list", &["hex"])];
        let name = format!("{}.gpl", self.name);
        self.ask_file(DialogFor::ExportPalette, || platform::save_file_dialog("Export Palette", filters, &name));
    }

    /// Runs `action` now, or asks first when there are unsaved changes.
    fn guard(&mut self, action: Pending) {
        if self.dirty {
            self.modal = Some(Modal::new(ModalKind::Confirm(action), vec![]));
        } else {
            self.proceed(action);
        }
    }

    fn proceed(&mut self, action: Pending) {
        match action {
            Pending::ReassignShortcut { .. } => {}
            Pending::New => {
                let f = vec![self.doc.w.to_string(), self.doc.h.to_string()];
                self.modal = Some(Modal::new(ModalKind::NewSprite, f));
            }
            Pending::Open => self.open_dialog(),
            Pending::OpenRecent(i) => {
                if let Some(path) = self.recent.get(i).cloned() {
                    if path.exists() {
                        self.open_path(&path);
                    } else {
                        self.recent.remove(i);
                        self.settings_dirty = true;
                        self.set_status(format!("{} no longer exists", path.display()));
                    }
                }
            }
            Pending::CloseTab => self.close_tab(),
            Pending::Quit => {
                // Ask about each document with unsaved changes in turn.
                if self.dirty {
                    self.modal = Some(Modal::new(ModalKind::Confirm(Pending::Quit), vec![]));
                } else if let Some(i) = self.tabs.iter().position(|t| t.as_ref().is_some_and(|d| d.dirty)) {
                    self.switch_tab(i);
                    self.modal = Some(Modal::new(ModalKind::Confirm(Pending::Quit), vec![]));
                } else {
                    self.quit = true;
                }
            }
        }
    }

    // ------------------------------------------------------------ commands

    /// Whether the palette preset is a file the user saved.
    pub fn is_user_preset(p: &crate::palette::PalettePreset) -> bool {
        crate::palette::user_palette_dir().is_some_and(|d| crate::palette::is_in_dir(p, &d))
    }

    /// Whether a command would change the palette (or the colours of the sprite that come from it).
    fn changes_palette(cmd: &Cmd) -> bool {
        use Cmd::*;
        matches!(
            cmd,
            PaletteAdd
                | PaletteHarmony(_)
                | PaletteRamp
                | PaletteResize
                | PaletteRemove
                | PalettePaste
                | PaletteReplace
                | PaletteEdit
                | PaletteReset
                | PaletteMove(..)
                | PaletteSort(_)
                | PaletteSectionNew
                | PaletteSectionRename
                | PaletteSectionRemove
                | PaletteSectionClear
                | PaletteHistory(_)
                | FrameRecolour
                | FrameRecolourClear
                | PalettePreset(_)
                | PaletteImport
                | PaletteFromSprite
                | ReduceColours
        )
    }

    /// The chord a rebindable command answers to now: its changed shortcut, or else its built-in one.
    pub fn shortcut_of(&self, id: &str) -> Option<Chord> {
        match self.shortcut_overrides.iter().find(|(i, _)| i == id) {
            Some((_, c)) => *c,
            None => REBINDABLE.iter().find(|(i, _, _, _)| *i == id).and_then(|(_, _, _, c)| *c),
        }
    }

    /// What a pressed chord means because of the shortcut changes. `Some(Some(cmd))` runs a command that now has
    /// this chord; `Some(None)` does nothing, since the chord was the built-in shortcut of a command that moved;
    /// `None` leaves the key to the built-in shortcuts.
    pub(crate) fn rebound_command(&self, chord: Chord) -> Option<Option<Cmd>> {
        let now = REBINDABLE.iter().find(|(id, _, _, _)| self.shortcut_of(id) == Some(chord));
        if let Some((_, _, cmd, _)) = now {
            return Some(Some(*cmd));
        }
        let moved = REBINDABLE
            .iter()
            .any(|(id, _, _, default)| *default == Some(chord) && self.shortcut_overrides.iter().any(|(i, _)| i == id));
        moved.then_some(None)
    }

    /// Gives command `id` the shortcut `chord`. Refused when the key cannot be shown, or when another command
    /// already has it; the built-in shortcut of a command is restored by setting that again.
    #[cfg(test)]
    pub fn set_shortcut(&mut self, id: &str, chord: Chord) -> Result<(), String> {
        if let Some((other, _, _, _)) =
            REBINDABLE.iter().find(|(i, _, _, _)| *i != id && self.shortcut_of(i) == Some(chord))
        {
            return Err(format!("{} is already used by another command ({other})", chord.text()));
        }
        self.assign_shortcut(id, chord, None)
    }

    /// Gives command `id` the shortcut `chord`, and clears `clear` (another command's shortcut, when the user
    /// accepted taking it from that command). The checks for the key and the command are made here.
    fn assign_shortcut(&mut self, id: &str, chord: Chord, clear: Option<&str>) -> Result<(), String> {
        let Some((_, _, _, default)) = REBINDABLE.iter().find(|(i, _, _, _)| *i == id) else {
            return Err(format!("there is no command called {id}"));
        };
        if chord.key.name().is_none() {
            return Err("that key cannot be used in a shortcut".into());
        }
        if let Some((other, _, _, _)) =
            REBINDABLE.iter().find(|(i, _, _, _)| *i != id && Some(*i) != clear && self.shortcut_of(i) == Some(chord))
        {
            return Err(format!("{} is already used by another command ({other})", chord.text()));
        }
        self.shortcut_overrides.retain(|(i, _)| i != id);
        if let Some(other) = clear {
            // Recorded as having no shortcut, so the built-in one of that command does not come back.
            self.shortcut_overrides.retain(|(i, _)| i != other);
            self.shortcut_overrides.push((other.to_string(), None));
        }
        if Some(chord) != *default {
            self.shortcut_overrides.push((id.to_string(), Some(chord)));
        }
        self.settings_dirty = true;
        Ok(())
    }

    /// Makes the shortcut `chord` the one of rebindable command `target`, taking it from `other` (which then has
    /// no shortcut). Used once the user has accepted the reassignment.
    fn reassign_shortcut(&mut self, target: usize, other: usize, chord: Chord) -> Result<(), String> {
        let (Some(t), Some(o)) = (REBINDABLE.get(target), REBINDABLE.get(other)) else {
            return Err("There is no such command".into());
        };
        self.assign_shortcut(t.0, chord, Some(o.0))?;
        self.set_status(format!("{} is now {}; {} has no shortcut", t.1, chord.text(), o.1));
        Ok(())
    }

    /// Starts changing the shortcut of rebindable command `i`: the next key that can be a shortcut becomes it.
    pub(crate) fn begin_shortcut_change(&mut self, i: usize) {
        match REBINDABLE.get(i) {
            Some((_, label, _, _)) => {
                self.shortcut_change = Some(i);
                self.set_status(format!(
                    "Press the new shortcut for {label}  ·  Backspace restores it  ·  Esc cancels"
                ));
            }
            None => self.set_status("There is no such command"),
        }
    }

    /// Takes the key presses while a shortcut is being changed. The first key that can be a shortcut becomes it;
    /// Esc cancels, and Backspace puts the built-in shortcut back. A shortcut another command has is not taken, and
    /// the change stays open so another key can be tried.
    fn shortcut_change_keys(&mut self, inp: &Input) {
        let Some(i) = self.shortcut_change else { return };
        let Some((id, label, _, _)) = REBINDABLE.get(i).copied() else {
            self.shortcut_change = None;
            return;
        };
        for &k in &inp.keys {
            if k == Key::Escape {
                self.shortcut_change = None;
                self.set_status("Shortcut change cancelled");
                return;
            }
            if k == Key::Backspace {
                self.shortcut_change = None;
                self.shortcut_overrides.retain(|(x, _)| x != id);
                self.settings_dirty = true;
                self.set_status(format!("{label} is back to its built-in shortcut"));
                return;
            }
            if k.name().is_none() {
                continue;
            }
            let chord = Chord::new(k, inp.ctrl, inp.shift, inp.alt);
            // A shortcut another command has is offered to the user, who decides whether to take it.
            if let Some(other) =
                REBINDABLE.iter().position(|(i, _, _, _)| *i != id && self.shortcut_of(i) == Some(chord))
            {
                if let Some(target) = REBINDABLE.iter().position(|(i, _, _, _)| *i == id) {
                    self.shortcut_change = None;
                    let pending = Pending::ReassignShortcut { target, other, chord };
                    // The shortcut dialog stays open under the question, rather than being replaced by it.
                    let behind = match self.modal.take() {
                        Some(m) if m.kind == ModalKind::ChangeShortcuts => Some(m),
                        other_dialog => {
                            self.modal = other_dialog;
                            None
                        }
                    };
                    self.modal_behind = behind;
                    self.modal = Some(Modal::new(ModalKind::Confirm(pending), vec![]));
                }
                return;
            }
            match self.assign_shortcut(id, chord, None) {
                Ok(()) => {
                    self.shortcut_change = None;
                    self.set_status(format!("{label} is now {}", chord.text()));
                    return;
                }
                Err(e) => self.set_status(e),
            }
        }
    }

    /// Reads the saved shortcut profiles again from their folder.
    pub(crate) fn refresh_shortcut_profiles(&mut self) {
        self.shortcut_profiles =
            self.shortcut_profile_dir.as_deref().map(crate::settings::list_shortcut_profiles).unwrap_or_default();
    }

    fn shortcut_profile_path(&self, name: &str) -> Option<PathBuf> {
        self.shortcut_profile_dir.as_ref().map(|d| d.join(format!("{name}.txt")))
    }

    /// Saves every rebindable command's current shortcut, changed or not, as the profile `name`.
    pub(crate) fn save_shortcut_profile(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim().to_string();
        if !crate::settings::valid_profile_name(&name) {
            return Err("Use 1 to 40 letters, digits, spaces, dashes or underscores for the profile's name".into());
        }
        let path = self.shortcut_profile_path(&name).ok_or("there is no folder to keep shortcut profiles in")?;
        // Only the shortcuts that differ from the built-in ones are saved; the rest come back by themselves.
        let entries: Vec<(String, Option<Chord>)> = REBINDABLE
            .iter()
            .filter_map(|(id, _, _, default)| {
                let now = self.shortcut_of(id);
                (now != *default).then(|| (id.to_string(), now))
            })
            .collect();
        crate::settings::write_shortcut_profile(&path, &entries)?;
        self.refresh_shortcut_profiles();
        self.set_status(format!("Saved the shortcut profile {name}"));
        Ok(())
    }

    /// Makes saved profile `i` the current shortcuts. A profile whose shortcuts clash with each other is refused,
    /// and the current shortcuts are kept.
    pub(crate) fn use_shortcut_profile(&mut self, i: usize) {
        let Some(name) = self.shortcut_profiles.get(i).cloned() else { return };
        let Some(path) = self.shortcut_profile_path(&name) else { return };
        let saved = match crate::settings::read_shortcut_profile(&path) {
            Ok(saved) => saved,
            Err(e) => {
                self.set_status(e);
                return;
            }
        };
        // Each command's shortcut under the profile: the one it saves, or else its built-in one (none for a
        // command that has no built-in shortcut).
        let effective: Vec<(String, Option<Chord>)> = REBINDABLE
            .iter()
            .map(|(id, _, _, default)| {
                let chord = saved.iter().find(|(x, _)| x == id).map(|(_, c)| *c).unwrap_or(*default);
                (id.to_string(), chord)
            })
            .collect();
        let taken = |c: &Option<Chord>| c.is_some_and(|c| effective.iter().filter(|(_, d)| *d == Some(c)).count() > 1);
        if let Some(j) = (0..effective.len()).find(|&j| taken(&effective[j].1)) {
            let text = effective[j].1.map(|c| c.text()).unwrap_or_default();
            self.set_status(format!("The profile {name} gives two commands {text}; it was not used"));
            return;
        }
        self.shortcut_overrides = effective
            .into_iter()
            .filter_map(|(id, c)| {
                let differs = REBINDABLE.iter().any(|(x, _, _, d)| *x == id.as_str() && *d != c);
                differs.then_some((id, c))
            })
            .collect();
        self.settings_dirty = true;
        self.set_status(format!("Using the shortcut profile {name}"));
    }

    /// Deletes saved profile `i`.
    pub(crate) fn delete_shortcut_profile(&mut self, i: usize) {
        let Some(name) = self.shortcut_profiles.get(i).cloned() else { return };
        let Some(path) = self.shortcut_profile_path(&name) else { return };
        match std::fs::remove_file(&path) {
            Ok(()) => {
                self.refresh_shortcut_profiles();
                self.set_status(format!("Deleted the shortcut profile {name}"));
            }
            Err(e) => self.set_status(format!("Could not delete the profile {name}: {e}")),
        }
    }

    /// The shortcut the command `cmd` answers to, if it is one of the rebindable commands.
    #[cfg(test)]
    pub(crate) fn shortcut_for_cmd(&self, cmd: Cmd) -> Option<Chord> {
        let (id, _, _, _) = REBINDABLE.iter().find(|(_, _, c, _)| *c == cmd)?;
        self.shortcut_of(id)
    }

    /// The current shortcut of rebindable command `id`, as a person reads it. Empty for an unknown command.
    pub fn shortcut_label(&self, id: &str) -> String {
        self.shortcut_of(id).map(|c| c.label()).unwrap_or_default()
    }

    /// The shortcut text a menu row shows: a rebindable command's current one, a row that changes a shortcut shows
    /// the one it is changing, and anything else keeps the text the row was made with.
    pub(crate) fn shortcut_text(&self, cmd: Cmd, built_in: &str) -> String {
        if let Cmd::ShortcutChange(i) = cmd {
            if let Some((id, _, _, _)) = REBINDABLE.get(i) {
                return self.shortcut_of(id).map(|c| c.text()).unwrap_or_default();
            }
        }
        // A command in the table shows the shortcut it has now, which may be none.
        match REBINDABLE.iter().find(|(_, _, c, _)| *c == cmd) {
            Some((id, _, _, _)) => self.shortcut_of(id).map(|c| c.label()).unwrap_or_default(),
            None => built_in.to_string(),
        }
    }

    /// Puts every rebindable command back to its built-in shortcut.
    pub(crate) fn reset_shortcuts(&mut self) {
        self.shortcut_overrides.clear();
        self.settings_dirty = true;
    }

    pub fn run(&mut self, cmd: Cmd) {
        if self.pending_change.is_some() {
            self.set_status("Still working on the last change");
            return;
        }
        self.step_label = crate::history::step_name(cmd);
        let tool_before = self.tool;
        self.run_command(cmd);
        if self.tool != tool_before {
            self.remember_tool(tool_before);
        }
        self.step_label = "Edit";
        self.refresh_preview();
    }

    fn run_command(&mut self, cmd: Cmd) {
        use Cmd::*;
        if self.palette_locked && Self::changes_palette(&cmd) {
            self.set_status(PALETTE_LOCKED_MSG);
            return;
        }
        self.snap_due = true;
        // A polygon in progress is completed before anything that would change
        // which picture it is drawn on, or the tool.
        if self.polygon.is_some() && matches!(cmd, SetTool(_) | Undo | Redo | LayerSelect(_) | FrameSelect(_)) {
            self.finish_polygon();
        }
        // Handles over the selection are dropped (not applied) before anything that would change
        // the selection or the picture under it.
        if self.transform.is_some()
            && matches!(cmd, SetTool(_) | Undo | Redo | LayerSelect(_) | FrameSelect(_) | Deselect)
        {
            self.transform = None;
        }
        if self.lasso.is_some() && matches!(cmd, SetTool(_) | Undo | Redo | LayerSelect(_) | FrameSelect(_)) {
            self.finish_lasso();
        }
        if self.curve.is_some() && matches!(cmd, SetTool(_) | Undo | Redo | LayerSelect(_) | FrameSelect(_)) {
            self.finish_curve();
        }
        if self.bezier.is_some() && matches!(cmd, SetTool(_) | Undo | Redo | LayerSelect(_) | FrameSelect(_)) {
            self.finish_bezier();
        }
        if self.text_draft.is_some() && matches!(cmd, SetTool(_) | Undo | Redo | LayerSelect(_) | FrameSelect(_)) {
            self.finish_text();
        }
        let keeps_floating = matches!(
            cmd,
            Nudge(..)
                | ZoomIn
                | ZoomOut
                | ZoomFit
                | ZoomActual
                | SetZoom(_)
                | SetUiScale(_)
                | ToggleGrid
                | ToggleTileGrid
                | SetTiling(_)
                | ToggleTilePreview
                | ToggleSnapGrid
                | ToggleSplitView
                | ToggleRulers
                | ToggleTransparent
                | ToggleOnion
                | ToggleOnionCurrentOnly
                | CycleOnionMode
                | ToggleOnionInFront
                | AdjustOnionBefore(_)
                | AdjustOnionAfter(_)
                | AdjustOnionOpacity(_)
                | OnionReset
                | OnionColour
                | Undo
                | Redo
                | Copy
                | Cut
                | Delete
                | Shortcuts
                | About
                | SetTool(Tool::Move)
                | SwapColors
                | PaletteAdd
                | PaletteHarmony(_)
                | PaletteEdit
                | PaletteRemove
                | PaletteReset
                | SetDefaultPalette
                | ResetDefaultPalette
                | PalettePreset(_)
                | BrushSmaller
                | BrushBigger
                | ToggleMirrorX
                | ToggleMirrorY
                | ToggleFilled
                | TogglePixelPerfect
                | ToggleContiguous
                | ToggleFillDiagonal
                | ToggleShadeInk
                | EditShadeRamp
                | AdjustMirrorAxisX(_)
                | AdjustMirrorAxisY(_)
                | ResetMirrorAxes
                | ToggleOutlineInner
                | ImportDitherPattern
                | ResetDitherPattern
                | AdjustDither(_)
                | TextSmaller
                | TextBigger
                | ToggleTextBackground
                | SetTextFont(_)
                | SetTextAlign(_)
                | SetTheme(_)
                | ToggleRestoreSession
                | ToggleFullscreen
                | ToggleMaximize
                | Minimize
                | ToggleTitleBar
                | TogglePanelFloat(_)
                | NewWindow
                | PreviewWindow
                | Preferences
                | OnionSkinSettings
                | ResetLayout
                | SaveLayout
                | UseLayout(_)
                | DeleteLayout
                | CommandSearch
        );
        if !keeps_floating {
            self.commit_floating();
        }
        let last_layer = self.doc.layers.len() - 1;
        let last_frame = self.doc.frames.len() - 1;
        match cmd {
            // Opening never discards anything (it uses a new tab), so no prompt.
            New => self.proceed(Pending::New),
            Open => self.proceed(Pending::Open),
            OpenRecent(i) => self.proceed(Pending::OpenRecent(i)),
            CloseTab => self.guard(Pending::CloseTab),
            CloseTabAt(i) => {
                self.switch_tab(i);
                self.guard(Pending::CloseTab);
            }
            ReopenClosed => self.reopen_closed(),
            RecoveryManager => self.recovery_manager(),
            SwitchTab(i) => self.switch_tab(i),
            NextTab => self.switch_tab((self.active_tab + 1) % self.tabs.len()),
            PrevTab => self.switch_tab((self.active_tab + self.tabs.len() - 1) % self.tabs.len()),
            ToggleFullscreen => self.window_requests.push(WindowRequest::ToggleFullscreen),
            ToggleMaximize => self.window_requests.push(WindowRequest::ToggleMaximize),
            Minimize => self.window_requests.push(WindowRequest::Minimize),
            NewWindow => self.window_requests.push(WindowRequest::OpenWindow),
            PreviewWindow => self.open_preview_window = true,
            TogglePanelFloat(k) => {
                let l = &mut self.panels.layout;
                if matches!(l.dock_of(k), Dock::Floating(_)) {
                    l.dock_panel(k, Dock::Right, usize::MAX);
                } else {
                    let (w, h) = k.float_size();
                    l.dock[k as usize] = Dock::Floating(Rect::new(420, 180, w, h));
                }
                self.settings_dirty = true;
            }
            TogglePanelVisible(k) => {
                self.panels.layout.toggle_hidden(k);
                self.settings_dirty = true;
            }
            ToggleTitleBar => {
                self.custom_title_bar = !self.custom_title_bar;
                self.window_requests.push(WindowRequest::SetDecorations(!self.custom_title_bar));
                self.settings_dirty = true;
            }
            DuplicateSprite => {
                let (copy, name) = (self.doc.clone(), format!("{} copy", self.name));
                self.open_tab_slot(true);
                self.reset_document(copy, None, name);
                self.dirty = true;
            }
            ClearRecent => {
                self.recent.clear();
                self.settings_dirty = true;
            }
            Save => {
                self.save(false, None);
            }
            SaveAs => {
                self.save(true, None);
            }
            ExportPng => {
                let name = format!("{}.png", self.name);
                self.ask_file(DialogFor::ExportPng, || {
                    platform::save_file_dialog("Export Image", IMAGE_FILTERS, &name)
                });
            }
            ExportSequence(selected) => {
                let name = format!("{}.png", self.name);
                let title = "Export Frames as Images";
                self.ask_file(DialogFor::ExportSequence(selected), || {
                    platform::save_file_dialog(title, IMAGE_FILTERS, &name)
                });
            }
            ExportSlices => {
                self.export_dialog(DialogFor::ExportSlices, "Export Slices", "-slices", "json");
            }
            ImportSequence => {
                let filters: &[(&str, &[&str])] = &[("Images", formats::IMAGE_EXTENSIONS)];
                self.ask_file(DialogFor::ImportSequence, || {
                    platform::open_files_dialog("Import Image Sequence", filters)
                });
            }
            ImportSlices => {
                let filters: &[(&str, &[&str])] = &[("Slices", &["json"])];
                self.ask_file(DialogFor::ImportSlices, || platform::open_file_dialog("Import Slices", filters));
            }
            ExportAtlas => {
                self.export_dialog(DialogFor::ExportAtlas, "Export Texture Atlas", "-atlas", "png");
            }
            SliceProperties => match self.slice_selected() {
                Some(i) => self.open_slice_properties(i),
                None => self.set_status("Select a slice first: the Slice tool selects one"),
            },
            SliceDelete => match self.slice_selected() {
                Some(i) => {
                    self.push_undo();
                    self.doc.remove_slice(i);
                    self.slice_sel = None;
                    self.set_status("Deleted the slice");
                }
                None => self.set_status("Select a slice first: the Slice tool selects one"),
            },
            SliceFromSelection => match self.selection {
                Some(r) => {
                    self.push_undo();
                    match self.doc.add_slice(r) {
                        Some(i) => {
                            self.slice_sel = Some(i);
                            self.set_status(format!("Made {}", self.doc.slices[i].name));
                        }
                        None => {
                            self.discard_undo_step();
                            self.set_status("The selection is off the sprite");
                        }
                    }
                }
                None => self.set_status("Select an area first"),
            },
            ExportSheet => {
                self.sheet_cache = None;
                self.modal = Some(Modal::new(ModalKind::SheetExport, Vec::new()));
            }
            ExportGif => self.modal = Some(Modal::new(ModalKind::GifScale, vec!["4".into()])),
            Quit => self.proceed(Pending::Quit),

            Undo => self.undo(),
            Redo => self.redo(),
            Copy => self.copy(false),
            Cut => self.copy(true),
            Paste => self.paste(),
            Delete => self.delete_selection(),
            ClearCanvas => {
                // Every layer's pixels in the current frame. Undo brings them back.
                self.push_undo();
                let all = self.doc.bounds();
                for cel in &mut self.doc.frames[self.frame].cels {
                    Arc::make_mut(cel).clear_rect(all);
                }
                self.dirty = true;
            }
            SelectAll => {
                self.selection = Some(self.doc.bounds());
                self.selection_mask = None;
            }
            SelectContour => self.select_contour(),
            AlignSelectionToGrid => self.align_selection_to_grid(),
            AlignCel(edge) => self.align_cel(edge),
            InvertSelection => self.invert_selection(),
            ExpandSelection => {
                self.modal = Some(Modal::new(ModalKind::GrowSelection { contract: false }, vec!["1".to_string()]))
            }
            ContractSelection => {
                self.modal = Some(Modal::new(ModalKind::GrowSelection { contract: true }, vec!["1".to_string()]))
            }
            InvertColours => self.colours_command(crate::adjust::invert),
            Desaturate => self.colours_command(crate::adjust::desaturate),
            Sharpen => self.filter_command(|img| crate::effects::convolve(img, &crate::effects::SHARPEN)),
            Blur => self.filter_command(|img| crate::effects::convolve(img, &crate::effects::BLUR)),
            Pixelate => self.modal = Some(Modal::new(ModalKind::Pixelate, vec!["8".to_string()])),
            Outline => {
                let colour = self.primary;
                self.filter_command(move |img| crate::effects::outline(img, colour));
            }
            DropShadow => self.filter_command(|img| crate::effects::drop_shadow(img, 1, 1)),
            Glow => {
                let colour = self.primary;
                self.filter_command(move |img| crate::effects::glow(img, 2, colour));
            }
            Noise => self.modal = Some(Modal::new(ModalKind::Noise, vec!["20".to_string()])),
            PipelineAdd(filter) => {
                self.pipeline.push(filter);
                let n = self.pipeline.len();
                self.set_status(format!("Added {} to the pipeline: {n} steps", filter.name()));
            }
            PipelineRemoveLast => match self.pipeline.pop() {
                Some(filter) => self.set_status(format!("Removed {} from the pipeline", filter.name())),
                None => self.set_status("The pipeline is empty"),
            },
            PipelineRun => self.run_pipeline(),
            PipelineClear => {
                self.pipeline.clear();
                self.set_status("Cleared the pipeline");
            }
            PipelineShow => self.modal = Some(Modal::new(ModalKind::Pipeline, vec![])),
            HistoryGoto(node) => self.go_to_state(node, "Went to a step in the history"),
            LayerEffectAdd(filter) => {
                if let Some(msg) = self.layer_effects_unavailable() {
                    self.set_status(msg);
                } else {
                    self.push_undo();
                    self.doc.layers[self.layer].effects.push(filter);
                    let n = self.doc.layers[self.layer].effects.len();
                    self.set_status(format!("Added {} to this layer: {n} effects", filter.name()));
                }
            }
            LayerEffectRemoveLast => match self.doc.layers[self.layer].effects.last().copied() {
                Some(filter) => {
                    self.push_undo();
                    self.doc.layers[self.layer].effects.pop();
                    self.set_status(format!("Removed {} from this layer", filter.name()));
                }
                None => self.set_status("This layer has no effects"),
            },
            LayerEffectClear => {
                if self.doc.layers[self.layer].effects.is_empty() {
                    self.set_status("This layer has no effects");
                } else {
                    self.push_undo();
                    self.doc.layers[self.layer].effects.clear();
                    self.set_status("Cleared this layer's effects");
                }
            }
            LayerEffectApply => {
                let li = self.layer;
                let effects = self.doc.layers[li].effects.clone();
                if effects.is_empty() {
                    self.set_status("This layer has no effects to apply");
                } else {
                    self.push_undo();
                    for f in 0..self.doc.frames.len() {
                        let baked = crate::effects::run_pipeline(&effects, &self.doc.frames[f].cels[li]);
                        self.doc.frames[f].cels[li] = Arc::new(baked);
                    }
                    self.doc.layers[li].effects.clear();
                    self.set_status("Applied this layer's effects to its pixels");
                }
            }
            GradientMap => {
                let (dark, light) = (self.primary, self.secondary);
                self.filter_command(move |img| crate::effects::gradient_map(img, dark, light));
            }
            Dither => self.modal = Some(Modal::new(ModalKind::Dither, vec!["4".to_string()])),
            Convolve => {
                let mut fields: Vec<String> = [0, 0, 0, 0, 1, 0, 0, 0, 0].iter().map(|n: &i32| n.to_string()).collect();
                fields.push("1".to_string());
                self.modal = Some(Modal::new(ModalKind::Convolve, fields));
            }
            ColourBalance => {
                let zeros = vec!["0".to_string(), "0".to_string(), "0".to_string()];
                self.modal = Some(Modal::new(ModalKind::ColourBalance, zeros));
            }
            ToggleIndexed => self.toggle_indexed(),
            ToggleGrayscaleMode => {
                self.doc.grayscale = !self.doc.grayscale;
                self.primary = self.locked(self.primary);
                self.secondary = self.locked(self.secondary);
                self.set_status(if self.doc.grayscale {
                    "Grayscale mode on: new colours are grey"
                } else {
                    "Grayscale mode off"
                });
            }
            GrayscaleSprite => {
                let n = self.grayscale_sprite();
                self.set_status(if n == 0 { "Already grey".to_string() } else { format!("Changed {n} pixels") });
            }
            ReduceColours => {
                self.modal = Some(Modal::new(ModalKind::ReduceColours, vec!["16".into()]));
            }
            PaletteFromSprite => {
                self.modal = Some(Modal::new(ModalKind::PaletteFromSprite, vec!["16".into()]));
            }
            ReplaceColour => {
                // From defaults to the secondary colour and To to the primary.
                self.modal = Some(Modal::new(ModalKind::ReplaceColour, vec![hex(self.secondary), hex(self.primary)]));
            }
            AdjustColours(kind) => {
                self.modal = Some(Modal::new(ModalKind::AdjustColours(kind), vec![kind.neutral().to_string()]))
            }
            FillSelection | StrokeSelection => {
                let colour = self.primary;
                match self.paint_selection(colour, cmd == StrokeSelection) {
                    Ok(n) => self.set_status(format!("Painted {n} pixels")),
                    Err(e) => self.set_status(e),
                }
            }
            FlipSelectionH => self.selection_op(SelOp::FlipH),
            FlipSelectionV => self.selection_op(SelOp::FlipV),
            RotateSelectionCw => self.selection_op(SelOp::Clockwise),
            RotateSelectionHalf => self.selection_op(SelOp::Half),
            RotateSelectionCcw => self.selection_op(SelOp::Anticlockwise),
            SelectionToNewLayer => match self.selection_to_new_layer() {
                Ok(()) => self.set_status("Selection moved to a new layer"),
                Err(e) => self.set_status(e),
            },
            AdjustWandTolerance(steps) => {
                self.wand_tolerance = (self.wand_tolerance as i32 + 4 * steps).clamp(0, 255) as u8;
            }
            ToggleWandGlobal => self.wand_global = !self.wand_global,
            FeatherSelection => self.modal = Some(Modal::new(ModalKind::FeatherSelection, vec!["2".to_string()])),
            ScaleSelection | SmoothScaleSelection => {
                let r = self.selection.unwrap_or(self.doc.bounds()).intersect(&self.doc.bounds());
                let fields = vec![r.w.to_string(), r.h.to_string()];
                let smooth = cmd == SmoothScaleSelection;
                self.modal = Some(Modal::new(ModalKind::ScaleSelection { smooth }, fields));
            }
            RotateSelectionByAngle => {
                self.modal = Some(Modal::new(ModalKind::RotateSelection, vec!["15".to_string()]));
            }
            FreeTransform => match self.selection.map(|s| s.intersect(&self.doc.bounds())) {
                Some(r) if !r.is_empty() => {
                    self.transform = Some(crate::handles::Draft::free(r));
                    self.set_status("Drag a corner to scale, the round handle to turn; Enter applies, Esc cancels");
                }
                _ => self.set_status("Select something first"),
            },
            FreeTransformValues => match self.selection.map(|s| s.intersect(&self.doc.bounds())) {
                Some(r) if !r.is_empty() => {
                    let fields = vec![r.w.to_string(), r.h.to_string(), "0".to_string()];
                    self.modal = Some(Modal::new(ModalKind::FreeTransform, fields));
                }
                _ => self.set_status("Select something first"),
            },
            PerspectiveSelection => match self.selection.map(|s| s.intersect(&self.doc.bounds())) {
                Some(r) if !r.is_empty() => {
                    self.transform = Some(crate::handles::Draft::perspective(r));
                    self.set_status("Drag a corner to warp the selection; Enter applies, Esc cancels");
                }
                _ => self.set_status("Select something first"),
            },
            PerspectiveValues => match self.selection.map(|s| s.intersect(&self.doc.bounds())) {
                Some(r) if !r.is_empty() => {
                    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
                    let text = format!("{x0},{y0} {x1},{y0} {x1},{y1} {x0},{y1}");
                    self.modal = Some(Modal::new(ModalKind::Perspective, vec![text]));
                }
                _ => self.set_status("Select something first"),
            },
            Deselect => {
                self.selection = None;
                self.selection_mask = None;
            }

            CanvasSize => {
                let f = vec![self.doc.w.to_string(), self.doc.h.to_string()];
                self.modal = Some(Modal::new(ModalKind::CanvasSize, f));
            }
            ResizeSprite => {
                let f = vec![self.doc.w.to_string(), self.doc.h.to_string()];
                self.modal = Some(Modal::new(ModalKind::ResizeSprite, f));
            }
            CropSprite => match self.selection.map(|r| r.intersect(&self.doc.bounds())) {
                Some(r) if !r.is_empty() => {
                    self.push_undo();
                    self.doc.map_cels(r.w as usize, r.h as usize, |c| c.crop(r));
                    self.selection = None;
                    self.fit_pending = true;
                    self.set_status(format!("Cropped to {} × {}", r.w, r.h));
                }
                _ => self.set_status("Select an area to crop to"),
            },
            TrimSprite => match self.doc.content_bounds() {
                Some(r) if r != self.doc.bounds() => {
                    self.push_undo();
                    self.doc.map_cels(r.w as usize, r.h as usize, |c| c.crop(r));
                    self.selection = None;
                    self.fit_pending = true;
                    self.set_status(format!("Trimmed to {} × {}", r.w, r.h));
                }
                Some(_) => self.set_status("Nothing to trim"),
                None => self.set_status("The sprite is empty"),
            },
            FlipH | FlipV | RotateCw | RotateCcw | Rotate180 => {
                let (w, h) = (self.doc.w, self.doc.h);
                let quarter = matches!(cmd, RotateCw | RotateCcw);
                let scope = self.transform_scope;
                if quarter && scope != TransformScope::Sprite && w != h {
                    self.set_status(
                        "Turning part of the sprite a quarter turn needs a square canvas; turn the whole sprite",
                    );
                } else {
                    self.push_undo();
                    let op: fn(&Image) -> Image = match cmd {
                        FlipH => Image::flipped_h,
                        FlipV => Image::flipped_v,
                        Rotate180 => |c| c.flipped_h().flipped_v(),
                        RotateCw => Image::rotated_cw,
                        _ => Image::rotated_ccw,
                    };
                    let (cw, ch) = if quarter { (h, w) } else { (w, h) };
                    if scope == TransformScope::Sprite {
                        self.doc.map_cels(cw, ch, op);
                    } else {
                        let current = (self.frame, self.layer);
                        let frames = self.frame_range();
                        self.doc.map_cels_where(cw, ch, |fi, li| scope.covers(fi, li, current, &frames), op);
                    }
                    self.selection = None;
                }
            }
            SetTransformScope(scope) => self.transform_scope = scope,

            LayerNew => {
                self.push_undo();
                // A new layer goes above the current one, at its depth. Inside an open folder it
                // becomes the folder's top layer.
                let cur = &self.doc.layers[self.layer];
                let (at, depth) =
                    if cur.folder { (self.layer, cur.depth.saturating_add(1)) } else { (self.layer + 1, cur.depth) };
                let mut layer = Layer::new(self.doc.unique_layer_name());
                layer.depth = depth;
                self.doc.insert_layer(at, layer, None);
                self.layer = at;
            }
            LayerNewOutside => {
                self.push_undo();
                let li = self.layer;
                let outer = if self.doc.layers[li].depth == 0 {
                    li
                } else {
                    self.doc.ancestors(li).last().copied().unwrap_or(li)
                };
                let (at, depth) = self.doc.insertion(outer, true, 0);
                let mut layer = Layer::new(self.doc.unique_layer_name());
                layer.depth = depth;
                self.doc.insert_layer(at, layer, None);
                self.layer = at;
            }
            LayerNewFolder => {
                self.push_undo();
                let depth = self.doc.layers[self.layer].depth;
                let n = self.doc.layers.iter().filter(|l| l.folder).count() + 1;
                let mut folder = Layer::folder(format!("Folder {n}"));
                folder.depth = depth;
                self.doc.insert_layer(self.layer + 1, folder, None);
                self.layer += 1;
            }
            LayerImportReference => {
                let filters: &[(&str, &[&str])] = &[("PNG image", &["png"])];
                self.ask_file(DialogFor::ImportReference, || {
                    platform::open_file_dialog("Import as Reference", filters)
                });
            }
            LayerExportTilemap => {
                if self.doc.tileset.is_none() {
                    self.set_status("There is no tileset to export");
                } else {
                    self.export_dialog(DialogFor::ExportTilemap, "Export Tilemap", "-tiles", "png");
                }
            }
            TilemapFlipX => self.turn_tilemap_block(crate::tilemap::TILE_FLIP_X),
            TilemapFlipY => self.turn_tilemap_block(crate::tilemap::TILE_FLIP_Y),
            TilemapTurn => self.turn_tilemap_block(crate::tilemap::TILE_TURN),
            TileFill => {
                if !self.doc.layers[self.layer].tilemap {
                    self.set_status("Fill needs a tilemap layer");
                } else {
                    self.push_undo();
                    let n = self.doc.fill_tiles(self.frame, self.layer, self.tile_brush).unwrap_or(0);
                    self.set_status(format!("Filled {n} cells"));
                }
            }
            LayerImportTileset => {
                let filters: &[(&str, &[&str])] = &[("PNG image", &["png"])];
                self.ask_file(DialogFor::ImportTileset, || platform::open_file_dialog("Import Tileset", filters));
            }
            LayerImport => {
                let filters: &[(&str, &[&str])] = &[(
                    "Images and sprites",
                    &["png", "bmp", "tga", "jpg", "jpeg", "pcx", "sprixel", "ase", "aseprite"],
                )];
                self.ask_file(DialogFor::ImportLayers, || platform::open_file_dialog("Import Layers", filters));
            }
            LayerExportSelected => {
                let name = format!("{}.png", self.name);
                self.ask_file(DialogFor::ExportLayers, || {
                    platform::save_file_dialog("Export Selected Layers", IMAGE_FILTERS, &name)
                });
            }
            LayerExport => {
                if self.doc.layers[self.layer].folder {
                    self.set_status("A folder has no pixels to export");
                } else {
                    let suffix = format!(" {}", self.doc.layers[self.layer].name);
                    self.export_dialog(DialogFor::ExportLayer, "Export Layer", &suffix, "png");
                }
            }
            LayerCopy => {
                let block = self.doc.block(self.layer);
                let n = block.len();
                self.layer_clip = Some(self.doc.copy_layers(block));
                let name = &self.doc.layers[self.layer].name;
                self.set_status(if n > 1 {
                    format!("Copied the folder “{name}” and the {} layers in it", n - 1)
                } else {
                    format!("Copied the layer “{name}”")
                });
            }
            LayerPaste => match self.layer_clip.clone() {
                None => self.set_status("Copy a layer first (Layer › Copy Layer)"),
                Some(items) => {
                    self.push_undo();
                    let at = self.doc.block(self.layer).end;
                    let depth = self.doc.layers[self.layer].depth;
                    let n = items.len();
                    self.layer = self.doc.paste_layers(at, depth, items);
                    self.set_status(if n > 1 { format!("Pasted {n} layers") } else { "Pasted the layer".into() });
                }
            },
            LayerDuplicate => {
                self.push_undo();
                let block = self.doc.block(self.layer);
                self.layer = self.doc.duplicate_block(block);
            }
            LayerCollapse(li) => {
                if self.doc.layers.get(li).is_some_and(|l| l.folder) {
                    self.doc.layers[li].collapsed = !self.doc.layers[li].collapsed;
                    self.dirty = true;
                }
            }
            LayerDelete if self.selected_layers().len() > 1 => {
                // Several layers go at once, from the top down. A folder is left out of that, since it
                // takes the layers inside it and asks first when it is deleted alone.
                let picked = self.selected_layers();
                if picked.iter().any(|&li| self.doc.layers[li].folder) {
                    self.set_status("Delete folders one at a time");
                } else if self.doc.layers.len() > picked.len() {
                    self.push_undo();
                    for &li in picked.iter().rev() {
                        self.doc.delete_block(li..li + 1);
                    }
                    self.layer = picked[0].min(self.doc.layers.len() - 1);
                    self.layer_picks.clear();
                }
            }
            LayerDelete => {
                // A folder goes with the layers inside it, after a question, and at least one layer is kept.
                let block = self.doc.block(self.layer);
                if self.doc.layers.len() > block.len() {
                    if self.doc.layers[self.layer].folder {
                        self.modal = Some(Modal::new(ModalKind::DeleteFolder(self.layer), vec![]));
                    } else {
                        self.push_undo();
                        self.remove_layer_block(self.layer);
                    }
                }
            }
            LayerRename => {
                let name = self.doc.layers[self.layer].name.clone();
                self.modal = Some(Modal::new(ModalKind::Rename, vec![name]));
            }
            LayerUp | LayerDown | LayerDrop(..) if self.background_would_move(cmd) => {
                self.set_status("The background layer stays at the bottom");
            }
            LayerUp => {
                // Swaps with the block above, when that one is at the same depth.
                let li = self.layer;
                if li < last_layer && self.doc.layers[li + 1].depth == self.doc.layers[li].depth {
                    self.push_undo();
                    let lower = self.doc.block(li);
                    self.doc.swap_blocks(lower, li + 1..li + 2);
                    self.layer = li + 1;
                }
            }
            LayerDown => {
                // Swaps with the block below, when that one is at the same depth.
                let block = self.doc.block(self.layer);
                if block.start > 0 && self.doc.layers[block.start - 1].depth == self.doc.layers[self.layer].depth {
                    self.push_undo();
                    let below = self.doc.block(block.start - 1);
                    let len = block.len();
                    let start = self.doc.swap_blocks(below, block.clone());
                    self.layer = start + len - 1;
                }
            }
            LayerToggle(i) => {
                if i < self.doc.layers.len() {
                    self.push_undo();
                    self.doc.layers[i].visible = !self.doc.layers[i].visible;
                    self.dirty = true;
                }
            }
            LayerBlend(_) if self.doc.layers[self.layer].background => {
                self.set_status("The background layer always blends normally");
            }
            LayerBlend(mode) => {
                let li = self.layer;
                if self.doc.layers[li].folder {
                    self.set_status("A folder has no pixels to blend");
                } else if self.doc.layers[li].blend != mode {
                    self.push_undo();
                    self.doc.layers[li].blend = mode;
                    self.set_status(format!("Blend mode: {}", mode.name()));
                }
            }
            LayerFlatten => {
                let anything_shown = (0..self.doc.frames.len()).any(|f| {
                    (0..self.doc.layers.len()).any(|li| !self.doc.layers[li].folder && self.doc.layer_shown(f, li))
                });
                if self.doc.layers.len() < 2 {
                    self.set_status("There is only one layer");
                } else if !anything_shown {
                    self.set_status("No layer is visible, so flattening would keep nothing");
                } else {
                    self.push_undo();
                    self.doc.flatten();
                    self.layer = 0;
                    self.set_status("Flattened into one layer");
                }
            }
            LayerMergeDown => {
                // Folders have no pixels, so they are neither merged nor merged into.
                let folder_involved =
                    self.doc.layers[self.layer].folder || self.layer > 0 && self.doc.layers[self.layer - 1].folder;
                let reference_involved = self.doc.layers[self.layer].reference
                    || self.layer > 0 && self.doc.layers[self.layer - 1].reference;
                if reference_involved {
                    self.set_status("Reference layers are not merged");
                } else if self.layer > 0 && !folder_involved {
                    self.push_undo();
                    self.doc.merge_down(self.layer);
                    self.layer -= 1;
                }
            }
            LayerSelect(i) => {
                self.layer_picks.clear();
                self.layer = i.min(last_layer);
            }
            LayerPick(i) => self.pick_layer(i),
            CelPick(f, li) => self.pick_cel(f, li),
            LayerDrop(from, at, depth) => self.drop_layers(from, at, depth),
            FrameMove(from, to) => {
                // Frames only move within their own animation.
                if from != to
                    && from <= last_frame
                    && to <= last_frame
                    && self.doc.anim_of(from) == self.doc.anim_of(to)
                {
                    self.push_undo();
                    self.doc.move_frame(from, to);
                    self.frame = to;
                }
            }

            FrameNew => {
                self.push_undo();
                // Copied and linked layers carry their picture over to the new frame.
                self.frame = self.doc.new_frame_after(self.frame);
            }
            FrameDuplicate => {
                self.push_undo();
                // A duplicate starts unlinked: it is a copy, not part of the linked frames.
                let frame = Frame { links: Vec::new(), ..self.doc.frames[self.frame].clone() };
                self.frame = self.doc.insert_frame_after(self.frame, frame);
            }
            FrameCopy => {
                self.frame_clip = Some(self.doc.frames[self.frame].clone());
                self.set_status(format!("Copied frame {}", self.frame + 1));
            }
            FrameReverse => {
                let range = self.frame_range();
                if range.len() < 2 {
                    self.set_status("Select two or more frames to reverse");
                } else if self.doc.anim_of(range.start) != self.doc.anim_of(range.end - 1) {
                    self.set_status("Reverse frames within one animation");
                } else {
                    self.push_undo();
                    self.doc.reverse_frames(range.clone());
                    // The frame you were on stays selected, in its new place.
                    let mirror = |i: usize| range.start + range.end - 1 - i;
                    self.frame = mirror(self.frame);
                    self.frame_anchor = mirror(self.frame_anchor);
                    self.set_status(format!("Reversed {} frames", range.len()));
                }
            }
            FramePaste => match self.frame_clip.clone() {
                None => self.set_status("Copy a frame first (Frame › Copy Frame)"),
                Some(f) if f.cels.len() != self.doc.layers.len() => self.set_status(format!(
                    "The copied frame has {} layers and this sprite has {}",
                    f.cels.len(),
                    self.doc.layers.len()
                )),
                Some(f) if f.cels.first().is_some_and(|c| (c.w, c.h) != (self.doc.w, self.doc.h)) => {
                    self.set_status("The copied frame is from a sprite of another size")
                }
                Some(f) => {
                    self.push_undo();
                    // Like a duplicate, the paste starts unlinked. Its tile grids are worked out again from
                    // the pixels, since the tileset may differ.
                    let frame = Frame { links: Vec::new(), grids: Vec::new(), ..f };
                    self.frame = self.doc.insert_frame_after(self.frame, frame);
                    self.set_status(format!("Pasted a frame as frame {}", self.frame + 1));
                }
            },
            FrameDelete => {
                let picked = self.selected_frames();
                if picked.len() > 1 && self.doc.frames.len() > picked.len() {
                    // Several frames: remove them from the last one back, so each index stays valid.
                    self.push_undo();
                    for &idx in picked.iter().rev() {
                        self.doc.remove_frame(idx);
                    }
                    self.frame = picked[0].min(self.doc.frames.len() - 1);
                    self.frame_anchor = self.frame;
                    self.frame_picks.clear();
                } else if self.doc.frames.len() > 1 {
                    self.push_undo();
                    let idx = self.frame;
                    let anim = self.doc.anim_of(idx);
                    let was_last = idx + 1 == self.doc.anim_range(anim).end;
                    let anims = self.doc.animations.len();
                    self.doc.remove_frame(idx);
                    // Keep the selection in the same animation: on its new last frame if the old one was removed.
                    let anim_gone = self.doc.animations.len() != anims;
                    self.frame = if was_last && !anim_gone {
                        self.doc.anim_range(anim).end - 1
                    } else {
                        idx.min(self.doc.frames.len() - 1)
                    };
                }
            }
            FramePrev => {
                let r = self.doc.frames_of(self.frame);
                self.frame = if self.frame == r.start { r.end - 1 } else { self.frame - 1 };
            }
            FrameNext => {
                let r = self.doc.frames_of(self.frame);
                self.frame = if self.frame + 1 == r.end { r.start } else { self.frame + 1 };
            }
            FrameFirst => self.frame = self.doc.frames_of(self.frame).start,
            FrameLast => self.frame = self.doc.frames_of(self.frame).end - 1,
            FrameSelect(i) => {
                self.play_tag = None;
                self.frame = i.min(last_frame);
            }
            FrameExtend(i) => {
                self.play_tag = None;
                self.frame_picks.clear();
                self.frame = i.min(last_frame);
            }
            FramePick(i) => self.pick_frame(i),
            TagAdd => {
                self.push_undo();
                let r = self.frame_range();
                let i = self.doc.add_tag(r);
                self.set_status(format!("Added {}", self.doc.tags[i].name));
            }
            TagSelect(i) => {
                if let Some(r) = self.doc.tag_range(i) {
                    self.frame = r.start;
                    self.frame_anchor = r.end - 1;
                    self.play_tag = Some(i);
                }
            }
            SetTagDirection(i, dir) => {
                if let Some(t) = self.doc.tags.get(i).cloned() {
                    if t.direction != dir {
                        self.push_undo();
                        self.doc.tags[i].direction = dir;
                        self.dirty = true;
                        self.set_status(format!("“{}” plays {}", t.name, dir.name().to_lowercase()));
                    }
                }
            }
            TagPlay(i) => {
                if let Some(r) = self.doc.tag_range(i) {
                    self.frame = r.start;
                    self.frame_anchor = r.end - 1;
                    self.play_tag = Some(i);
                    self.playing = r.len() > 1;
                    self.play_acc = 0.0;
                    self.frame = crate::animation::start_frame(&r, self.play_direction());
                    self.play_start = self.frame;
                }
            }
            TagRename(i) => {
                if let Some(t) = self.doc.tags.get(i) {
                    let fields = vec![t.name.clone(), (t.from + 1).to_string(), (t.to + 1).to_string()];
                    self.modal = Some(Modal::new(ModalKind::TagProperties(i), fields));
                }
            }
            TagDelete(i) => {
                if i < self.doc.tags.len() {
                    self.push_undo();
                    self.doc.tags.remove(i);
                    self.play_tag = match self.play_tag {
                        Some(p) if p == i => None,
                        Some(p) if p > i => Some(p - 1),
                        other => other,
                    };
                }
            }
            LayerModeSet(li, mode) => {
                if li <= last_layer && self.doc.layers[li].mode != mode {
                    self.push_undo();
                    self.doc.layers[li].mode = mode;
                    // Copied or linked applies straight away to the selected frames.
                    let range = self.frame_range();
                    if mode != FrameMode::Independent && range.len() > 1 {
                        self.doc.continue_layer(li, range);
                    }
                }
            }
            ContinueFrames => {
                let range = self.frame_range();
                if range.len() > 1 {
                    self.push_undo();
                    for li in 0..self.doc.layers.len() {
                        self.doc.continue_layer(li, range.clone());
                    }
                }
            }
            PlayToggle => {
                let r = self.play_range();
                // Backwards playback starts from the last frame. Forwards playback starts again from the first
                // when it had reached the end and isn't looping.
                if !self.playing {
                    if self.play_direction() == crate::doc::TagDirection::Reverse {
                        if self.frame == r.start {
                            self.frame = r.end - 1;
                        }
                    } else if !self.doc.loops_at(self.frame) && self.frame == r.end - 1 {
                        self.frame = r.start;
                    }
                }
                self.playing = !self.playing && r.len() > 1;
                self.play_acc = 0.0;
                if self.playing {
                    self.play_start = self.frame;
                }
            }
            SetPlayMode(mode) => {
                self.play_mode = mode;
                self.play_acc = 0.0;
                self.play_back = false;
            }
            PlayStop => {
                if self.playing {
                    self.playing = false;
                    self.play_back = false;
                    self.play_acc = 0.0;
                    let r = self.play_range();
                    if r.contains(&self.play_start) {
                        self.frame = self.play_start;
                    }
                }
            }
            PreviewPlayToggle => {
                if self.preview_playing {
                    self.preview_playing = false;
                } else {
                    // Start from the frame the Preview shows now, which is the selected frame unless it is playing.
                    let r = self.play_range();
                    self.preview_frame = self.frame;
                    if !self.doc.loops_at(self.frame) && self.frame == r.end - 1 {
                        self.preview_frame = r.start;
                    }
                    self.preview_playing = r.len() > 1;
                }
                self.preview_acc = 0.0;
            }
            LoopToggle => self.toggle_loop(),
            CelLink | CelUnlink | CelCopy | CelPaste | CelDuplicate | CelDelete | CelMoveLater | CelMoveEarlier
            | CelProperties => self.run_cel(cmd),
            AnimationSplit | AnimationJoin => self.run_section(cmd),
            TagColour(i, colour) => {
                if self.doc.tags.get(i).is_some_and(|t| t.colour != colour) {
                    self.push_undo();
                    self.doc.tags[i].colour = colour;
                }
            }
            LayerLockToggle(li) => {
                if li <= last_layer {
                    self.push_undo();
                    self.doc.layers[li].locked = !self.doc.layers[li].locked;
                }
            }
            LayerToTilemap => {
                let l = &self.doc.layers[self.layer];
                if l.folder {
                    self.set_status("A folder has no pixels to make tiles from");
                } else if l.tilemap {
                    self.set_status("The layer is already a tilemap");
                } else {
                    let (w, h) = self.doc.tileset.as_ref().map_or((16, 16), |t| (t.w, t.h));
                    let fields = vec![w.to_string(), h.to_string()];
                    self.modal = Some(Modal::new(ModalKind::TilemapSize(self.layer), fields));
                }
            }
            TileFlipX => self.turn_tile_brush(crate::tilemap::TILE_FLIP_X),
            TileFlipY => self.turn_tile_brush(crate::tilemap::TILE_FLIP_Y),
            TileRotate => self.turn_tile_brush(crate::tilemap::TILE_TURN),
            RemoveUnusedTiles => {
                if self.doc.tileset.is_none() {
                    self.set_status("There is no tileset: Layer › Convert to Tilemap… makes one");
                } else {
                    let before = self.snapshot();
                    let (removed, map) = self.doc.remove_unused_tiles();
                    if removed == 0 {
                        self.set_status("Every tile is in use");
                    } else {
                        self.push_snapshot(before);
                        // The chosen tile keeps its place; if it went, the empty tile is chosen.
                        let idx = crate::tilemap::tile_index(self.tile_brush) as usize;
                        let kept = map.get(idx).copied().flatten().unwrap_or(0);
                        self.tile_brush = kept | (self.tile_brush & !crate::tilemap::TILE_MASK);
                        self.panels.tiles_scroll = 0;
                        let s = if removed == 1 { "" } else { "s" };
                        self.set_status(format!("Removed {removed} unused tile{s}"));
                    }
                }
            }
            LayerToPixels => {
                if self.doc.layers[self.layer].tilemap {
                    self.push_undo();
                    self.doc.make_pixels(self.layer);
                    self.set_status("An ordinary layer again; its pixels are kept");
                }
            }
            LayerBackgroundToggle => {
                let li = self.layer;
                let l = &self.doc.layers[li];
                if l.background {
                    self.push_undo();
                    self.doc.layers[li].background = false;
                    self.set_status("An ordinary layer again");
                } else if l.folder {
                    self.set_status("A folder can't be the background layer");
                } else if l.depth > 0 {
                    self.set_status("Take the layer out of its folder first");
                } else if self.doc.has_background() {
                    self.set_status("The sprite already has a background layer");
                } else {
                    self.push_undo();
                    if li > 0 {
                        self.doc.move_block(li..li + 1, 0);
                    }
                    self.doc.make_background(self.secondary);
                    self.layer = 0;
                    self.set_status("Background layer: opaque, and kept at the bottom");
                }
            }
            LayerReferenceToggle if self.doc.layers[self.layer].background => {
                self.set_status("The background layer can't be a reference layer");
            }
            LayerReferenceToggle => {
                let li = self.layer;
                if self.doc.layers[li].folder {
                    self.set_status("A folder can't be a reference layer");
                } else {
                    self.push_undo();
                    let on = !self.doc.layers[li].reference;
                    self.doc.layers[li].reference = on;
                    self.set_status(if on {
                        "Reference layer: shown on the canvas, left out of exports"
                    } else {
                        "An ordinary layer again"
                    });
                }
            }
            LayerOnionToggle(li) => {
                if li <= last_layer {
                    self.push_undo();
                    self.doc.layers[li].onion = !self.doc.layers[li].onion;
                }
            }
            FrameLayerToggle(f, li) => {
                if li <= last_layer && f <= last_frame {
                    self.push_undo();
                    self.doc.toggle_layer_in_frame(f, li);
                }
            }
            FrameDuration => {
                let d = self.doc.frames[self.frame].duration.to_string();
                self.modal = Some(Modal::new(ModalKind::Duration, vec![d]));
            }
            PlaySpeed => {
                self.modal = Some(Modal::new(ModalKind::PlaySpeed, vec![self.play_speed.to_string()]));
            }
            FrameRate => {
                // The current frame's rate, rounded to whole frames per second.
                let ms = self.doc.frames[self.frame].duration.max(1);
                let fps = (1000 + ms / 2) / ms;
                self.modal = Some(Modal::new(ModalKind::FrameRate, vec![fps.max(1).to_string()]));
            }
            SetDuration(ms) => {
                if self.doc.frames[self.frame].duration != ms {
                    self.push_undo();
                    self.doc.frames[self.frame].duration = ms.clamp(1, 60_000);
                }
            }

            ZoomIn => self.set_zoom(self.next_zoom(1)),
            ZoomOut => self.set_zoom(self.next_zoom(-1)),
            ZoomFit => self.zoom_fit(),
            ZoomActual => self.set_zoom(1.0),
            SetZoom(z) => self.set_zoom(z),
            SetPixelAspect(n) => self.pixel_aspect = n.clamp(1, 3),
            SetUiScale(s) => {
                self.ui_scale = s.clamp(1.0, 3.0);
                self.settings_dirty = true;
            }
            OpenPrefMenu(field) => self.pref_menu = field,
            SetTheme(i) => {
                if let Some((name, _)) = self.themes.get(i) {
                    self.theme = name.clone();
                    self.settings_dirty = true;
                }
            }
            ToggleRestoreSession => {
                self.restore_session = !self.restore_session;
                self.settings_dirty = true;
            }
            OnionSkinSettings => self.modal = Some(Modal::new(ModalKind::OnionSkin, Vec::new())),
            Preferences => {
                self.pref_menu = None;
                let f = vec![(self.autosave_secs as u32).to_string(), self.undo_limit.to_string()];
                self.modal = Some(Modal::new(ModalKind::Preferences, f));
            }
            CommandSearch => self.modal = Some(Modal::new(ModalKind::CommandSearch, vec![String::new()])),
            ResetLayout => {
                self.panels.layout = WorkspaceLayout::default();
                self.layout_name = None;
                self.settings_dirty = true;
            }
            SaveLayout => {
                let name =
                    self.layout_name.clone().unwrap_or_else(|| format!("Layout {}", self.saved_layouts.len() + 1));
                self.modal = Some(Modal::new(ModalKind::SaveLayout, vec![name]));
            }
            UseLayout(i) => {
                if let Some((name, layout)) = self.saved_layouts.get(i).cloned() {
                    self.panels.layout = layout;
                    self.layout_name = Some(name);
                    self.settings_dirty = true;
                }
            }
            DeleteLayout => {
                if let Some(name) = self.layout_name.take() {
                    self.saved_layouts.retain(|(n, _)| *n != name);
                    self.set_status(format!("Deleted layout “{name}”"));
                    self.settings_dirty = true;
                }
            }
            ToggleGrid => self.show_grid = !self.show_grid,
            ToggleTileGrid => self.show_tile_grid = !self.show_tile_grid,
            ToggleSnapGrid => self.snap_to_grid = !self.snap_to_grid,
            SetTiling(t) => self.tiling = if self.tiling == t { Tiling::Off } else { t },
            ToggleTilePreview => self.tile_preview = !self.tile_preview,
            ToggleSplitView => {
                self.split_view = !self.split_view;
                if self.split_view {
                    self.other_view = (self.zoom, self.pan);
                }
                // The live view becomes the left pane, or the only view when split is off.
                self.active_pane = 0;
            }
            ToggleRulers => self.show_rulers = !self.show_rulers,
            ClearGuides => {
                if !self.doc.guides.is_empty() {
                    self.push_undo();
                    self.doc.guides.clear();
                    self.dirty = true;
                }
            }
            SpriteProperties => self.modal = Some(Modal::new(ModalKind::SpriteProperties, vec![])),
            LayerProperties => {
                let l = &self.doc.layers[self.layer];
                let percent = (l.opacity as u32 * 100 + 127) / 255;
                let fields = vec![l.name.clone(), percent.to_string()];
                self.modal = Some(Modal::new(ModalKind::LayerProperties(self.layer), fields));
            }
            BackgroundColour => {
                let f = vec![match self.doc.background {
                    Some(c) => format!("#{:02X}{:02X}{:02X}{:02X}", c[0], c[1], c[2], c[3]),
                    None => "none".into(),
                }];
                self.modal = Some(Modal::new(ModalKind::Background, f));
            }
            GridSize => {
                let f = vec![self.grid_size.to_string()];
                self.modal = Some(Modal::new(ModalKind::GridSize, f));
            }
            RepeatCells => {
                let (w, h) = self.repeat_cell.unwrap_or((0, 0));
                self.modal = Some(Modal::new(ModalKind::RepeatCells, vec![w.to_string(), h.to_string()]));
            }
            TileSize => match self.doc.tileset.as_ref().map(|t| (t.w, t.h)) {
                Some((w, h)) => {
                    self.modal = Some(Modal::new(ModalKind::TileSize, vec![w.to_string(), h.to_string()]));
                }
                None => self.set_status("Make a tilemap layer first: Layer › Convert to Tilemap…"),
            },
            RotateAngle => self.modal = Some(Modal::new(ModalKind::RotateAngle, vec!["15".to_string()])),
            SlantDialog { vertical, centred } => {
                self.modal =
                    Some(Modal::new(ModalKind::Slant { vertical, centred }, vec!["1".to_string(), "4".to_string()]))
            }
            ToggleTransparent => self.show_transparent = !self.show_transparent,
            ToggleOnion => self.onion = !self.onion,
            ToggleOnionCurrentOnly => {
                self.onion_current_only = !self.onion_current_only;
                self.settings_dirty = true;
            }
            CycleOnionMode => {
                self.onion_mode = self.onion_mode.cycle();
                self.settings_dirty = true;
            }
            ToggleOnionInFront => {
                self.onion_in_front = !self.onion_in_front;
                self.settings_dirty = true;
            }
            AdjustOnionBefore(d) => {
                self.onion_before = (self.onion_before + d).clamp(0, ONION_MAX);
                self.settings_dirty = true;
            }
            OnionReset => {
                self.onion_before = 1;
                self.onion_after = 1;
                self.onion_opacity = 50;
                self.onion_tint = None;
            }
            OnionColour => {
                let now = self.onion_tint.map_or("natural".to_string(), hex);
                self.modal = Some(Modal::new(ModalKind::OnionColour, vec![now]));
            }
            AdjustOnionAfter(d) => {
                self.onion_after = (self.onion_after + d).clamp(0, ONION_MAX);
                self.settings_dirty = true;
            }
            AdjustOnionOpacity(d) => {
                // Snap to the step first, so 52% goes to 55% going up and 50% going down.
                let step = ONION_OPACITY_STEP;
                let steps = (self.onion_opacity + step / 2).div_euclid(step) + d;
                self.onion_opacity = (steps * step).clamp(0, 100);
                self.settings_dirty = true;
            }
            Shortcuts => self.modal = Some(Modal::new(ModalKind::Shortcuts, vec![String::new()])),
            ChangeShortcuts => self.modal = Some(Modal::new(ModalKind::ChangeShortcuts, vec![String::new()])),
            About => self.modal = Some(Modal::new(ModalKind::About, vec![])),
            OpenDocs => self.open_link(DOCS_URL),
            OpenWebsite => self.open_link(WEBSITE_URL),
            OpenIssues => self.open_link(ISSUES_URL),
            CheckForUpdates => self.start_update_check(true),
            OpenRelease => {
                if let Some(crate::update::Outcome::Newer(release)) = self.updates.last.clone() {
                    self.open_link(&release.url);
                }
            }
            SetCheckUpdates(on) => {
                self.check_updates = on;
                self.settings_dirty = true;
            }
            SetVsync(on) => {
                self.vsync = on;
                self.settings_dirty = true;
            }
            SetFrameRate(n) => {
                self.frame_rate = crate::settings::clamp_frame_rate(n);
                self.settings_dirty = true;
            }

            SetTool(t) => {
                self.tool = t;
            }
            SwapColors => std::mem::swap(&mut self.primary, &mut self.secondary),
            BrushSmaller => self.brush = (self.brush - 1).max(1),
            BrushBigger => self.brush = (self.brush + 1).min(8),
            AdjustBrush(field, steps) => self.adjust_brush(field, steps),
            ApplyBrushPreset(i) => {
                if let Some(name) = self.brush_presets.get(i).map(|p| p.name.clone()) {
                    remember_name(&mut self.recent_brushes, name, 3);
                }
                self.apply_brush_preset(i);
            }
            SaveBrushPreset => self.save_brush_preset(),
            DeleteBrushPreset => self.delete_brush_preset(),
            ClearBrushTip => self.brush_tip = None,
            ImportBrushTip => self.import_brush_tip(),
            ExportBrushPresets => self.export_brush_presets(),
            ImportBrushPresets => self.import_brush_presets(),
            AdjustDither(steps) => self.dither = (self.dither + 10 * steps).clamp(0, 100),
            ToggleFillDiagonal => self.fill_diagonal = !self.fill_diagonal,
            ToggleShadeInk => self.shade_ink = !self.shade_ink,
            EditShadeRamp => {
                let fields =
                    vec![self.shade_ramp.iter().map(|c| crate::palette::hex(*c)).collect::<Vec<_>>().join(", ")];
                self.modal = Some(Modal::new(ModalKind::ShadeRamp, fields));
            }
            AdjustMirrorAxisX(steps) => {
                let max = 2 * self.doc.w as i32 - 2;
                self.mirror_axis_x = Some((self.mirror_sum_x() + steps).clamp(0, max));
            }
            AdjustMirrorAxisY(steps) => {
                let max = 2 * self.doc.h as i32 - 2;
                self.mirror_axis_y = Some((self.mirror_sum_y() + steps).clamp(0, max));
            }
            ResetMirrorAxes => {
                self.mirror_axis_x = None;
                self.mirror_axis_y = None;
            }
            ToggleOutlineInner => self.outline_inner = !self.outline_inner,
            ImportDitherPattern => self.import_dither_pattern(),
            ResetDitherPattern => self.dither_pattern = None,
            ToggleMirrorX => self.mirror_x = !self.mirror_x,
            ToggleMirrorY => self.mirror_y = !self.mirror_y,
            ToggleFilled => self.fill_shapes = !self.fill_shapes,
            TogglePixelPerfect => self.pixel_perfect = !self.pixel_perfect,
            ToggleContiguous => self.contiguous = !self.contiguous,
            RunScript(i) => {
                let path =
                    crate::scripting::scripts_dir().and_then(|d| crate::scripting::list_scripts(&d).get(i).cloned());
                match path {
                    Some(path) => self.run_script_file(&path),
                    None => self.set_status("That script is no longer in the scripts folder"),
                }
            }
            RunScriptFile => {
                self.ask_file(DialogFor::RunScript, || {
                    platform::open_file_dialog("Run Script", &[("Lua scripts", &["lua"])])
                });
            }
            RunLastScript => match self.last_script.clone() {
                Some(path) => self.run_script_file(&path),
                None => self.set_status("No script has been run yet"),
            },
            NewScript => self.new_script(),
            ShortcutChange(i) => self.begin_shortcut_change(i),
            SaveShortcutProfile => {
                self.modal = Some(Modal::new(ModalKind::SaveShortcutProfile, vec!["My shortcuts".into()]));
            }
            UseShortcutProfile(i) => self.use_shortcut_profile(i),
            DeleteShortcutProfile(i) => self.delete_shortcut_profile(i),
            ResetShortcuts => {
                self.reset_shortcuts();
                self.set_status("Shortcuts are back to the built-in ones");
            }
            ToggleCanvasOnly => {
                self.canvas_only = !self.canvas_only;
                if self.canvas_only {
                    self.set_status("Tab shows the menus and panels again");
                }
            }
            PreviousTool => {
                let usable = |t: &Tool| *t != Tool::Plugin || self.plugin_tool.is_some();
                match self.recent_tools.iter().copied().find(usable) {
                    Some(t) => self.run_command(SetTool(t)),
                    None => self.set_status("No tool was used before this one"),
                }
            }
            SetWheelScrolls(on) => {
                self.wheel_scrolls = on;
                self.settings_dirty = true;
            }
            SetFileDialogs(on) => {
                self.file_dialogs = on;
                platform::use_sprixel_file_dialogs(on);
                self.settings_dirty = true;
            }
            SetPressureSize(on) => {
                self.pressure_size = on;
                self.settings_dirty = true;
            }
            SetPenNibAngle(on) => {
                self.pen_nib_angle = on;
                self.settings_dirty = true;
            }
            SetMiddleButton(a) => {
                self.middle_button = a;
                self.settings_dirty = true;
            }
            SetBackButton(a) => {
                self.back_button = a;
                self.settings_dirty = true;
            }
            SetForwardButton(a) => {
                self.forward_button = a;
                self.settings_dirty = true;
            }
            SetSideButtons(on) => {
                self.side_buttons = Some(on);
                self.settings_dirty = true;
            }
            SetRightButton(a) => {
                self.right_button = a;
                self.settings_dirty = true;
            }
            SetPenBarrel(a) => {
                self.pen_barrel = Some(a);
                self.settings_dirty = true;
            }
            SetPenBarrel2(a) => {
                self.pen_barrel2 = Some(a);
                self.settings_dirty = true;
            }
            EditLastScript => self.edit_last_script(),
            PluginToggle(p) => self.toggle_plugin(p),
            PluginReload => {
                let enabled = self.plugin_state.enabled.clone();
                self.load_plugins();
                if self.plugin_state_path.is_none() {
                    self.plugin_state.enabled = enabled;
                }
                let n = self.plugins.len();
                self.set_status(format!("Found {n} plugin{}", if n == 1 { "" } else { "s" }));
            }
            OpenPluginsFolder => match crate::plugins::plugins_dir() {
                Some(dir) => {
                    let opened = std::fs::create_dir_all(&dir)
                        .map_err(|e| e.to_string())
                        .and_then(|_| platform::open_with_default_app(&dir));
                    if let Err(e) = opened {
                        self.set_status(format!("Could not open the plugins folder: {e}"));
                    }
                }
                None => self.set_status("There is no folder to keep plugins in"),
            },
            PluginSettings(p) => self.open_plugin_settings(p),
            PluginDocs(p) => self.open_plugin_readme(p),
            PluginCommand(p, c) => self.run_plugin_command(p, c),
            PluginEffect(p, e) => self.run_plugin_effect(p, e),
            PluginTool(p, t) => self.use_plugin_tool(p, t),
            OpenScriptsFolder => match crate::scripting::scripts_dir() {
                Some(dir) => {
                    let opened = std::fs::create_dir_all(&dir)
                        .map_err(|e| e.to_string())
                        .and_then(|_| platform::open_with_default_app(&dir));
                    if let Err(e) = opened {
                        self.set_status(format!("Could not open the scripts folder: {e}"));
                    }
                }
                None => self.set_status("There is no folder to keep scripts in"),
            },
            SetTextAlign(align) => {
                self.text_align = align;
                self.restyle_text();
            }
            TextSmaller => {
                let outline = self.text_font_is_outline();
                let min = if outline { crate::tools::OUTLINE_SIZE_MIN } else { 1 };
                self.text_size = (self.text_size - 1).max(min);
                self.restyle_text();
            }
            TextBigger => {
                let outline = self.text_font_is_outline();
                let max = if outline { crate::tools::OUTLINE_SIZE_MAX } else { crate::tools::PIXEL_SIZE_MAX };
                self.text_size = (self.text_size + 1).min(max);
                self.restyle_text();
            }
            ToggleTextBackground => {
                self.text_background = !self.text_background;
                self.restyle_text();
            }
            SetTextFont(index) => {
                let font = if index == 0 { None } else { self.fonts.files.get(index - 1).cloned() };
                self.set_text_font(font);
            }
            ImportFont => {
                self.ask_file(DialogFor::ImportFont, || {
                    platform::open_file_dialog("Import Font", &[("Fonts", &["ttf", "otf", "bdf"])])
                });
            }
            PaletteAdd => {
                if !self.palette.contains(&self.primary) && self.palette.len() < 256 {
                    self.push_undo_with_palette();
                    self.palette.push(self.primary);
                    self.palette_sel = self.palette.len() - 1;
                    self.dirty = true;
                }
            }
            PaletteHarmony(kind) => {
                let list = crate::palette::harmony(self.primary, kind);
                self.add_palette_colours(list);
            }
            PaletteRamp => {
                self.modal = Some(Modal::new(ModalKind::PaletteRamp, vec!["5".into()]));
            }
            PaletteResize => {
                let n = self.palette.len().to_string();
                self.modal = Some(Modal::new(ModalKind::PaletteResize, vec![n]));
            }
            PaletteRemove => {
                if self.palette.len() > 1 && self.palette_sel < self.palette.len() {
                    self.push_undo_with_palette();
                    self.palette.remove(self.palette_sel);
                    self.sections_removed(self.palette_sel);
                    self.tidy_sections();
                    self.palette_sel = self.palette_sel.min(self.palette.len() - 1);
                    self.dirty = true;
                }
            }
            PaletteCopy => {
                if let Some(&c) = self.palette.get(self.palette_sel) {
                    self.palette_clip = Some(c);
                    self.set_status(format!("Copied {}", hex(c)));
                }
            }
            PaletteReplace => {
                let Some(&old) = self.palette.get(self.palette_sel) else {
                    self.set_status("Select a palette colour to replace");
                    return;
                };
                let new = self.primary;
                if old == new {
                    self.set_status("That is already the swatch's colour");
                    return;
                }
                if self.palette.contains(&new) {
                    self.set_status(format!("{} is already in the palette", hex(new)));
                    return;
                }
                self.commit_floating();
                let changed: usize = self
                    .doc
                    .frames
                    .iter()
                    .flat_map(|f| f.cels.iter())
                    .map(|img| img.pixels().filter(|&p| p == old).count())
                    .sum();
                self.push_undo_with_palette();
                for f in &mut self.doc.frames {
                    for img in &mut f.cels {
                        Arc::make_mut(img).map_pixels(|p| if p == old { new } else { p });
                    }
                }
                self.palette[self.palette_sel] = new;
                self.dirty = true;
                self.set_status(format!("Replaced {changed} pixels and the swatch"));
            }
            PalettePaste => {
                if let Some(c) = self.palette_clip {
                    if let Some(i) = self.palette.iter().position(|&p| p == c) {
                        self.palette_sel = i;
                        self.set_status(format!("{} is already in the palette", hex(c)));
                    } else if self.palette.len() < 256 {
                        let at = if self.palette_sel < self.palette.len() {
                            self.palette_sel + 1
                        } else {
                            self.palette.len()
                        };
                        self.push_undo_with_palette();
                        self.palette.insert(at, c);
                        self.sections_inserted(at);
                        self.tidy_sections();
                        self.palette_sel = at;
                        self.dirty = true;
                    } else {
                        self.set_status("The palette is full");
                    }
                }
            }
            PaletteEdit => {
                // Edits the selected swatch, or just the primary colour when
                // no swatch is selected.
                let i = self.palette_sel;
                let c = self.palette.get(i).copied().unwrap_or(self.primary);
                let mut m = Modal::new(ModalKind::EditColor(i), vec![hex(c)]);
                m.picker = Some(Picker::new(c));
                self.modal = Some(m);
            }
            PaletteImport => self.import_palette(),
            PaletteExport => self.export_palette(),
            PaletteReset => {
                self.push_undo_with_palette();
                self.remember_palette();
                self.palette = self.default_colours();
                self.palette_replaced();
                self.palette_sel = 0;
                self.dirty = true;
            }
            PaletteMove(from, to) => {
                let n = self.palette.len();
                if from != to && from < n && to < n {
                    self.push_undo_with_palette();
                    // The moved swatch keeps its frame recolours, which removing it would drop.
                    let carried: Vec<Option<Rgba>> = self
                        .doc
                        .frames
                        .iter()
                        .map(|f| f.recolours.iter().find(|(i, _)| *i == from).map(|e| e.1))
                        .collect();
                    let c = self.palette.remove(from);
                    self.sections_removed(from);
                    self.palette.insert(to, c);
                    self.sections_inserted(to);
                    for (f, kept) in self.doc.frames.iter_mut().zip(carried) {
                        if let Some(colour) = kept {
                            f.recolours.push((to, colour));
                            f.recolours.sort_by_key(|e| e.0);
                        }
                    }
                    self.tidy_sections();
                    self.palette_sel = to;
                    self.dirty = true;
                }
            }
            PaletteSort(_) if self.doc.frames.iter().any(|f| !f.recolours.is_empty()) => {
                self.set_status("Clear the frame recolours before sorting");
            }
            PaletteSort(_) if !self.doc.palette_cycles.is_empty() => {
                self.set_status("Remove the colour cycles before sorting");
            }
            PaletteSort(_) if !self.doc.palette_sections.is_empty() => {
                self.set_status("Remove the palette sections before sorting");
            }
            PaletteSort(by) => {
                self.push_undo_with_palette();
                crate::palette::sort_colours(&mut self.palette, by);
                self.palette_sel = 0;
                self.dirty = true;
                self.set_status(format!(
                    "Palette sorted by {}",
                    if by == crate::palette::SortBy::Hue { "hue" } else { "lightness" }
                ));
            }
            SetDefaultPalette => {
                self.default_palette = self.palette.clone();
                self.settings_dirty = true;
                self.set_status("Palette set as the default");
            }
            ResetDefaultPalette => {
                self.default_palette.clear();
                self.settings_dirty = true;
                self.set_status("The built-in palette is the default again");
            }
            PalettePreset(i) => {
                if let Some(name) = self.palette_presets.get(i).map(|p| p.name.clone()) {
                    remember_name(&mut self.recent_presets, name, 4);
                }
                if let Some(colours) = self.palette_presets.get(i).map(|p| p.colours.clone()) {
                    self.push_undo_with_palette();
                    self.remember_palette();
                    self.palette = colours;
                    self.palette_replaced();
                    self.palette_sel = 0;
                    self.dirty = true;
                }
            }
            PaletteSectionNew => {
                self.modal = Some(Modal::new(ModalKind::PaletteSectionNew, vec!["Section".into()]));
            }
            PaletteSectionRename => match self.section_at(self.palette_sel) {
                Some(k) => {
                    let name = self.doc.palette_sections[k].name.clone();
                    self.modal = Some(Modal::new(ModalKind::PaletteSectionRename(k), vec![name]));
                }
                None => self.set_status("There are no sections to rename yet"),
            },
            PaletteSectionRemove => match self.section_at(self.palette_sel) {
                Some(k) => {
                    self.push_undo_with_palette();
                    self.doc.palette_sections.remove(k);
                    self.tidy_sections();
                    self.dirty = true;
                    self.set_status("Section removed");
                }
                None => self.set_status("There are no sections to remove"),
            },
            PaletteDropOnCanvas(i, x, y) => self.recolour_from_swatch(i, x, y),
            FrameRecolour => match self.palette.get(self.palette_sel).copied() {
                Some(own) => {
                    let i = self.palette_sel;
                    let shown = self.doc.frames[self.frame].recolours.iter().find(|e| e.0 == i).map_or(own, |e| e.1);
                    self.modal = Some(Modal::new(ModalKind::FrameRecolour(i), vec![hex(shown)]));
                }
                None => self.set_status("Select a swatch first"),
            },
            FrameRecolourClear => {
                if self.doc.frames[self.frame].recolours.is_empty() {
                    self.set_status("This frame has no recolours");
                } else {
                    self.push_undo_with_palette();
                    self.doc.frames[self.frame].recolours.clear();
                    self.set_status(format!("Frame {} uses the palette as it is", self.frame + 1));
                }
            }
            PaletteCycleAdd => {
                let n = self.palette.len();
                if n < 2 {
                    self.set_status("A cycle needs at least two swatches");
                } else {
                    let first = self.palette_sel.min(n - 2) + 1;
                    let last = (first + 3).min(n);
                    let fields = vec![first.to_string(), last.to_string(), "100".into()];
                    self.modal = Some(Modal::new(ModalKind::PaletteCycle, fields));
                }
            }
            PaletteCycleRemove(i) => {
                if i < self.doc.palette_cycles.len() {
                    self.push_undo();
                    self.doc.palette_cycles.remove(i);
                    self.set_status("Cycle removed");
                }
            }
            ToggleCyclesPlaying => {
                self.cycles_playing = !self.cycles_playing;
                self.set_status(if self.cycles_playing { "Colour cycles playing" } else { "Colour cycles stopped" });
            }
            PaletteHistory(i) => match self.palette_history.get(i).cloned() {
                None => self.set_status("That palette is no longer in the history"),
                Some(p) => {
                    self.push_undo_with_palette();
                    self.remember_palette();
                    self.palette = p;
                    self.palette_sel = 0;
                    self.palette_replaced();
                    self.dirty = true;
                    self.set_status(format!("Palette restored: {} colours", self.palette.len()));
                }
            },
            PaletteSectionClear => {
                if self.doc.palette_sections.is_empty() {
                    self.set_status("There are no sections to remove");
                } else {
                    self.push_undo_with_palette();
                    self.doc.palette_sections.clear();
                    self.dirty = true;
                    self.set_status("Sections removed");
                }
            }
            PresetRename(i) => match self.palette_presets.get(i) {
                Some(p) if Self::is_user_preset(p) => {
                    self.modal = Some(Modal::new(ModalKind::RenamePreset(i), vec![p.name.clone()]));
                }
                _ => self.set_status("Only palettes you saved can be renamed"),
            },
            PresetDelete(i) => match self.palette_presets.get(i) {
                Some(p) if Self::is_user_preset(p) => {
                    self.modal = Some(Modal::new(ModalKind::DeletePreset(i), vec![]));
                }
                _ => self.set_status("Only palettes you saved can be deleted"),
            },
            PaletteSaveAsPreset => {
                self.modal = Some(Modal::new(ModalKind::SavePalette, vec!["My palette".into()]));
            }
            TogglePaletteLock => {
                self.palette_locked = !self.palette_locked;
                self.set_status(if self.palette_locked { "Palette locked" } else { "Palette unlocked" });
            }
            Nudge(dx, dy) => {
                if self.selection.is_some() || self.tool == Tool::Move {
                    self.move_floating(dx, dy);
                }
            }
        }
        if matches!(cmd, FrameNew | FrameDuplicate | FramePaste | FrameDelete) {
            self.playing = false;
        }
        // Any command other than Shift-click starts a new selection at the current frame.
        if !matches!(
            cmd,
            FrameExtend(_)
                | FramePick(_)
                | CelPick(..)
                | ContinueFrames
                | TagSelect(_)
                | TagPlay(_)
                | FrameDuration
                | FrameRate
                | PlaySpeed
                | CelLink
                | CelUnlink
                | CelCopy
                | CelPaste
                | CelDuplicate
                | CelDelete
                | CelMoveLater
                | CelMoveEarlier
                | CelProperties
        ) {
            self.frame_anchor = self.frame;
            // Picked frames last until a command that moves the selection; a layer change keeps them.
            if !matches!(cmd, LayerSelect(_) | LayerPick(_) | CelPick(..)) {
                self.frame_picks.clear();
            }
            // Picked layers last through frame and layer picking, and are dropped by other commands.
            if !matches!(cmd, LayerPick(_) | FramePick(_) | FrameSelect(_) | FrameExtend(_) | CelPick(..)) {
                self.layer_picks.clear();
            }
            if !matches!(cmd, CelPick(..) | CelDelete) {
                self.cel_picks.clear();
            }
        }
        // Edits to a linked cel are made on the current frame; copy them to the others it is linked with.
        self.doc.sync_links(self.frame);
        // Only an ordinary bottom layer can stay the background, whatever the command did to the layers.
        self.doc.tidy_background();
        // A command that changed other frames of a tilemap layer, or the sprite's size, leaves it an
        // ordinary layer; edits to the current frame go into its tiles.
        if self.doc.layers.iter().any(|l| l.tilemap) {
            let dropped = self.doc.fix_tilemaps(Some(self.frame));
            if !dropped.is_empty() {
                self.set_status(format!(
                    "{} is an ordinary layer again: the change reached its other frames",
                    dropped.join(", ")
                ));
            }
        }
        self.sync_tiles();
    }

    /// Carries edits on the current frame's tilemap layers into their tiles.
    pub(crate) fn sync_tiles(&mut self) {
        if self.doc.tileset.is_some() {
            self.doc.sync_tile_edits(self.frame);
        }
    }

    /// Moves the layer or folder at `from` before index `at`, at `depth` (see `Sprite::insertion`). It is
    /// one undo step, and the moved layer becomes the current one. A drop onto its own place at the same
    /// depth does nothing.
    fn drop_layers(&mut self, from: usize, at: usize, depth: u8) {
        if from >= self.doc.layers.len() {
            return;
        }
        let block = self.doc.block(from);
        if !self.doc.drop_allowed(block.clone(), at) {
            return;
        }
        let top = block.end - 1;
        if (at == block.start || at == block.end) && depth == self.doc.layers[top].depth {
            return;
        }
        self.push_undo();
        if let Some(top) = self.doc.drop_block(block, at, depth) {
            self.layer = top;
        }
    }

    /// Whether a layer command would move the background layer, or put a layer below it.
    fn background_would_move(&self, cmd: Cmd) -> bool {
        if !self.doc.has_background() {
            return false;
        }
        match cmd {
            Cmd::LayerUp => self.layer == 0,
            Cmd::LayerDown => self.doc.block(self.layer).start == 1,
            Cmd::LayerDrop(from, at, _) => from == 0 || at == 0,
            _ => false,
        }
    }

    /// The colour that takes the place of erased or cleared pixels on layer `li`: clear, or on the
    /// background layer, the secondary colour made opaque.
    pub(crate) fn clear_colour(&self, li: usize) -> Rgba {
        if self.doc.layers.get(li).is_some_and(|l| l.background) {
            let s = self.secondary;
            [s[0], s[1], s[2], 255]
        } else {
            CLEAR
        }
    }

    /// Called once a frame's input, drawing and commands are done: copies edits made to linked cels on the
    /// current frame to the other frames they are linked with, before the user can move to another frame.
    pub fn end_frame(&mut self) {
        self.doc.sync_links(self.frame);
        self.sync_tiles();
        // Strokes and filters can leave colours off the palette of an indexed sprite. Snap them once
        // the drag has ended, rather than on every frame of it.
        if self.drag.is_some() {
            self.snap_due = true;
        } else if self.snap_due {
            self.snap_due = false;
            self.snap_document();
        }
    }

    /// The frames playback runs over: the chosen tag, or else the animation of the current frame.
    pub fn play_range(&self) -> std::ops::Range<usize> {
        self.play_tag.and_then(|i| self.doc.tag_range(i)).unwrap_or_else(|| self.doc.frames_of(self.frame))
    }

    /// The frames selected in the Frames panel, in order: the contiguous range (see `frame_range`) and the
    /// frames picked with Ctrl-click.
    pub fn selected_frames(&self) -> Vec<usize> {
        let mut set: BTreeSet<usize> = self.frame_picks.clone();
        set.extend(self.frame_range());
        set.into_iter().collect()
    }

    /// The layers selected in the Layers panel, in order: the current layer and the layers picked with Ctrl-click.
    pub fn selected_layers(&self) -> Vec<usize> {
        let mut set = self.layer_picks.clone();
        set.insert(self.layer);
        set.into_iter().collect()
    }

    /// Ctrl-click on layer `i`: adds it to the picks, or takes it out again if it was a pick other than the
    /// current layer. The current layer moves to `i`, and the layer it left stays selected.
    pub fn pick_layer(&mut self, i: usize) {
        if i >= self.doc.layers.len() {
            return;
        }
        if i != self.layer && self.layer_picks.remove(&i) {
            return;
        }
        self.cel_picks.clear();
        self.layer_picks.insert(self.layer);
        self.layer_picks.insert(i);
        self.layer = i;
    }

    /// Ctrl-click on frame `i`. The current selection is kept as picks, then `i` is added to them, or
    /// taken out again if it was a pick other than the current frame. The current frame moves to `i`.
    pub fn pick_frame(&mut self, i: usize) {
        if i >= self.doc.frames.len() {
            return;
        }
        if i != self.frame && self.frame_picks.remove(&i) {
            return;
        }
        self.cel_picks.clear();
        self.frame_picks.extend(self.frame_range());
        self.frame_picks.insert(i);
        self.frame = i;
        self.frame_anchor = i;
    }

    /// The frames selected in the Frames panel: from the anchor to the current frame, inclusive.
    pub fn frame_range(&self) -> std::ops::Range<usize> {
        let n = self.doc.frames.len();
        let a = self.frame_anchor.min(n - 1);
        let (lo, hi) = (a.min(self.frame), a.max(self.frame));
        lo..(hi + 1).min(n)
    }

    /// Starts a guide where the pointer is on a ruler. `horizontal` guides run across the sprite.
    /// Makes the other split pane the active one, swapping its zoom and pan in.
    pub(crate) fn switch_pane(&mut self) {
        let live = (self.zoom, self.pan);
        let (z, pan) = self.other_view;
        self.zoom = z;
        self.pan = pan;
        self.other_view = live;
        self.active_pane = 1 - self.active_pane;
    }

    /// Rounds a sprite coordinate (or a move distance) to the nearest grid line when snapping is on.
    pub(crate) fn snap_coord(&self, v: i32) -> i32 {
        if !self.snap_to_grid {
            return v;
        }
        let g = self.grid_size.max(2) as f32;
        (v as f32 / g).round() as i32 * g as i32
    }

    /// A press on a ruler grabs a guide already within `GUIDE_GRAB` sprite pixels
    /// of the pointer, or pulls out a new one.
    pub fn guide_press(&mut self, horizontal: bool, p: (i32, i32)) {
        let p = (self.snap_coord(p.0), self.snap_coord(p.1));
        let pos = if horizontal { p.1 } else { p.0 };
        let near = self.doc.guides.iter().position(|g| match *g {
            Guide::Horizontal(y) => horizontal && (y - pos).abs() <= GUIDE_GRAB,
            Guide::Vertical(x) => !horizontal && (x - pos).abs() <= GUIDE_GRAB,
        });
        if let Some(i) = near {
            self.guide_drag = Some(i);
            return;
        }
        // A new guide and the drag that places it are one undo step.
        self.begin_transaction();
        let guide = if horizontal { Guide::Horizontal(p.1) } else { Guide::Vertical(p.0) };
        self.doc.guides.push(guide);
        self.guide_drag = Some(self.doc.guides.len() - 1);
        self.dirty = true;
    }

    /// Moves the guide being dragged to the pointer, unclamped so that dragging off the sprite is visible.
    pub fn guide_move(&mut self, p: (i32, i32)) {
        let Some(i) = self.guide_drag else { return };
        let p = (self.snap_coord(p.0), self.snap_coord(p.1));
        let moved = match self.doc.guides.get(i) {
            Some(Guide::Horizontal(y)) => *y != p.1,
            Some(Guide::Vertical(x)) => *x != p.0,
            None => false,
        };
        if !moved {
            return;
        }
        // The whole drag is one undo step, begun before the first real move so undo returns the guide.
        self.begin_transaction();
        self.dirty = true;
        if let Some(g) = self.doc.guides.get_mut(i) {
            *g = match *g {
                Guide::Horizontal(_) => Guide::Horizontal(p.1),
                Guide::Vertical(_) => Guide::Vertical(p.0),
            };
        }
    }

    /// Ends a guide drag. A guide released off the sprite is removed.
    pub fn guide_release(&mut self) {
        let Some(i) = self.guide_drag.take() else { return };
        let off = match self.doc.guides.get(i) {
            Some(Guide::Horizontal(y)) => !(0..=self.doc.h as i32).contains(y),
            Some(Guide::Vertical(x)) => !(0..=self.doc.w as i32).contains(x),
            None => false,
        };
        if off && i < self.doc.guides.len() {
            self.doc.guides.remove(i);
        }
        self.end_transaction();
    }

    /// Read-only summary of layer `li`, shown under the fields of the Layer Properties dialog.
    pub fn layer_properties(&self, li: usize) -> Vec<String> {
        let Some(l) = self.doc.layers.get(li) else { return Vec::new() };
        let mut out = Vec::new();
        if l.folder {
            let inside = self.doc.folder_children(li).len();
            out.push(format!("A folder holding {inside} layer{}", if inside == 1 { "" } else { "s" }));
        } else {
            let painted = self.doc.frames.iter().filter(|f| f.cels[li].content_bounds().is_some()).count();
            let frames = self.doc.frames.len();
            out.push(format!("Blend mode: {} · pixels on {painted} of {frames} frames", l.blend.name()));
        }
        if let Some(&parent) = self.doc.ancestors(li).first() {
            out.push(format!("Inside the folder “{}”", self.doc.layers[parent].name));
        }
        let shown = if l.visible { "Visible" } else { "Hidden" };
        let locked = if l.locked { ", locked" } else { "" };
        let reference = if l.reference { ", a reference layer (left out of exports)" } else { "" };
        let background = if l.background { ", the background layer (opaque, kept at the bottom)" } else { "" };
        out.push(format!("{shown}{locked}{reference}{background}"));
        if let (true, Some(t)) = (l.tilemap, &self.doc.tileset) {
            out.push(format!("A tilemap of {} × {} tiles; the tileset holds {}", t.w, t.h, t.tiles.len() - 1));
        }
        out
    }

    /// Read-only summary shown by the Sprite Properties dialog.
    pub fn sprite_properties(&self) -> Vec<String> {
        let total: u32 = self.doc.frames.iter().map(|f| f.duration).sum();
        let hidden = self.doc.layers.iter().filter(|l| !l.visible).count();
        let hidden = if hidden > 0 { format!(" ({hidden} hidden)") } else { String::new() };
        let background = match self.doc.background {
            Some(c) => format!("#{:02X}{:02X}{:02X}{:02X}", c[0], c[1], c[2], c[3]),
            None => "transparent".into(),
        };
        vec![
            format!("Size: {} × {} px", self.doc.w, self.doc.h),
            format!("Layers: {}{hidden}", self.doc.layers.len()),
            format!("Frames: {}", self.doc.frames.len()),
            format!("Duration: {total} ms"),
            if self.doc.indexed {
                format!("Colour: indexed, {} palette colours", self.palette.len())
            } else {
                "Colour: RGBA, 8 bits per channel".into()
            },
            match &self.doc.colour_profile {
                Some(name) => format!("Colour profile: {name} (pixels not converted)"),
                None => "Colour profile: none".into(),
            },
            format!("Background: {background}"),
        ]
    }

    // ------------------------------------------------------------ modal logic

    /// Deletes layer `li`, and the layers inside it if it is a folder, and selects the layer above.
    fn remove_layer_block(&mut self, li: usize) {
        let block = self.doc.block(li);
        self.doc.delete_block(block.clone());
        self.layer = block.start.saturating_sub(1).min(self.doc.layers.len() - 1);
    }

    pub fn modal_accept(&mut self, choice: usize) {
        let Some(mut m) = self.modal.take() else { return };
        self.step_label = crate::history::dialog_step_name(&m.kind);
        let num = |s: &str| s.trim().parse::<usize>().ok();
        let result: Result<(), String> = match m.kind.clone() {
            ModalKind::NewSprite | ModalKind::CanvasSize => match (num(&m.fields[0]), num(&m.fields[1])) {
                (Some(w @ 1..=MAX_SIDE), Some(h @ 1..=MAX_SIDE)) => {
                    if m.kind == ModalKind::NewSprite {
                        self.open_tab_slot(false);
                        self.reset_document(Sprite::new(w, h), None, "Untitled".into());
                        self.use_default_palette();
                        self.set_status(format!("New {w} × {h} sprite"));
                    } else if (w, h) != (self.doc.w, self.doc.h) {
                        self.push_undo();
                        let ox = (w as i32 - self.doc.w as i32) / 2;
                        let oy = (h as i32 - self.doc.h as i32) / 2;
                        self.doc.map_cels(w, h, |c| c.recanvased(w, h, ox, oy));
                        self.selection = None;
                        self.fit_pending = true;
                    }
                    Ok(())
                }
                _ => Err(format!("Width and height must be 1–{MAX_SIDE}")),
            },
            ModalKind::SpriteProperties => Ok(()),
            ModalKind::RepeatCells => match (num(&m.fields[0]), num(&m.fields[1])) {
                (Some(0), _) | (_, Some(0)) => {
                    self.repeat_cell = None;
                    Ok(())
                }
                (Some(w @ 1..=MAX_SIDE), Some(h @ 1..=MAX_SIDE)) => {
                    self.repeat_cell = Some((w as i32, h as i32));
                    Ok(())
                }
                _ => Err(format!("Width and height must be 0 (off) or 1–{MAX_SIDE}")),
            },
            ModalKind::TileSize => match (num(&m.fields[0]), num(&m.fields[1])) {
                (Some(w), Some(h)) => {
                    if self.doc.tileset.as_ref().is_some_and(|t| (t.w, t.h) == (w, h)) {
                        return;
                    }
                    self.push_undo();
                    match self.doc.retile(w, h) {
                        Ok(tiles) => {
                            // The chosen tile may be gone; choose the first real tile if so.
                            let n = self.doc.tileset.as_ref().map_or(1, |t| t.tiles.len());
                            if crate::tilemap::tile_index(self.tile_brush) as usize >= n {
                                self.tile_brush = u32::from(n > 1);
                            }
                            self.panels.tiles_scroll = 0;
                            self.set_status(format!("Tiles are now {w} × {h}: {tiles} in the tileset"));
                            Ok(())
                        }
                        Err(e) => {
                            self.discard_undo_step();
                            Err(e)
                        }
                    }
                }
                _ => Err("Tile width and height must be numbers".into()),
            },
            ModalKind::TilemapSize(li) => match (num(&m.fields[0]), num(&m.fields[1])) {
                (Some(w), Some(h)) if li < self.doc.layers.len() => {
                    let before = self.snapshot();
                    match self.doc.make_tilemap(li, w, h) {
                        Ok(tiles) => {
                            self.push_snapshot(before);
                            let (cols, rows) = self.doc.grid_size().unwrap_or((0, 0));
                            self.set_status(format!("A {cols} × {rows} tilemap drawn from {tiles} tiles"));
                            Ok(())
                        }
                        Err(e) => Err(e),
                    }
                }
                _ => Err(format!("Tiles are 1 to {} pixels on a side", crate::tilemap::MAX_TILE)),
            },
            ModalKind::LayerProperties(li) => {
                let name = m.fields[0].trim().to_string();
                match (num(&m.fields[1]), li < self.doc.layers.len()) {
                    (_, false) => Err("That layer is gone".into()),
                    _ if name.is_empty() => Err("Name cannot be empty".into()),
                    (Some(p), true) if p != 100 && self.doc.layers[li].background => {
                        Err("The background layer is always fully opaque".into())
                    }
                    (Some(p @ 0..=100), true) => {
                        let opacity = ((p * 255 + 50) / 100) as u8;
                        let l = &self.doc.layers[li];
                        if l.name != name || l.opacity != opacity {
                            self.push_undo();
                            let l = &mut self.doc.layers[li];
                            l.name = name;
                            l.opacity = opacity;
                        }
                        Ok(())
                    }
                    _ => Err("Opacity must be 0 to 100".into()),
                }
            }
            ModalKind::Background => {
                let text = m.fields[0].trim().to_ascii_lowercase();
                let colour = if text.is_empty() || text == "none" {
                    Ok(None)
                } else {
                    parse_hex(&text).map(Some).ok_or_else(|| "Use #RRGGBB, #RRGGBBAA or none".to_string())
                };
                colour.map(|c| {
                    if c != self.doc.background {
                        self.push_undo();
                        self.doc.background = c;
                        self.dirty = true;
                    }
                })
            }
            ModalKind::RotateAngle => match num(&m.fields[0]) {
                Some(d @ 0..=359) => self.rotate_sprite(d as f64),
                _ => Err("Angle must be 0–359 degrees".into()),
            },
            ModalKind::Pipeline => {
                self.run_pipeline();
                Ok(())
            }
            ModalKind::PluginSettings(p) => self.apply_plugin_settings(p, &m.fields),
            ModalKind::SaveShortcutProfile => self.save_shortcut_profile(&m.fields[0]),
            kind @ (ModalKind::AdjustColours(_)
            | ModalKind::Noise
            | ModalKind::Dither
            | ModalKind::Pixelate
            | ModalKind::Convolve
            | ModalKind::ColourBalance) => match modal_filter(&kind, &m.fields) {
                Some(Ok(filter)) => {
                    self.filter_command_now(filter);
                    Ok(())
                }
                Some(Err(e)) => Err(e),
                None => Ok(()),
            },
            ModalKind::ReplaceColour => match (parse_hex(&m.fields[0]), parse_hex(&m.fields[1])) {
                (Some(from), Some(to)) => {
                    match self.adjust_colours(move |c| if c == from { to } else { c }) {
                        Ok(0) => self.set_status("No pixels of that colour"),
                        Ok(n) => self.set_status(format!("Replaced {n} pixels")),
                        Err(e) => self.set_status(e),
                    }
                    Ok(())
                }
                _ => Err("Use #RRGGBB or #RRGGBBAA for both colours".into()),
            },
            ModalKind::PaletteResize => match m.fields[0].trim().parse::<usize>() {
                Ok(n @ 1..=256) => {
                    let status = self.palette_resize(n);
                    self.set_status(status);
                    Ok(())
                }
                _ => Err("Swatches must be 1 to 256".into()),
            },
            ModalKind::RenamePreset(i) => match self.palette_presets.get(i).cloned() {
                None => Err("That palette is no longer listed".into()),
                Some(p) => match crate::palette::user_palette_dir() {
                    None => Err("There is no folder for palettes".into()),
                    Some(dir) => {
                        let others: Vec<_> = self
                            .palette_presets
                            .iter()
                            .enumerate()
                            .filter(|(j, _)| *j != i)
                            .map(|(_, q)| q.clone())
                            .collect();
                        crate::palette::rename_preset_in(&dir, &p, &m.fields[0], &others).map(|_| {
                            self.palette_presets = crate::palette::load_presets();
                            self.set_status(format!("Renamed palette to \"{}\"", m.fields[0].trim()));
                        })
                    }
                },
            },
            ModalKind::DeleteFolder(li) => {
                if choice != 0 {
                    return;
                }
                let block = self.doc.block(li.min(self.doc.layers.len().saturating_sub(1)));
                if self.doc.layers.get(li).is_some_and(|l| l.folder) && self.doc.layers.len() > block.len() {
                    self.push_undo();
                    self.remove_layer_block(li);
                    Ok(())
                } else {
                    Err("That folder is no longer there".into())
                }
            }
            ModalKind::DeletePreset(i) => match self.palette_presets.get(i).cloned() {
                None => Err("That palette is no longer listed".into()),
                Some(p) => match crate::palette::user_palette_dir() {
                    None => Err("There is no folder for palettes".into()),
                    Some(dir) => crate::palette::delete_preset_in(&dir, &p).map(|_| {
                        self.palette_presets = crate::palette::load_presets();
                        self.set_status(format!("Deleted palette \"{}\"", p.name));
                    }),
                },
            },
            ModalKind::FrameRecolour(i) => match (parse_hex(&m.fields[0]), self.palette.get(i).copied()) {
                (Some(c), Some(own)) => {
                    self.push_undo_with_palette();
                    let f = &mut self.doc.frames[self.frame];
                    f.recolours.retain(|e| e.0 != i);
                    if c != own {
                        f.recolours.push((i, c));
                        f.recolours.sort_by_key(|e| e.0);
                    }
                    self.set_status(format!("Frame {}: swatch {} shows {}", self.frame + 1, i + 1, hex(c)));
                    Ok(())
                }
                (None, _) => Err("Use #RRGGBB or #RRGGBBAA".into()),
                (_, None) => Err("That swatch is no longer in the palette".into()),
            },
            ModalKind::PaletteCycle => {
                let n = self.palette.len();
                let step = m.fields[2].trim().parse::<u32>().ok();
                match (num(&m.fields[0]), num(&m.fields[1]), step) {
                    (Some(a), Some(b), Some(ms))
                        if 1 <= a
                            && a < b
                            && b <= n
                            && (crate::doc::CYCLE_STEP_MIN..=crate::doc::CYCLE_STEP_MAX).contains(&ms) =>
                    {
                        let (from, to) = (a - 1, b - 1);
                        if self.doc.palette_cycles.iter().any(|c| from <= c.to && c.from <= to) {
                            Err("Cycles can't overlap".into())
                        } else {
                            self.push_undo();
                            self.doc.palette_cycles.push(crate::doc::PaletteCycle { from, to, step_ms: ms });
                            self.doc.palette_cycles.sort_by_key(|c| c.from);
                            self.set_status(format!("Cycling swatches {a}–{b}"));
                            Ok(())
                        }
                    }
                    _ => Err(format!("Use swatches 1 to {n}, first before last, and 10 to 10000 ms per step")),
                }
            }
            ModalKind::PaletteSectionNew => match section_name(&m.fields[0]) {
                Err(e) => Err(e),
                Ok(name) => {
                    let at = self.palette_sel;
                    if at >= self.palette.len() {
                        Err("Select a swatch to start the section at".into())
                    } else if self.doc.palette_sections.iter().any(|s| s.start == at) {
                        Err("A section already starts at this swatch".into())
                    } else {
                        self.push_undo_with_palette();
                        if self.doc.palette_sections.is_empty() && at > 0 {
                            self.doc
                                .palette_sections
                                .push(crate::doc::PaletteSection { name: String::new(), start: 0 });
                        }
                        self.doc.palette_sections.push(crate::doc::PaletteSection { name: name.clone(), start: at });
                        self.tidy_sections();
                        self.dirty = true;
                        self.set_status(format!("Added section \"{name}\""));
                        Ok(())
                    }
                }
            },
            ModalKind::PaletteSectionRename(k) => match section_name(&m.fields[0]) {
                Err(e) => Err(e),
                Ok(name) => {
                    if k < self.doc.palette_sections.len() {
                        self.push_undo_with_palette();
                        self.doc.palette_sections[k].name = name.clone();
                        self.dirty = true;
                        self.set_status(format!("Renamed section to \"{name}\""));
                    }
                    Ok(())
                }
            },
            ModalKind::SavePalette => match crate::settings::data_dir().map(|d| d.join("palettes")) {
                None => Err("There is no folder to save palettes in".into()),
                Some(dir) => {
                    let name = m.fields[0].trim().to_string();
                    crate::palette::save_preset_in(&dir, &name, &self.palette, &self.palette_presets).map(|_| {
                        self.palette_presets = crate::palette::load_presets();
                        self.set_status(format!("Saved palette \"{name}\""));
                    })
                }
            },
            ModalKind::PaletteRamp => match m.fields[0].trim().parse::<usize>() {
                Ok(n @ 2..=32) => {
                    let list = crate::palette::ramp(self.primary, self.secondary, n);
                    self.add_palette_colours(list);
                    Ok(())
                }
                _ => Err("Steps must be 2 to 32".into()),
            },
            ModalKind::PaletteFromSprite => match m.fields[0].trim().parse::<usize>() {
                Ok(n @ 2..=256) => {
                    let status = self.palette_from_sprite(n);
                    self.set_status(status);
                    Ok(())
                }
                _ => Err("Colours must be 2 to 256".into()),
            },
            ModalKind::ReduceColours => match m.fields[0].trim().parse::<usize>() {
                Ok(n @ 2..=256) => {
                    let status = self.reduce_colours(n);
                    self.set_status(status);
                    Ok(())
                }
                _ => Err("Colours must be 2 to 256".into()),
            },
            ModalKind::Slant { vertical, centred } => {
                match (m.fields[0].trim().parse::<i32>(), m.fields[1].trim().parse::<u32>()) {
                    (Ok(amount @ -64..=64), Ok(period @ 1..=64)) => {
                        self.slant_sprite(vertical, centred, amount, period)
                    }
                    _ => Err("Shift must be −64 to 64 pixels, and the step 1 to 64".into()),
                }
            }
            ModalKind::GridSize => match num(&m.fields[0]) {
                Some(n @ 2..=64) => {
                    self.grid_size = n as u32;
                    self.settings_dirty = true;
                    Ok(())
                }
                _ => Err("Grid size must be 2–64 pixels".into()),
            },
            ModalKind::ResizeSprite => match (num(&m.fields[0]), num(&m.fields[1])) {
                (Some(w @ 1..=MAX_SIDE), Some(h @ 1..=MAX_SIDE)) => {
                    if (w, h) != (self.doc.w, self.doc.h) {
                        self.push_undo();
                        self.doc.map_cels(w, h, |c| c.scaled(w, h));
                        self.selection = None;
                        self.fit_pending = true;
                    }
                    Ok(())
                }
                _ => Err(format!("Width and height must be 1–{MAX_SIDE}")),
            },
            ModalKind::TagProperties(i) => {
                let name = m.fields[0].trim().to_string();
                let frames = self.doc.frames.len();
                match (num(&m.fields[1]), num(&m.fields[2])) {
                    _ if name.is_empty() => Err("Name cannot be empty".into()),
                    (Some(from), Some(to)) if (1..=frames).contains(&from) && (from..=frames).contains(&to) => {
                        let (from, to) = (from - 1, to - 1);
                        if let Some(t) = self.doc.tags.get(i) {
                            if t.name != name || t.from != from || t.to != to {
                                self.push_undo();
                                if let Some(t) = self.doc.tags.get_mut(i) {
                                    (t.name, t.from, t.to) = (name, from, to);
                                }
                            }
                        }
                        Ok(())
                    }
                    _ => Err(format!("From and To must be frames 1 to {frames}, with From first")),
                }
            }
            ModalKind::CelProperties => self.apply_cel_properties(&m.fields),
            ModalKind::Rename => {
                let name = m.fields[0].trim().to_string();
                if name.is_empty() {
                    Err("Name cannot be empty".into())
                } else {
                    if self.doc.layers[self.layer].name != name {
                        self.push_undo();
                        self.doc.layers[self.layer].name = name;
                    }
                    Ok(())
                }
            }
            ModalKind::OnionColour => {
                let text = m.fields[0].trim().to_ascii_lowercase();
                if text == "natural" {
                    self.onion_tint = None;
                    Ok(())
                } else {
                    match parse_hex(&text) {
                        Some(c) => {
                            self.onion_tint = Some(c);
                            Ok(())
                        }
                        None => Err("Enter a colour as #RRGGBB, or natural".into()),
                    }
                }
            }
            ModalKind::PlaySpeed => match num(&m.fields[0]) {
                Some(p @ 10..=400) => {
                    self.play_speed = p as u32;
                    self.set_status(format!("Playback at {p}% speed"));
                    Ok(())
                }
                _ => Err("Playback speed must be 10–400%".into()),
            },
            ModalKind::FrameRate => match num(&m.fields[0]) {
                Some(fps @ 1..=1000) => {
                    // Each frame's duration is the time of one frame at this rate, in whole milliseconds.
                    let ms = ((1000 + fps / 2) / fps).clamp(1, 60_000) as u32;
                    let range = self.selected_frames();
                    if range.iter().any(|&f| self.doc.frames[f].duration != ms) {
                        self.push_undo();
                        for f in range {
                            self.doc.frames[f].duration = ms;
                        }
                    }
                    self.set_status(format!("Set {fps} frames per second on the selected frames"));
                    Ok(())
                }
                _ => Err("Frame rate must be 1–1000 frames per second".into()),
            },
            ModalKind::Duration => match num(&m.fields[0]) {
                Some(ms @ 1..=60_000) => {
                    self.run(Cmd::SetDuration(ms as u32));
                    Ok(())
                }
                _ => Err("Duration must be 1–60000 ms".into()),
            },
            ModalKind::TileProperties(t) => {
                let solid = match m.fields[1].trim().to_ascii_lowercase().as_str() {
                    "" | "no" | "n" => Ok(false),
                    "yes" | "y" => Ok(true),
                    _ => Err("Solid must be yes or no".to_string()),
                };
                solid.and_then(|solid| {
                    let name: String = m.fields[0].trim().chars().take(64).collect();
                    let props = crate::doc::TileProps { name, solid };
                    if self.doc.tileset.as_ref().is_none_or(|ts| ts.props.get(&t) == Some(&props)) {
                        return Ok(());
                    }
                    self.push_undo();
                    self.doc.set_tile_props(t, props)
                })
            }
            ModalKind::SliceProperties(i) => slice_fields(&m.fields).and_then(|(name, rect, pivot, centre)| {
                let same = self
                    .doc
                    .slices
                    .get(i)
                    .is_none_or(|s| s.name == name && s.rect == rect && s.pivot == pivot && s.centre == centre);
                if same {
                    return Ok(());
                }
                self.push_undo();
                let r = self.doc.set_slice(i, rect, pivot, centre).and_then(|()| self.doc.rename_slice(i, &name));
                if r.is_err() {
                    self.discard_undo_step();
                }
                r
            }),
            ModalKind::TilesetSize => match (num(&m.fields[0]), num(&m.fields[1])) {
                (Some(tw @ 1..=256), Some(th @ 1..=256)) => match self.tileset_sheet.take() {
                    None => Err("Choose a tile sheet first".into()),
                    Some(sheet) => self.doc.check_tile_size(tw, th).and_then(|()| {
                        self.push_undo();
                        let added = self.doc.import_tiles(&sheet, tw, th)?;
                        let total = self.doc.tileset.as_ref().map_or(0, |t| t.tiles.len() - 1);
                        self.set_status(format!("Added {added} tiles ({total} in the tileset)"));
                        Ok(())
                    }),
                },
                _ => Err("Tile width and height must be 1–256".into()),
            },
            ModalKind::GifScale => match num(&m.fields[0]) {
                Some(s @ 1..=16) => {
                    self.export_dialog(DialogFor::ExportGif(s), "Export GIF", "", "gif");
                    Ok(())
                }
                _ => Err("Scale must be 1–16".into()),
            },
            ModalKind::EditColor(i) => match parse_hex(&m.fields[0]) {
                Some(c) => {
                    if i < self.palette.len() {
                        if self.palette[i] != c {
                            self.push_undo_with_palette();
                            self.palette[i] = c;
                        }
                        self.palette_sel = i;
                    }
                    self.set_primary(c);
                    Ok(())
                }
                None => Err("Use #RRGGBB or #RRGGBBAA".into()),
            },
            ModalKind::Confirm(Pending::ReassignShortcut { target, other, chord }) => {
                // 0 = Accept, 1 = Decline
                if choice == 0 {
                    self.reassign_shortcut(target, other, chord)
                } else {
                    Ok(())
                }
            }
            ModalKind::Confirm(action) => {
                // 0 = Save, 1 = Don't save
                if choice == 1 && action == Pending::Quit {
                    // Discarding on purpose: don't keep a recovery copy either.
                    // (A closed tab keeps its changes for Reopen Closed.)
                    self.dirty = false;
                }
                // Saving may have to ask where first; then the action follows once it is saved.
                if choice == 1 || self.save(false, Some(action)) {
                    self.proceed(action);
                }
                Ok(())
            }
            ModalKind::Recover => {
                // Recover all, browse individual copies, or leave them for later.
                if choice == 0 {
                    self.restore_recovery();
                } else if choice == 1 {
                    self.recovery_manager();
                }
                Ok(())
            }
            ModalKind::RecoveryManager(entries) => {
                let Some(entry) = entries.get(m.choice) else { return };
                if choice == 1 {
                    self.modal_behind = Some(m);
                    self.modal = Some(Modal::new(ModalKind::DeleteRecovery(entry.clone()), vec![]));
                    return;
                }
                self.manage_recovery(entry, false)
            }
            ModalKind::DeleteRecovery(entry) => self.manage_recovery(&entry, true).map(|()| self.modal_behind = None),
            ModalKind::Preferences => match (num(&m.fields[0]), num(&m.fields[1])) {
                (Some(secs @ 0..=3600), Some(steps @ 0..=1000)) => {
                    self.autosave_secs = secs as f64;
                    self.undo_limit = steps;
                    self.settings_dirty = true;
                    Ok(())
                }
                _ => Err("Autosave must be 0–3600 seconds and undo 0–1000 steps (0 is unlimited)".into()),
            },
            ModalKind::SaveLayout => {
                let name = m.fields[0].trim().to_string();
                if name.is_empty() || name.contains('|') {
                    Err("Enter a name (without “|”)".into())
                } else {
                    let layout = self.panels.layout;
                    match self.saved_layouts.iter_mut().find(|(n, _)| *n == name) {
                        Some(entry) => entry.1 = layout,
                        None => self.saved_layouts.push((name.clone(), layout)),
                    }
                    self.set_status(format!("Saved layout “{name}”"));
                    self.layout_name = Some(name);
                    self.settings_dirty = true;
                    Ok(())
                }
            }
            ModalKind::FeatherSelection => match num(&m.fields[0]) {
                Some(n @ 1..=16) => self.feather_selection(n as u32),
                _ => Err("Use 1 to 16 pixels".into()),
            },
            ModalKind::ScaleSelection { smooth } => match (num(&m.fields[0]), num(&m.fields[1])) {
                (Some(w), Some(h)) => self.scale_selection(w, h, smooth),
                _ => Err("Width and height must be whole numbers".into()),
            },
            ModalKind::RotateSelection => match num(&m.fields[0]) {
                Some(d @ 0..=359) => self.free_transform(None, d as f64),
                _ => Err("Angle must be 0–359 degrees".into()),
            },
            ModalKind::FreeTransform => {
                match (num(&m.fields[0]), num(&m.fields[1]), m.fields[2].trim().parse::<f64>()) {
                    (Some(w @ 1..=MAX_SIDE), Some(h @ 1..=MAX_SIDE), Ok(deg)) => self.free_transform(Some((w, h)), deg),
                    _ => Err(format!("Width and height must be 1–{MAX_SIDE}, and the angle a number")),
                }
            }
            ModalKind::Perspective => match parse_corners(&m.fields[0]) {
                Some(corners) => self.perspective_selection(corners),
                None => Err("Give four corners as x,y: top-left, top-right, bottom-right, bottom-left".into()),
            },
            ModalKind::GrowSelection { contract } => match num(&m.fields[0]) {
                Some(n @ 1..=16) => {
                    self.grow_selection(n as i32, contract);
                    Ok(())
                }
                _ => Err("Use 1 to 16 pixels".into()),
            },
            ModalKind::ShadeRamp => {
                let text = m.fields[0].clone();
                let colours: Vec<Rgba> = text
                    .split(|c: char| c == ',' || c.is_whitespace() || c == ';')
                    .filter(|s| !s.is_empty())
                    .filter_map(crate::palette::parse_hex)
                    .collect();
                let entries =
                    text.split(|c: char| c == ',' || c.is_whitespace() || c == ';').filter(|s| !s.is_empty()).count();
                if entries != colours.len() {
                    Err("Each colour must look like #RRGGBB".into())
                } else if colours.len() == 1 {
                    Err("A ramp needs at least two colours, or none for the palette order".into())
                } else {
                    self.shade_ramp = colours;
                    self.set_status(if self.shade_ramp.is_empty() {
                        "Shading follows the palette order".to_string()
                    } else {
                        format!("Shading ramp: {} colours", self.shade_ramp.len())
                    });
                    Ok(())
                }
            }
            ModalKind::SheetExport => {
                // The options stay open while the save dialog is up, and close once the sheet is
                // written; cancelling the dialog leaves them open.
                self.export_dialog(DialogFor::ExportSheet, "Export Sprite Sheet", "-sheet", "png");
                self.modal = Some(m);
                return;
            }
            ModalKind::CommandSearch
            | ModalKind::FileSelector
            | ModalKind::Shortcuts
            | ModalKind::ChangeShortcuts
            | ModalKind::About
            | ModalKind::OnionSkin => Ok(()),
        };
        if let Err(e) = result {
            m.error = Some(e);
            self.modal = Some(m);
        }
    }

    // ------------------------------------------------------------ keyboard

    pub fn handle_keys(&mut self, inp: &Input) {
        self.handle_keys_inner(inp);
        self.hold_quick_preview(inp.preview_key);
        self.refresh_preview();
    }

    fn handle_keys_inner(&mut self, inp: &Input) {
        // While a shortcut is being changed, the keys are its new shortcut and nothing else runs.
        if self.shortcut_change.is_some() {
            self.shortcut_change_keys(inp);
            return;
        }
        if let Some(m) = &mut self.modal {
            for &ch in &inp.chars {
                if m.fields.is_empty() || ch.is_control() {
                    continue;
                }
                // A minus sign may start the amount of an adjustment that goes below zero.
                let signed = match m.kind {
                    ModalKind::AdjustColours(k) => k.range().0 < 0,
                    ModalKind::ColourBalance | ModalKind::Convolve => true,
                    _ => false,
                };
                let minus = signed && ch == '-' && m.fields[m.focus].is_empty();
                if !m.numeric() || ch.is_ascii_digit() || minus {
                    m.type_char(ch);
                    m.choice = 0;
                }
            }
            for &k in &inp.keys {
                match k {
                    Key::Backspace => {
                        m.choice = 0;
                        m.backspace();
                    }
                    Key::Delete if !m.fields.is_empty() => {
                        m.choice = 0;
                        m.delete_forward();
                    }
                    Key::Left | Key::Right | Key::Home | Key::End if !m.fields.is_empty() => {
                        let n = m.focused_len();
                        let (a, b) = m.selection();
                        let here = m.caret_pos();
                        // Without Shift, an arrow first collapses a selection to its near end.
                        let target = match k {
                            Key::Left if !inp.shift && a < b => a,
                            Key::Right if !inp.shift && a < b => b,
                            Key::Left => here.saturating_sub(1),
                            Key::Right => (here + 1).min(n),
                            Key::Home => 0,
                            _ => n,
                        };
                        m.move_caret(target, inp.shift);
                    }
                    Key::A if inp.ctrl && !m.fields.is_empty() => m.select_all(),
                    Key::Tab if !m.fields.is_empty() => {
                        m.focus = (m.focus + 1) % m.fields.len();
                        m.fresh = true;
                    }
                    // Command search handles Enter itself (it knows the list).
                    Key::Enter | Key::NumPadEnter
                        if m.kind != ModalKind::CommandSearch && m.kind != ModalKind::FileSelector =>
                    {
                        self.modal_accept(0);
                        return;
                    }
                    Key::Escape => {
                        self.modal = None;
                        return;
                    }
                    _ => {}
                }
            }
            return;
        }
        if self.popup.is_some() {
            if inp.keys.contains(&Key::Escape) {
                self.popup = None;
            }
            return;
        }
        if self.text_draft.is_some() && !inp.ctrl {
            for &ch in &inp.chars {
                if !ch.is_control() {
                    self.text_type(ch);
                }
            }
        }
        let (c, s, a) = (inp.ctrl, inp.shift, inp.alt);
        for &k in &inp.keys {
            let rebind = self.rebound_command(Chord::new(k, c, s, a));
            let cmd = match rebind {
                // A changed shortcut runs its command, but never while text is being typed.
                Some(r) if self.text_draft.is_none() => r,
                _ => match k {
                    Key::Enter | Key::NumPadEnter if self.text_draft.is_some() => {
                        self.finish_text();
                        None
                    }
                    Key::Escape if self.text_draft.is_some() => {
                        self.cancel_text();
                        None
                    }
                    Key::Backspace if self.text_draft.is_some() => {
                        self.text_backspace();
                        None
                    }
                    Key::Delete if self.text_draft.is_some() => {
                        self.text_delete();
                        None
                    }
                    // Alt and the arrow keys move the text being typed, a pixel at a time.
                    Key::Left | Key::Right | Key::Up | Key::Down if a && self.text_draft.is_some() => {
                        let (dx, dy) = match k {
                            Key::Left => (-1, 0),
                            Key::Right => (1, 0),
                            Key::Up => (0, -1),
                            _ => (0, 1),
                        };
                        self.text_move(dx, dy);
                        None
                    }
                    Key::Left if self.text_draft.is_some() => {
                        self.text_step(-1);
                        None
                    }
                    Key::Right if self.text_draft.is_some() => {
                        self.text_step(1);
                        None
                    }
                    Key::Home if self.text_draft.is_some() => {
                        self.text_jump(false);
                        None
                    }
                    Key::End if self.text_draft.is_some() => {
                        self.text_jump(true);
                        None
                    }
                    _ if self.text_draft.is_some() && !c && !a => None,
                    Key::N if c && s => Some(Cmd::LayerNew),
                    Key::N if c => Some(Cmd::New),
                    Key::N if a => Some(Cmd::FrameNew),
                    Key::O if c => Some(Cmd::Open),
                    Key::S if c && s => Some(Cmd::SaveAs),
                    Key::S if c => Some(Cmd::Save),
                    Key::E if c && s => Some(Cmd::ExportPng),
                    Key::E if c => Some(Cmd::LayerMergeDown),
                    Key::Q if c => Some(Cmd::Quit),
                    Key::Z if c && s => Some(Cmd::Redo),
                    Key::Z if c => Some(Cmd::Undo),
                    Key::Y if c => Some(Cmd::Redo),
                    Key::X if c => Some(Cmd::Cut),
                    Key::C if c => Some(Cmd::Copy),
                    Key::V if c => Some(Cmd::Paste),
                    Key::A if c => Some(Cmd::SelectAll),
                    Key::D if c => Some(Cmd::Deselect),
                    Key::D if a => Some(Cmd::FrameDuplicate),
                    Key::J if c => Some(Cmd::LayerDuplicate),
                    Key::G if c && s => Some(Cmd::ToggleSnapGrid),
                    Key::G if c => Some(Cmd::ToggleGrid),
                    Key::RightBracket if c => Some(Cmd::LayerUp),
                    Key::LeftBracket if c => Some(Cmd::LayerDown),
                    Key::Key0 | Key::NumPad0 if c => Some(Cmd::ZoomFit),
                    Key::Key1 | Key::NumPad1 if c => Some(Cmd::ZoomActual),
                    Key::Delete if a => Some(Cmd::FrameDelete),
                    Key::Delete | Key::Backspace => Some(Cmd::Delete),
                    Key::K if c => Some(Cmd::CommandSearch),
                    Key::W if c => Some(Cmd::CloseTab),
                    Key::T if c && s => Some(Cmd::ReopenClosed),
                    Key::Tab if c && s => Some(Cmd::PrevTab),
                    Key::Tab if c => Some(Cmd::NextTab),
                    Key::Tab if s => Some(Cmd::PreviousTool),
                    Key::Tab => Some(Cmd::ToggleCanvasOnly),
                    Key::PageUp if c => Some(Cmd::PrevTab),
                    Key::PageDown if c => Some(Cmd::NextTab),
                    Key::P if c && s => Some(Cmd::CommandSearch),
                    Key::F1 => Some(Cmd::Shortcuts),
                    Key::F11 => Some(Cmd::ToggleFullscreen),
                    Key::F2 => Some(Cmd::LayerRename),
                    Key::F3 => Some(Cmd::ToggleOnion),
                    Key::Equal | Key::NumPadPlus => Some(Cmd::ZoomIn),
                    Key::Minus | Key::NumPadMinus => Some(Cmd::ZoomOut),
                    Key::Comma if c => Some(Cmd::Preferences),
                    Key::Comma => Some(Cmd::FramePrev),
                    Key::Period => Some(Cmd::FrameNext),
                    Key::Home => Some(Cmd::FrameFirst),
                    Key::End => Some(Cmd::FrameLast),
                    Key::Enter | Key::NumPadEnter if self.bezier.is_some() => {
                        self.finish_bezier();
                        None
                    }
                    Key::Enter | Key::NumPadEnter if self.curve.is_some() => {
                        self.finish_curve();
                        None
                    }
                    Key::Enter | Key::NumPadEnter if self.transform.is_some() => {
                        self.apply_transform();
                        None
                    }
                    Key::Escape if self.transform.is_some() => {
                        self.transform = None;
                        None
                    }
                    Key::Enter | Key::NumPadEnter if self.polygon.is_some() => {
                        self.finish_polygon();
                        None
                    }
                    Key::Escape if self.bezier.is_some() => {
                        self.cancel_bezier();
                        None
                    }
                    Key::Escape if self.curve.is_some() => {
                        self.cancel_curve();
                        None
                    }
                    Key::Escape if self.polygon.is_some() => {
                        self.cancel_polygon();
                        None
                    }
                    Key::Enter | Key::NumPadEnter if self.lasso.is_some() => {
                        self.finish_lasso();
                        None
                    }
                    Key::Escape if self.lasso.is_some() => {
                        self.lasso = None;
                        self.set_status("Lasso cancelled");
                        None
                    }
                    Key::Enter | Key::NumPadEnter => {
                        if self.floating.is_some() {
                            self.commit_floating();
                            None
                        } else {
                            Some(Cmd::PlayToggle)
                        }
                    }
                    Key::Escape => {
                        if self.playing {
                            Some(Cmd::PlayToggle)
                        } else {
                            Some(Cmd::Deselect)
                        }
                    }
                    Key::Left => Some(Cmd::Nudge(-1, 0)),
                    Key::Right => Some(Cmd::Nudge(1, 0)),
                    Key::Up => Some(Cmd::Nudge(0, -1)),
                    Key::Down => Some(Cmd::Nudge(0, 1)),
                    _ if c || a => None,
                    Key::M => Some(Cmd::SetTool(Tool::Select)),
                    Key::B => Some(Cmd::SetTool(Tool::Pencil)),
                    Key::E => Some(Cmd::SetTool(Tool::Eraser)),
                    Key::G => Some(Cmd::SetTool(Tool::Fill)),
                    Key::I => Some(Cmd::SetTool(Tool::Picker)),
                    Key::L => Some(Cmd::SetTool(Tool::Line)),
                    Key::LeftBracket => Some(Cmd::BrushSmaller),
                    Key::RightBracket => Some(Cmd::BrushBigger),
                    Key::U => Some(Cmd::SetTool(Tool::Rectangle)),
                    Key::O => Some(Cmd::SetTool(Tool::Ellipse)),
                    Key::V => Some(Cmd::SetTool(Tool::Move)),
                    Key::H => Some(Cmd::SetTool(Tool::Hand)),
                    Key::F => Some(Cmd::SetTool(Tool::Freehand)),
                    Key::P => Some(Cmd::SetTool(Tool::Polygon)),
                    Key::S => Some(Cmd::SetTool(Tool::Spray)),
                    Key::A => Some(Cmd::SetTool(Tool::Airbrush)),
                    Key::D => Some(Cmd::SetTool(Tool::Gradient)),
                    Key::T => Some(Cmd::SetTool(Tool::Outline)),
                    Key::Z => Some(Cmd::SetTool(Tool::Zoom)),
                    Key::R => Some(Cmd::SetTool(Tool::Blur)),
                    Key::J => Some(Cmd::SetTool(Tool::Jumble)),
                    Key::C => Some(Cmd::SetTool(Tool::Curve)),
                    Key::W if !c => Some(Cmd::SetTool(Tool::Bezier)),
                    Key::K if !c => Some(Cmd::SetTool(Tool::Smudge)),
                    Key::Q if !c => Some(Cmd::SetTool(Tool::Shading)),
                    Key::N if !c => Some(Cmd::SetTool(Tool::ColourReplace)),
                    Key::Y if !c => Some(Cmd::SetTool(Tool::Text)),
                    Key::X => Some(Cmd::SwapColors),
                    _ => None,
                },
            };
            if let Some(cmd) = cmd {
                self.run(cmd);
            }
        }
    }
}

/// Reads four `x,y` pairs separated by spaces, in the order top-left, top-right, bottom-right,
/// bottom-left. None unless there are exactly four, each with two numbers.
pub fn parse_corners(text: &str) -> Option<[(f64, f64); 4]> {
    let pairs: Vec<(f64, f64)> = text
        .split_whitespace()
        .map(|pair| {
            let (x, y) = pair.split_once(',')?;
            Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
        })
        .collect::<Option<_>>()?;
    <[(f64, f64); 4]>::try_from(pairs).ok()
}

/// The commands whose shortcut can be changed in the shortcut settings: a stable name (saved in settings), the
/// command, and its built-in shortcut. Other keys keep their built-in meaning.
pub const REBINDABLE: &[(&str, &str, Cmd, Option<Chord>)] = &[
    ("new", "New sprite", Cmd::New, Some(Chord::new(Key::N, true, false, false))),
    ("open", "Open", Cmd::Open, Some(Chord::new(Key::O, true, false, false))),
    ("save", "Save", Cmd::Save, Some(Chord::new(Key::S, true, false, false))),
    ("save_as", "Save as", Cmd::SaveAs, Some(Chord::new(Key::S, true, true, false))),
    ("export_png", "Export image", Cmd::ExportPng, Some(Chord::new(Key::E, true, true, false))),
    ("quit", "Quit", Cmd::Quit, Some(Chord::new(Key::Q, true, false, false))),
    ("undo", "Undo", Cmd::Undo, Some(Chord::new(Key::Z, true, false, false))),
    ("redo", "Redo", Cmd::Redo, Some(Chord::new(Key::Z, true, true, false))),
    ("cut", "Cut", Cmd::Cut, Some(Chord::new(Key::X, true, false, false))),
    ("copy", "Copy", Cmd::Copy, Some(Chord::new(Key::C, true, false, false))),
    ("paste", "Paste", Cmd::Paste, Some(Chord::new(Key::V, true, false, false))),
    ("select_all", "Select all", Cmd::SelectAll, Some(Chord::new(Key::A, true, false, false))),
    ("deselect", "Deselect", Cmd::Deselect, Some(Chord::new(Key::D, true, false, false))),
    ("toggle_grid", "Show grid", Cmd::ToggleGrid, Some(Chord::new(Key::G, true, false, false))),
    ("toggle_snap_grid", "Snap to grid", Cmd::ToggleSnapGrid, Some(Chord::new(Key::G, true, true, false))),
    ("zoom_fit", "Zoom to fit", Cmd::ZoomFit, Some(Chord::new(Key::Key0, true, false, false))),
    ("zoom_actual", "Zoom to 100%", Cmd::ZoomActual, Some(Chord::new(Key::Key1, true, false, false))),
    ("zoom_in", "Zoom in", Cmd::ZoomIn, Some(Chord::new(Key::Equal, false, false, false))),
    ("zoom_out", "Zoom out", Cmd::ZoomOut, Some(Chord::new(Key::Minus, false, false, false))),
    ("command_search", "Command search", Cmd::CommandSearch, Some(Chord::new(Key::K, true, false, false))),
    ("preferences", "Preferences", Cmd::Preferences, Some(Chord::new(Key::Comma, true, false, false))),
    ("shortcuts", "Keyboard shortcuts", Cmd::Shortcuts, Some(Chord::new(Key::F1, false, false, false))),
    ("fullscreen", "Fullscreen", Cmd::ToggleFullscreen, Some(Chord::new(Key::F11, false, false, false))),
    ("toggle_onion", "Onion skin", Cmd::ToggleOnion, Some(Chord::new(Key::F3, false, false, false))),
    ("layer_rename", "Rename layer", Cmd::LayerRename, Some(Chord::new(Key::F2, false, false, false))),
    ("layer_new", "New layer", Cmd::LayerNew, Some(Chord::new(Key::N, true, true, false))),
    ("layer_duplicate", "Duplicate layer", Cmd::LayerDuplicate, Some(Chord::new(Key::J, true, false, false))),
    ("layer_merge_down", "Merge down", Cmd::LayerMergeDown, Some(Chord::new(Key::E, true, false, false))),
    ("layer_up", "Move layer up", Cmd::LayerUp, Some(Chord::new(Key::RightBracket, true, false, false))),
    ("layer_down", "Move layer down", Cmd::LayerDown, Some(Chord::new(Key::LeftBracket, true, false, false))),
    ("frame_new", "New frame", Cmd::FrameNew, Some(Chord::new(Key::N, false, false, true))),
    ("frame_duplicate", "Duplicate frame", Cmd::FrameDuplicate, Some(Chord::new(Key::D, false, false, true))),
    ("frame_delete", "Delete frame", Cmd::FrameDelete, Some(Chord::new(Key::Delete, false, false, true))),
    ("close_tab", "Close tab", Cmd::CloseTab, Some(Chord::new(Key::W, true, false, false))),
    ("reopen_closed", "Reopen closed tab", Cmd::ReopenClosed, Some(Chord::new(Key::T, true, true, false))),
    ("next_tab", "Next tab", Cmd::NextTab, Some(Chord::new(Key::Tab, true, false, false))),
    ("prev_tab", "Previous tab", Cmd::PrevTab, Some(Chord::new(Key::Tab, true, true, false))),
    ("swap_colours", "Swap colours", Cmd::SwapColors, Some(Chord::new(Key::X, false, false, false))),
    ("about", "About Sprixel", Cmd::About, None),
    ("open_docs", "Documentation", Cmd::OpenDocs, None),
    ("open_website", "Sprixel Website", Cmd::OpenWebsite, None),
    ("open_issues", "Report an Issue", Cmd::OpenIssues, None),
    ("check_updates", "Check for Updates", Cmd::CheckForUpdates, None),
    ("align_selection_to_grid", "Align Selection to Grid", Cmd::AlignSelectionToGrid, None),
    ("animation_join", "Join with Previous Section", Cmd::AnimationJoin, None),
    ("animation_split", "Start Section at This Frame", Cmd::AnimationSplit, None),
    ("background_colour", "Background Colour", Cmd::BackgroundColour, None),
    ("blur", "Blur", Cmd::Blur, None),
    ("canvas_size", "Canvas Size", Cmd::CanvasSize, None),
    ("cel_copy", "Copy Cels", Cmd::CelCopy, None),
    ("cel_delete", "Delete Cels", Cmd::CelDelete, None),
    ("cel_duplicate", "Duplicate Cels", Cmd::CelDuplicate, None),
    ("cel_link", "Link Cels", Cmd::CelLink, None),
    ("cel_move_earlier", "Move Cels Earlier", Cmd::CelMoveEarlier, None),
    ("cel_move_later", "Move Cels Later", Cmd::CelMoveLater, None),
    ("cel_paste", "Paste Cels", Cmd::CelPaste, None),
    ("cel_properties", "Cel Properties", Cmd::CelProperties, None),
    ("cel_unlink", "Unlink Cels", Cmd::CelUnlink, None),
    ("clear_brush_tip", "Use Round Nib", Cmd::ClearBrushTip, None),
    ("clear_canvas", "Clear Canvas", Cmd::ClearCanvas, None),
    ("clear_guides", "Clear Guides", Cmd::ClearGuides, None),
    ("clear_recent", "Clear Recent Files", Cmd::ClearRecent, None),
    ("colour_balance", "Colour Balance", Cmd::ColourBalance, None),
    ("continue_frames", "Continue Frames", Cmd::ContinueFrames, None),
    ("contract_selection", "Contract Selection", Cmd::ContractSelection, None),
    ("convolve", "Custom Kernel", Cmd::Convolve, None),
    ("crop_sprite", "Crop to Selection", Cmd::CropSprite, None),
    ("delete", "Delete", Cmd::Delete, Some(Chord::new(Key::Delete, false, false, false))),
    ("delete_brush_preset", "Delete Last Preset", Cmd::DeleteBrushPreset, None),
    ("delete_layout", "Delete Layout", Cmd::DeleteLayout, None),
    ("desaturate", "Desaturate", Cmd::Desaturate, None),
    ("dither", "Dither", Cmd::Dither, None),
    ("drop_shadow", "Drop Shadow", Cmd::DropShadow, None),
    ("duplicate_sprite", "Duplicate Sprite", Cmd::DuplicateSprite, None),
    ("edit_last_script", "Edit Last Script", Cmd::EditLastScript, None),
    ("expand_selection", "Expand Selection", Cmd::ExpandSelection, None),
    ("export_atlas", "Export Texture Atlas", Cmd::ExportAtlas, None),
    ("export_brush_presets", "Export Presets", Cmd::ExportBrushPresets, None),
    ("export_gif", "Export Animated GIF", Cmd::ExportGif, None),
    ("export_sheet", "Export Sprite Sheet", Cmd::ExportSheet, None),
    ("export_slices", "Export Slices", Cmd::ExportSlices, None),
    ("feather_selection", "Feather Selection", Cmd::FeatherSelection, None),
    ("fill_selection", "Fill Selection", Cmd::FillSelection, None),
    ("flip_h", "Flip Horizontal", Cmd::FlipH, None),
    ("flip_selection_h", "Flip Selection Horizontally", Cmd::FlipSelectionH, None),
    ("flip_selection_v", "Flip Selection Vertically", Cmd::FlipSelectionV, None),
    ("flip_v", "Flip Vertical", Cmd::FlipV, None),
    ("frame_copy", "Copy Frame", Cmd::FrameCopy, None),
    ("frame_duration", "Frame Duration", Cmd::FrameDuration, None),
    ("frame_first", "First Frame", Cmd::FrameFirst, Some(Chord::new(Key::Home, false, false, false))),
    ("frame_last", "Last Frame", Cmd::FrameLast, Some(Chord::new(Key::End, false, false, false))),
    ("frame_next", "Next Frame", Cmd::FrameNext, Some(Chord::new(Key::Period, false, false, false))),
    ("frame_paste", "Paste Frame", Cmd::FramePaste, None),
    ("frame_prev", "Previous Frame", Cmd::FramePrev, Some(Chord::new(Key::Comma, false, false, false))),
    ("frame_rate", "Frame Rate", Cmd::FrameRate, None),
    ("frame_recolour", "Recolour Swatch on This Frame", Cmd::FrameRecolour, None),
    ("frame_recolour_clear", "Clear This Frame's Recolours", Cmd::FrameRecolourClear, None),
    ("frame_reverse", "Reverse Frames", Cmd::FrameReverse, None),
    ("free_transform", "Free Transform", Cmd::FreeTransform, None),
    ("free_transform_values", "Free Transform by Values", Cmd::FreeTransformValues, None),
    ("glow", "Glow", Cmd::Glow, None),
    ("gradient_map", "Gradient Map", Cmd::GradientMap, None),
    ("grayscale_sprite", "Convert to Grayscale", Cmd::GrayscaleSprite, None),
    ("grid_size", "Grid Size", Cmd::GridSize, None),
    ("import_brush_presets", "Import Presets", Cmd::ImportBrushPresets, None),
    ("import_brush_tip", "Use a PNG as the Tip", Cmd::ImportBrushTip, None),
    ("import_font", "Import Font", Cmd::ImportFont, None),
    ("invert_colours", "Invert Colours", Cmd::InvertColours, None),
    ("invert_selection", "Invert Selection", Cmd::InvertSelection, None),
    ("layer_background_toggle", "Background Layer", Cmd::LayerBackgroundToggle, None),
    ("layer_copy", "Copy Layer", Cmd::LayerCopy, None),
    ("layer_delete", "Delete Layer", Cmd::LayerDelete, None),
    ("layer_effect_apply", "Apply Layer Effects to Pixels", Cmd::LayerEffectApply, None),
    ("layer_effect_clear", "Clear Layer Effects", Cmd::LayerEffectClear, None),
    ("layer_effect_remove_last", "Remove Last Effect", Cmd::LayerEffectRemoveLast, None),
    ("layer_export", "Export Layer as PNG", Cmd::LayerExport, None),
    ("layer_export_selected", "Export Selected Layers as Images", Cmd::LayerExportSelected, None),
    ("layer_export_tilemap", "Export Tilemap", Cmd::LayerExportTilemap, None),
    ("layer_flatten", "Flatten Image", Cmd::LayerFlatten, None),
    ("layer_import", "Import Layers", Cmd::LayerImport, None),
    ("layer_import_reference", "Import as Reference", Cmd::LayerImportReference, None),
    ("layer_import_tileset", "Import Tileset", Cmd::LayerImportTileset, None),
    ("layer_new_folder", "New Folder", Cmd::LayerNewFolder, None),
    ("layer_new_outside", "New Layer Outside Folder", Cmd::LayerNewOutside, None),
    ("layer_paste", "Paste Layer", Cmd::LayerPaste, None),
    ("layer_properties", "Layer Properties", Cmd::LayerProperties, None),
    ("layer_reference_toggle", "Reference Layer", Cmd::LayerReferenceToggle, None),
    ("layer_to_pixels", "Convert to Pixels", Cmd::LayerToPixels, None),
    ("layer_to_tilemap", "Convert to Tilemap", Cmd::LayerToTilemap, None),
    ("loop_toggle", "Loop", Cmd::LoopToggle, None),
    ("new_script", "New Script", Cmd::NewScript, None),
    ("new_window", "New Window", Cmd::NewWindow, None),
    ("noise", "Noise", Cmd::Noise, None),
    ("open_plugins_folder", "Open Plugins Folder", Cmd::OpenPluginsFolder, None),
    ("open_scripts_folder", "Open Scripts Folder", Cmd::OpenScriptsFolder, None),
    ("outline", "Outline", Cmd::Outline, None),
    ("palette_add", "Add Primary Colour", Cmd::PaletteAdd, None),
    ("palette_copy", "Copy Colour", Cmd::PaletteCopy, None),
    ("palette_cycle_add", "Add Cycle", Cmd::PaletteCycleAdd, None),
    ("palette_edit", "Edit Colour", Cmd::PaletteEdit, None),
    ("palette_export", "Export Palette", Cmd::PaletteExport, None),
    ("palette_from_sprite", "Palette from Sprite", Cmd::PaletteFromSprite, None),
    ("palette_import", "Import Palette", Cmd::PaletteImport, None),
    ("palette_paste", "Paste Colour", Cmd::PalettePaste, None),
    ("palette_ramp", "Colour Ramp", Cmd::PaletteRamp, None),
    ("palette_remove", "Remove Colour", Cmd::PaletteRemove, None),
    ("palette_replace", "Replace Swatch with Primary", Cmd::PaletteReplace, None),
    ("palette_reset", "Reset Palette", Cmd::PaletteReset, None),
    ("palette_resize", "Resize Palette", Cmd::PaletteResize, None),
    ("palette_save_as_preset", "Save as Preset", Cmd::PaletteSaveAsPreset, None),
    ("palette_section_clear", "Clear Sections", Cmd::PaletteSectionClear, None),
    ("palette_section_new", "New Section Here", Cmd::PaletteSectionNew, None),
    ("palette_section_remove", "Remove Section", Cmd::PaletteSectionRemove, None),
    ("palette_section_rename", "Rename Section", Cmd::PaletteSectionRename, None),
    ("perspective_selection", "Perspective", Cmd::PerspectiveSelection, None),
    ("perspective_values", "Perspective by Corners", Cmd::PerspectiveValues, None),
    ("pipeline_clear", "Clear Pipeline", Cmd::PipelineClear, None),
    ("pipeline_remove_last", "Remove Last Step", Cmd::PipelineRemoveLast, None),
    ("pipeline_run", "Run Pipeline", Cmd::PipelineRun, None),
    ("pipeline_show", "Show Pipeline", Cmd::PipelineShow, None),
    ("pixelate", "Pixelate", Cmd::Pixelate, None),
    ("play_speed", "Playback Speed", Cmd::PlaySpeed, None),
    ("play_stop", "Stop", Cmd::PlayStop, None),
    ("play_toggle", "Play or Pause", Cmd::PlayToggle, None),
    ("plugin_reload", "Reload Plugins", Cmd::PluginReload, None),
    ("preview_window", "Preview in New Window", Cmd::PreviewWindow, None),
    ("previous_tool", "Previous Tool", Cmd::PreviousTool, Some(Chord::new(Key::Tab, false, true, false))),
    ("reduce_colours", "Reduce Colours", Cmd::ReduceColours, None),
    ("remove_unused_tiles", "Remove Unused Tiles", Cmd::RemoveUnusedTiles, None),
    ("replace_colour", "Replace Colour", Cmd::ReplaceColour, None),
    ("reset_default_palette", "Use Built-in Default", Cmd::ResetDefaultPalette, None),
    ("reset_layout", "Reset Layout", Cmd::ResetLayout, None),
    ("reset_shortcuts", "Reset All Shortcuts", Cmd::ResetShortcuts, None),
    ("resize_sprite", "Resize Sprite", Cmd::ResizeSprite, None),
    ("rotate_angle", "Rotate by Angle", Cmd::RotateAngle, None),
    ("rotate_ccw", "Rotate 90° Anticlockwise", Cmd::RotateCcw, None),
    ("rotate_cw", "Rotate 90° Clockwise", Cmd::RotateCw, None),
    ("rotate_selection_by_angle", "Rotate Selection by Angle", Cmd::RotateSelectionByAngle, None),
    ("rotate_selection_ccw", "Rotate Selection 90° Anticlockwise", Cmd::RotateSelectionCcw, None),
    ("rotate_selection_cw", "Rotate Selection 90° Clockwise", Cmd::RotateSelectionCw, None),
    ("rotate_selection_half", "Rotate Selection 180°", Cmd::RotateSelectionHalf, None),
    ("run_last_script", "Run Last Script", Cmd::RunLastScript, None),
    ("run_script_file", "Run Script", Cmd::RunScriptFile, None),
    ("save_brush_preset", "Save Current as Preset", Cmd::SaveBrushPreset, None),
    ("save_layout", "Save Layout As", Cmd::SaveLayout, None),
    ("save_shortcut_profile", "Save Current as Profile", Cmd::SaveShortcutProfile, None),
    ("scale_selection", "Scale Selection", Cmd::ScaleSelection, None),
    ("select_contour", "Select Contour", Cmd::SelectContour, None),
    ("selection_to_new_layer", "Selection to New Layer", Cmd::SelectionToNewLayer, None),
    ("set_default_palette", "Set as Default Palette", Cmd::SetDefaultPalette, None),
    ("sharpen", "Sharpen", Cmd::Sharpen, None),
    ("smooth_scale_selection", "Smooth Scale Selection", Cmd::SmoothScaleSelection, None),
    ("sprite_properties", "Sprite Properties", Cmd::SpriteProperties, None),
    ("stroke_selection", "Stroke Selection", Cmd::StrokeSelection, None),
    ("tag_add", "Add Tag from Selection", Cmd::TagAdd, None),
    ("tilemap_flip_x", "Flip Tilemap Cells Horizontally", Cmd::TilemapFlipX, None),
    ("tilemap_flip_y", "Flip Tilemap Cells Vertically", Cmd::TilemapFlipY, None),
    ("tilemap_turn", "Turn Tilemap Cells", Cmd::TilemapTurn, None),
    ("tile_size", "Tile Size", Cmd::TileSize, None),
    ("repeat_cells", "Repeat Cells", Cmd::RepeatCells, None),
    (
        "toggle_canvas_only",
        "Hide Panels and Bars",
        Cmd::ToggleCanvasOnly,
        Some(Chord::new(Key::Tab, false, false, false)),
    ),
    ("toggle_cycles_playing", "Play Cycles in Preview", Cmd::ToggleCyclesPlaying, None),
    ("toggle_grayscale_mode", "Grayscale Mode", Cmd::ToggleGrayscaleMode, None),
    ("toggle_indexed", "Indexed Mode", Cmd::ToggleIndexed, None),
    ("toggle_onion_current_only", "Onion Skin, Current Layer Only", Cmd::ToggleOnionCurrentOnly, None),
    ("toggle_palette_lock", "Lock Palette", Cmd::TogglePaletteLock, None),
    ("toggle_rulers", "Rulers", Cmd::ToggleRulers, None),
    ("toggle_split_view", "Split View", Cmd::ToggleSplitView, None),
    ("toggle_tile_grid", "Tile Grid", Cmd::ToggleTileGrid, None),
    ("toggle_tile_preview", "Tile Preview (3 × 3)", Cmd::ToggleTilePreview, None),
    ("toggle_transparent", "Show Transparent", Cmd::ToggleTransparent, None),
    ("trim_sprite", "Trim Transparent Pixels", Cmd::TrimSprite, None),
    ("tool_select", "Tool: select", Cmd::SetTool(Tool::Select), Some(Chord::new(Key::M, false, false, false))),
    ("tool_pencil", "Tool: pencil", Cmd::SetTool(Tool::Pencil), Some(Chord::new(Key::B, false, false, false))),
    ("tool_eraser", "Tool: eraser", Cmd::SetTool(Tool::Eraser), Some(Chord::new(Key::E, false, false, false))),
    ("tool_fill", "Tool: fill", Cmd::SetTool(Tool::Fill), Some(Chord::new(Key::G, false, false, false))),
    ("tool_picker", "Tool: picker", Cmd::SetTool(Tool::Picker), Some(Chord::new(Key::I, false, false, false))),
    ("tool_line", "Tool: line", Cmd::SetTool(Tool::Line), Some(Chord::new(Key::L, false, false, false))),
    ("tool_rectangle", "Tool: rectangle", Cmd::SetTool(Tool::Rectangle), Some(Chord::new(Key::U, false, false, false))),
    ("tool_ellipse", "Tool: ellipse", Cmd::SetTool(Tool::Ellipse), Some(Chord::new(Key::O, false, false, false))),
    ("tool_move", "Tool: move", Cmd::SetTool(Tool::Move), Some(Chord::new(Key::V, false, false, false))),
    ("tool_hand", "Tool: hand", Cmd::SetTool(Tool::Hand), Some(Chord::new(Key::H, false, false, false))),
    ("tool_freehand", "Tool: freehand", Cmd::SetTool(Tool::Freehand), Some(Chord::new(Key::F, false, false, false))),
    ("tool_polygon", "Tool: polygon", Cmd::SetTool(Tool::Polygon), Some(Chord::new(Key::P, false, false, false))),
    ("tool_spray", "Tool: spray", Cmd::SetTool(Tool::Spray), Some(Chord::new(Key::S, false, false, false))),
    ("tool_airbrush", "Tool: airbrush", Cmd::SetTool(Tool::Airbrush), Some(Chord::new(Key::A, false, false, false))),
    ("tool_gradient", "Tool: gradient", Cmd::SetTool(Tool::Gradient), Some(Chord::new(Key::D, false, false, false))),
    ("tool_outline", "Tool: outline", Cmd::SetTool(Tool::Outline), Some(Chord::new(Key::T, false, false, false))),
    ("tool_zoom", "Tool: zoom", Cmd::SetTool(Tool::Zoom), Some(Chord::new(Key::Z, false, false, false))),
    ("tool_blur", "Tool: blur", Cmd::SetTool(Tool::Blur), Some(Chord::new(Key::R, false, false, false))),
    ("tool_jumble", "Tool: jumble", Cmd::SetTool(Tool::Jumble), Some(Chord::new(Key::J, false, false, false))),
    ("tool_curve", "Tool: curve", Cmd::SetTool(Tool::Curve), Some(Chord::new(Key::C, false, false, false))),
    ("tool_bezier", "Tool: bezier", Cmd::SetTool(Tool::Bezier), Some(Chord::new(Key::W, false, false, false))),
    ("tool_smudge", "Tool: smudge", Cmd::SetTool(Tool::Smudge), Some(Chord::new(Key::K, false, false, false))),
    ("tool_shading", "Tool: shading", Cmd::SetTool(Tool::Shading), Some(Chord::new(Key::Q, false, false, false))),
    (
        "tool_colour_replace",
        "Tool: colour replace",
        Cmd::SetTool(Tool::ColourReplace),
        Some(Chord::new(Key::N, false, false, false)),
    ),
    ("tool_text", "Tool: text", Cmd::SetTool(Tool::Text), Some(Chord::new(Key::Y, false, false, false))),
    ("tool_ellipse_select", "Tool: ellipse select", Cmd::SetTool(Tool::EllipseSelect), None),
    ("tool_lasso", "Tool: lasso", Cmd::SetTool(Tool::Lasso), None),
    ("tool_polygon_lasso", "Tool: polygon lasso", Cmd::SetTool(Tool::PolygonLasso), None),
    ("tool_magic_wand", "Tool: magic wand", Cmd::SetTool(Tool::MagicWand), None),
    ("tool_brush", "Tool: brush", Cmd::SetTool(Tool::Brush), None),
    ("tool_filled_rectangle", "Tool: filled rectangle", Cmd::SetTool(Tool::FilledRectangle), None),
    ("tool_filled_ellipse", "Tool: filled ellipse", Cmd::SetTool(Tool::FilledEllipse), None),
    ("tool_dither", "Tool: dither", Cmd::SetTool(Tool::Dither), None),
    ("tool_tile", "Tool: tile", Cmd::SetTool(Tool::Tile), None),
    ("tool_slice", "Tool: slice", Cmd::SetTool(Tool::Slice), None),
];

/// Puts `name` at the front of a list of recent names, keeping at most `keep`.
pub(crate) fn remember_name(list: &mut Vec<String>, name: String, keep: usize) {
    list.retain(|n| *n != name);
    list.insert(0, name);
    list.truncate(keep);
}

/// The cel as an open filter dialog would leave it. `key` records the dialog's values it was made from.
#[derive(Clone, Debug)]
pub(crate) struct Preview {
    pub key: String,
    pub frame: usize,
    pub layer: usize,
    pub cel: Image,
}

/// A filter, as a function of the cel's image.
type ModalFilter = Box<dyn Fn(&Image) -> Image>;

fn boxed(f: impl Fn(&Image) -> Image + 'static) -> ModalFilter {
    Box::new(f)
}

/// The filter that a filter dialog's values describe. Shared by Apply and the live preview. `None` for a dialog
/// that is not a filter; `Some(Err)` when its values are not valid.
pub(crate) fn modal_filter(kind: &ModalKind, fields: &[String]) -> Option<Result<ModalFilter, String>> {
    let whole = |s: &str| s.trim().parse::<i32>().ok();
    let count = |s: &str| s.trim().parse::<usize>().ok();
    let first = fields.first().map_or("", String::as_str);
    Some(match kind {
        ModalKind::AdjustColours(adjust) => {
            let adjust = *adjust;
            let (lo, hi) = adjust.range();
            match whole(first) {
                Some(n) if (lo..=hi).contains(&n) => {
                    Ok(boxed(move |img| crate::effects::map_pixels(img, |c| adjust.apply(n, c))))
                }
                _ => Err(format!("Use a whole number from {lo} to {hi}")),
            }
        }
        ModalKind::Noise => match count(first) {
            Some(n @ 1..=100) => Ok(boxed(move |img| crate::effects::noise(img, n as i32))),
            _ => Err("Amount must be 1 to 100".into()),
        },
        ModalKind::Dither => match count(first) {
            Some(n @ 2..=16) => Ok(boxed(move |img| crate::effects::dither(img, n as i32))),
            _ => Err("Levels must be 2 to 16".into()),
        },
        ModalKind::Pixelate => match count(first) {
            Some(n @ 2..=64) => Ok(boxed(move |img| crate::effects::pixelate(img, n))),
            _ => Err("Block size must be 2 to 64 pixels".into()),
        },
        ModalKind::ColourBalance => {
            let parsed: Vec<Option<i32>> =
                fields.iter().take(3).map(|f| whole(f).filter(|n| (-100..=100).contains(n))).collect();
            match parsed.as_slice() {
                [Some(r), Some(g), Some(b)] => {
                    let offsets = [*r, *g, *b];
                    Ok(boxed(move |img| crate::effects::map_pixels(img, |c| crate::adjust::balance(c, offsets))))
                }
                _ => Err("Use whole numbers from -100 to 100".into()),
            }
        }
        ModalKind::Convolve => {
            let nums: Vec<Option<i32>> = fields.iter().map(|f| whole(f)).collect();
            match nums.as_slice() {
                [Some(a), Some(b), Some(c), Some(d), Some(e), Some(f), Some(g), Some(h), Some(i), Some(div)]
                    if *div != 0 =>
                {
                    let k = [
                        [*a as f32, *b as f32, *c as f32],
                        [*d as f32, *e as f32, *f as f32],
                        [*g as f32, *h as f32, *i as f32],
                    ];
                    let kernel = (k, *div as f32);
                    Ok(boxed(move |img| crate::effects::convolve(img, &kernel)))
                }
                _ => Err("Use whole numbers for the kernel, and a divisor that is not zero".into()),
            }
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preference_lists_open_and_close() {
        let mut app = App::new();
        assert_eq!(app.pref_menu, None);
        app.run(Cmd::OpenPrefMenu(Some(PrefField::FrameRate)));
        assert_eq!(app.pref_menu, Some(PrefField::FrameRate));
        app.run(Cmd::OpenPrefMenu(None));
        assert_eq!(app.pref_menu, None);
        // Opening the Preferences dialog starts with every list closed.
        app.run(Cmd::OpenPrefMenu(Some(PrefField::Theme)));
        app.run(Cmd::Preferences);
        assert_eq!(app.pref_menu, None);
    }

    /// Marks the active document as edited.
    fn edit(app: &mut App, x: i32) {
        app.push_undo();
        app.doc.cel_mut(0, 0).set(x, 0, [255, 0, 0, 255]);
    }

    fn accept_new(app: &mut App) {
        app.run(Cmd::New);
        app.modal_accept(0);
    }

    #[test]
    fn palette_colours_copy_and_paste_as_new_swatches() {
        let mut app = App::new();
        let before = app.palette.len();
        app.palette_sel = 0;
        app.run(Cmd::PaletteCopy);
        let c = app.palette[0];
        assert_eq!(app.palette_clip, Some(c));
        // A colour already in the palette is selected, not added again.
        app.palette_sel = 1;
        app.run(Cmd::PalettePaste);
        assert_eq!((app.palette.len(), app.palette_sel), (before, 0));
        // A new colour goes in after the selected swatch.
        app.palette_clip = Some([1, 2, 3, 255]);
        app.palette_sel = 1;
        app.run(Cmd::PalettePaste);
        assert_eq!(app.palette.len(), before + 1);
        assert_eq!((app.palette[2], app.palette_sel), ([1, 2, 3, 255], 2));
        // With no swatch selected, copying does nothing and the clipboard stays.
        app.palette_sel = usize::MAX;
        app.run(Cmd::PaletteCopy);
        assert_eq!(app.palette_clip, Some([1, 2, 3, 255]));
        // A full palette takes no more.
        app.palette = (0..256).map(|i| [i as u8, 0, 0, 255]).collect();
        app.palette_clip = Some([9, 9, 9, 255]);
        app.palette_sel = 0;
        app.run(Cmd::PalettePaste);
        assert_eq!(app.palette.len(), 256);
    }

    #[test]
    fn a_tag_selects_and_plays_only_its_frames() {
        let mut app = App::new();
        for _ in 0..3 {
            app.run(Cmd::FrameNew);
        }
        app.frame_anchor = 1;
        app.frame = 2;
        app.run(Cmd::TagAdd);
        assert_eq!(app.doc.tags.len(), 1);
        assert_eq!(app.doc.tags[0].name, "Tag 1");
        app.run(Cmd::TagSelect(0));
        assert_eq!((app.frame, app.frame_range()), (1, 1..3));
        assert_eq!(app.play_range(), 1..3);
        app.doc.animations[0].looping = true;
        app.run(Cmd::PlayToggle);
        for _ in 0..4 {
            app.tick(150.0);
            assert!((1..3).contains(&app.frame), "playback left the tag: frame {}", app.frame);
        }
        assert!(app.playing);
    }

    #[test]
    fn selecting_frames_by_hand_clears_the_tag_and_deleting_one_shifts_the_choice() {
        let mut app = App::new();
        for _ in 0..3 {
            app.run(Cmd::FrameNew);
        }
        app.frame_anchor = 0;
        app.frame = 1;
        app.run(Cmd::TagAdd);
        app.frame_anchor = 2;
        app.frame = 3;
        app.run(Cmd::TagAdd);
        app.run(Cmd::TagSelect(1));
        assert_eq!(app.play_tag, Some(1));
        app.run(Cmd::TagDelete(0));
        assert_eq!(app.play_tag, Some(0), "the chosen tag moves down the list");
        app.run(Cmd::FrameSelect(0));
        assert_eq!(app.play_tag, None);
        assert_eq!(app.play_range(), app.doc.frames_of(0));
    }

    #[test]
    fn trim_resize_and_crop_sprite() {
        let mut app = App::new();
        app.doc = Sprite::new(8, 8);
        app.doc.cel_mut(0, 0).set(2, 3, [1, 2, 3, 255]);
        app.doc.cel_mut(0, 0).set(4, 5, [1, 2, 3, 255]);

        app.run(Cmd::TrimSprite);
        assert_eq!((app.doc.w, app.doc.h), (3, 3));

        app.run(Cmd::ResizeSprite);
        app.modal.as_mut().unwrap().fields = vec!["6".into(), "4".into()];
        app.modal_accept(0);
        assert_eq!((app.doc.w, app.doc.h), (6, 4));
        assert_eq!(app.doc.cel(0, 0).get(0, 0), [1, 2, 3, 255]);

        app.run(Cmd::CropSprite);
        assert_eq!((app.doc.w, app.doc.h), (6, 4), "no selection, nothing to crop");
        app.selection = Some(IRect::new(1, 1, 2, 2));
        app.run(Cmd::CropSprite);
        assert_eq!((app.doc.w, app.doc.h), (2, 2));
        assert_eq!(app.selection, None);
    }

    #[test]
    fn a_profile_name_is_read_from_icc_data() {
        // A version 2 profile: a header, one tag ('desc') that holds an ASCII name.
        let name = b"Test RGB\0";
        let mut p = vec![0u8; 128];
        p.extend_from_slice(&1u32.to_be_bytes());
        p.extend_from_slice(b"desc");
        p.extend_from_slice(&144u32.to_be_bytes());
        p.extend_from_slice(&(12 + name.len() as u32).to_be_bytes());
        p.extend_from_slice(b"desc\0\0\0\0");
        p.extend_from_slice(&(name.len() as u32).to_be_bytes());
        p.extend_from_slice(name);
        assert_eq!(crate::formats::icc_description(&p).as_deref(), Some("Test RGB"));
        assert_eq!(crate::formats::icc_description(&p[..140]), None, "a cut-off profile gives no name");
    }

    #[test]
    fn sprite_properties_summarise_the_document() {
        let mut app = App::new();
        app.doc = Sprite::new(8, 4);
        app.doc.layers.push(Layer { visible: false, ..Layer::new("hidden") });
        app.doc.frames.push(Frame {
            duration: 250,
            cels: vec![Arc::new(Image::new(8, 4)), Arc::new(Image::new(8, 4))],
            hidden: Vec::new(),
            links: Vec::new(),
            recolours: Vec::new(),
            grids: Vec::new(),
            cel_opacity: Vec::new(),
        });
        let lines = app.sprite_properties();
        assert_eq!(lines[0], "Size: 8 × 4 px");
        assert_eq!(lines[1], "Layers: 2 (1 hidden)");
        assert_eq!(lines[2], "Frames: 2");
        assert_eq!(lines[3], "Duration: 350 ms");
        app.run(Cmd::SpriteProperties);
        assert_eq!(app.modal.as_ref().map(|m| &m.kind), Some(&ModalKind::SpriteProperties));
    }

    #[test]
    fn guides_are_pulled_from_rulers_and_removed_off_sprite() {
        let mut app = App::new();
        app.doc = Sprite::new(8, 8);
        app.guide_press(true, (0, 3));
        app.guide_move((0, 5));
        app.guide_release();
        assert_eq!(app.doc.guides, vec![Guide::Horizontal(5)]);

        app.guide_press(false, (2, 0));
        app.guide_move((-1, 0));
        app.guide_release();
        assert_eq!(app.doc.guides, vec![Guide::Horizontal(5)], "a guide dragged off the sprite is removed");

        app.run(Cmd::ClearGuides);
        assert!(app.doc.guides.is_empty());
    }

    #[test]
    fn rulers_toggle_and_persist() {
        let mut app = App::new();
        assert!(!app.show_rulers);
        app.run(Cmd::ToggleRulers);
        assert!(app.show_rulers);
        assert!(app.settings((800, 600)).show_rulers);
    }

    #[test]
    fn background_dialog_sets_and_clears_the_colour() {
        let mut app = App::new();
        app.run(Cmd::BackgroundColour);
        assert_eq!(app.modal.as_ref().unwrap().fields[0], "none");
        app.modal.as_mut().unwrap().fields = vec!["#FF8800".into()];
        app.modal_accept(0);
        assert_eq!(app.doc.background, Some([255, 136, 0, 255]));
        app.modal_accept(0); // no modal open: nothing happens

        app.run(Cmd::BackgroundColour);
        app.modal.as_mut().unwrap().fields = vec!["blue-ish".into()];
        app.modal_accept(0);
        assert_eq!(app.doc.background, Some([255, 136, 0, 255]), "bad input is refused");

        app.run(Cmd::BackgroundColour);
        app.modal.as_mut().unwrap().fields = vec!["none".into()];
        app.modal_accept(0);
        assert_eq!(app.doc.background, None);
    }

    #[test]
    fn rotate_by_angle_dialog_turns_every_frame_and_can_be_undone() {
        let mut app = App::new();
        app.doc = Sprite::new(8, 8);
        app.doc.cel_mut(0, 0).map_pixels(|_| [9, 9, 9, 255]);
        app.run(Cmd::RotateAngle);
        app.modal.as_mut().unwrap().fields = vec!["400".into()];
        app.modal_accept(0);
        assert!(app.modal.is_some(), "out-of-range angles are refused");
        app.modal.as_mut().unwrap().fields = vec!["45".into()];
        app.modal_accept(0);
        assert!(app.modal.is_none());
        assert_eq!(app.doc.cel(0, 0).get(0, 0), CLEAR, "the corners were turned away");
        app.run(Cmd::Undo);
        assert_eq!(app.doc.cel(0, 0).get(0, 0), [9, 9, 9, 255]);
    }

    /// A 8×8 sprite with two layers: the bottom one and the one above it.
    #[test]
    fn skew_and_shear_grow_the_canvas_and_can_be_undone() {
        let mut app = App::new();
        app.doc = Sprite::new(4, 4);
        app.doc.cel_mut(0, 0).map_pixels(|_| [9, 9, 9, 255]);
        app.run(Cmd::SlantDialog { vertical: false, centred: false });
        assert!(app.modal.is_some());
        app.modal.as_mut().unwrap().fields = vec!["1".into(), "2".into()];
        app.modal_accept(0);
        assert_eq!(app.doc.w, 5, "the lower rows lean one pixel further, so the canvas gains a column");
        assert_eq!(app.doc.h, 4);
        assert_eq!(app.doc.cel(0, 0).w, 5, "every cel grows with the canvas");
        app.run(Cmd::Undo);
        assert_eq!((app.doc.w, app.doc.h), (4, 4));
        assert_eq!(app.doc.cel(0, 0).get(0, 0), [9, 9, 9, 255]);
    }

    #[test]
    fn a_slant_that_is_too_large_or_out_of_range_is_refused() {
        let mut app = App::new();
        // Four columns each shifting up to 64 pixels per row would add 192 rows to a 2048-row sprite.
        app.doc = Sprite::new(4, 2048);
        app.run(Cmd::SlantDialog { vertical: true, centred: true });
        app.modal.as_mut().unwrap().fields = vec!["100".into(), "4".into()];
        app.modal_accept(0);
        assert!(app.modal.is_some(), "shifts past 64 pixels are refused");
        app.modal.as_mut().unwrap().fields = vec!["64".into(), "1".into()];
        app.modal_accept(0);
        assert!(app.modal.is_some(), "a shear this steep would need more than the canvas limit");
        assert_eq!((app.doc.w, app.doc.h), (4, 2048));
    }

    #[test]
    fn rotate_180_turns_every_cel_round_and_back_again() {
        let mut app = App::new();
        app.doc = Sprite::new(3, 2);
        app.doc.cel_mut(0, 0).set(0, 0, [4, 4, 4, 255]);
        app.run(Cmd::Rotate180);
        assert_eq!(app.doc.cel(0, 0).get(2, 1), [4, 4, 4, 255]);
        app.run(Cmd::Rotate180);
        assert_eq!(app.doc.cel(0, 0).get(0, 0), [4, 4, 4, 255]);
    }

    #[test]
    fn pixel_aspect_widens_columns_without_touching_the_pixels() {
        let mut app = App::new();
        app.doc = Sprite::new(4, 4);
        app.zoom = 4.0;
        app.pixel_aspect = 2;
        let (ox, oy) = app.origin();
        // Each column is 8 screen pixels wide, but each row is still 4 tall.
        for x in 0..4 {
            assert_eq!(app.screen_to_doc(ox + x * 8 + 1, oy + 1).0, x, "column {x}");
        }
        for y in 0..4 {
            assert_eq!(app.screen_to_doc(ox + 1, oy + y * 4 + 1).1, y, "row {y}");
        }
        assert_eq!((app.doc.w, app.doc.h), (4, 4), "the sprite size is unchanged");
        app.pixel_aspect = 1;
        let (ox, _) = app.origin();
        assert_eq!(app.screen_to_doc(ox + 5, 0).0, 1, "back to square pixels");
    }

    fn two_layer_app() -> App {
        let mut app = App::new();
        app.doc = Sprite::new(8, 8);
        app.doc.layers.push(Layer::new("Top"));
        for f in &mut app.doc.frames {
            f.cels.push(Arc::new(Image::new(8, 8)));
        }
        app
    }

    #[test]
    fn align_cel_lines_the_layer_up_with_the_layer_below() {
        let mut app = two_layer_app();
        app.doc.cel_mut(0, 0).set(0, 0, [9, 9, 9, 255]);
        app.doc.cel_mut(0, 1).set(2, 2, [1, 2, 3, 255]);
        app.layer = 1;
        app.run(Cmd::AlignCel(crate::align::Edge::Left));
        assert_eq!(app.doc.cel(0, 1).get(0, 2), [1, 2, 3, 255]);
        assert_eq!(app.doc.cel(0, 1).get(2, 2), CLEAR);
        app.run(Cmd::Undo);
        assert_eq!(app.doc.cel(0, 1).get(2, 2), [1, 2, 3, 255], "the move can be undone");
    }

    #[test]
    fn align_cel_refuses_a_move_that_would_crop_pixels() {
        let mut app = two_layer_app();
        app.doc.cel_mut(0, 0).set(0, 0, [9, 9, 9, 255]);
        app.doc.cel_mut(0, 1).set(0, 0, [1, 2, 3, 255]);
        app.doc.cel_mut(0, 1).set(7, 0, [1, 2, 3, 255]);
        app.layer = 1;
        app.run(Cmd::AlignCel(crate::align::Edge::CentreX));
        assert_eq!(app.doc.cel(0, 1).get(0, 0), [1, 2, 3, 255], "nothing moved");
        assert_eq!(app.doc.cel(0, 1).get(7, 0), [1, 2, 3, 255]);
    }

    #[test]
    fn the_slice_dialog_sets_the_slice_and_keeps_it_open_on_a_bad_value() {
        let mut app = App::new();
        app.doc.add_slice(IRect::new(0, 0, 4, 4));
        app.slice_sel = Some(0);
        app.run(Cmd::SliceProperties);
        assert!(matches!(app.modal, Some(ref m) if m.kind == ModalKind::SliceProperties(0)));
        let fields = |pivot: (&str, &str)| {
            vec![
                "hero".into(),
                "1".into(),
                "1".into(),
                "5".into(),
                "5".into(),
                pivot.0.into(),
                pivot.1.into(),
                "".into(),
                "".into(),
            ]
        };
        app.modal.as_mut().unwrap().fields = fields(("2", ""));
        app.modal_accept(0);
        assert!(app.modal.is_some(), "a pivot with no Y keeps the dialog open");
        assert_eq!(app.doc.slices[0].name, "Slice 1", "nothing changed");
        app.modal.as_mut().unwrap().fields = fields(("2", "3"));
        app.modal_accept(0);
        assert!(app.modal.is_none());
        let s = &app.doc.slices[0];
        assert_eq!((s.name.as_str(), s.rect, s.pivot, s.centre), ("hero", IRect::new(1, 1, 5, 5), Some((2, 3)), None));
        app.run(Cmd::Undo);
        assert_eq!(app.doc.slices[0].name, "Slice 1", "the change is one undo step");
    }

    #[test]
    fn slices_can_be_made_from_the_selection_and_deleted() {
        let mut app = App::new();
        app.selection = Some(IRect::new(2, 2, 4, 4));
        app.run(Cmd::SliceFromSelection);
        assert_eq!(app.doc.slices.len(), 1);
        assert_eq!(app.slice_selected(), Some(0));
        app.run(Cmd::SliceDelete);
        assert!(app.doc.slices.is_empty());
        assert_eq!(app.slice_selected(), None);
        app.run(Cmd::Undo);
        assert_eq!(app.doc.slices.len(), 1, "deleting a slice can be undone");
    }

    #[test]
    fn slice_files_import_and_the_atlas_exports_beside_each_other() {
        use crate::core::IRect;
        use crate::doc::Slice;
        let dir = std::env::temp_dir().join(format!("sprixel-slice-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        let bad = dir.join("bad.json");
        std::fs::write(&bad, r#"{"slices":[{"name":"a","x":0,"y":0,"w":0,"h":1}]}"#).unwrap();
        app.import_slices(&bad);
        assert!(app.doc.slices.is_empty(), "a wrong file adds nothing");
        assert!(app.status.starts_with("Could not import the slices"), "{}", app.status);
        let list = vec![Slice { name: "body".into(), rect: IRect::new(0, 0, 4, 4), pivot: Some((2, 4)), centre: None }];
        let good = dir.join("good.json");
        std::fs::write(&good, formats::slices_json(&list)).unwrap();
        app.import_slices(&good);
        assert_eq!(app.doc.slices, list);
        assert_eq!(app.slice_selected(), Some(0));
        app.export_atlas_to(&dir.join("atlas.png"));
        app.finish_background();
        assert!(dir.join("atlas.png").exists() && dir.join("atlas.json").exists());
        let mut empty = App::new();
        empty.export_atlas_to(&dir.join("none.png"));
        assert!(empty.status.starts_with("Make some slices first"), "{}", empty.status);
        assert!(empty.export_jobs.is_empty(), "nothing is written without slices");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tile_size_cuts_the_tilemap_again_and_one_undo_restores_it() {
        let mut app = App::new();
        app.doc.make_tilemap(0, 2, 2).unwrap();
        let picture = app.doc.cel(0, 0).clone();
        app.run(Cmd::TileSize);
        assert!(matches!(app.modal, Some(ref m) if m.kind == ModalKind::TileSize));
        app.modal.as_mut().unwrap().fields = vec!["4".into(), "4".into()];
        app.modal_accept(0);
        assert!(app.modal.is_none());
        assert_eq!(app.doc.tileset.as_ref().map(|t| (t.w, t.h)), Some((4, 4)));
        assert!(app.doc.cel(0, 0) == &picture, "the picture is kept");
        app.run(Cmd::Undo);
        assert_eq!(app.doc.tileset.as_ref().map(|t| (t.w, t.h)), Some((2, 2)));
    }

    #[test]
    fn tile_size_needs_a_tilemap_and_sensible_numbers() {
        let mut app = App::new();
        app.run(Cmd::TileSize);
        assert!(app.modal.is_none(), "without a tilemap there is nothing to size");
        app.doc.make_tilemap(0, 2, 2).unwrap();
        app.run(Cmd::TileSize);
        app.modal.as_mut().unwrap().fields = vec!["0".into(), "4".into()];
        app.modal_accept(0);
        assert!(app.modal.is_some(), "a zero size keeps the dialog open");
        assert_eq!(app.doc.tileset.as_ref().map(|t| (t.w, t.h)), Some((2, 2)));
    }

    #[test]
    fn dialog_text_can_be_selected_and_edited() {
        let mut app = App::new();
        app.modal = Some(Modal::new(ModalKind::LayerProperties(0), vec!["abcdef".into(), "100".into()]));
        let press = |app: &mut App, keys: Vec<Key>, chars: &str, shift: bool, ctrl: bool| {
            app.handle_keys(&Input { keys, chars: chars.chars().collect(), shift, ctrl, ..Input::default() });
        };
        let text = |app: &App| app.modal.as_ref().unwrap().fields[0].clone();
        let sel = |app: &App| app.modal.as_ref().unwrap().selection();
        // Home, then Shift+Right three times selects the first three characters.
        press(&mut app, vec![Key::Home], "", false, false);
        press(&mut app, vec![Key::Right, Key::Right, Key::Right], "", true, false);
        assert_eq!(sel(&app), (0, 3));
        // Backspace removes the selection, and typing puts a character where it was.
        press(&mut app, vec![Key::Backspace], "", false, false);
        assert_eq!(text(&app), "def");
        press(&mut app, vec![], "Z", false, false);
        assert_eq!(text(&app), "Zdef");
        assert_eq!(app.modal.as_ref().unwrap().caret_pos(), 1);
        // Ctrl+A selects everything; Delete clears it; typing then starts again.
        press(&mut app, vec![Key::A], "", false, true);
        assert_eq!(sel(&app), (0, 4));
        press(&mut app, vec![Key::Delete], "", false, false);
        assert_eq!(text(&app), "");
        press(&mut app, vec![], "hi", false, false);
        // Left moves the caret; Shift+Left selects the character before it, which typing replaces.
        press(&mut app, vec![Key::Left], "", false, false);
        press(&mut app, vec![Key::Left], "", true, false);
        assert_eq!(sel(&app), (0, 1));
        press(&mut app, vec![], "Q", false, false);
        assert_eq!(text(&app), "Qi");
        // Tab moves to the next field with all of it selected.
        press(&mut app, vec![Key::Tab], "", false, false);
        assert_eq!(app.modal.as_ref().unwrap().selection(), (0, 3));
        // A numeric field still refuses letters.
        app.modal = Some(Modal::new(ModalKind::GridSize, vec!["16".into()]));
        press(&mut app, vec![], "x", false, false);
        assert_eq!(app.modal.as_ref().unwrap().fields[0], "16");
    }

    #[test]
    fn the_repeat_cells_dialog_sets_and_clears_the_cell() {
        let mut app = App::new();
        app.run(Cmd::RepeatCells);
        app.modal.as_mut().unwrap().fields = vec!["16".into(), "16".into()];
        app.modal_accept(0);
        assert_eq!(app.repeat_cell, Some((16, 16)));
        app.run(Cmd::RepeatCells);
        app.modal.as_mut().unwrap().fields = vec!["0".into(), "0".into()];
        app.modal_accept(0);
        assert_eq!(app.repeat_cell, None, "0 turns it off");
    }

    #[test]
    fn the_tile_grid_toggles_on_its_own() {
        let mut app = App::new();
        assert!(app.show_tile_grid);
        app.run(Cmd::ToggleTileGrid);
        assert!(!app.show_tile_grid);
        assert!(app.show_grid, "the pixel grid is unchanged");
        app.run(Cmd::ToggleGrid);
        assert!(!app.show_tile_grid, "the pixel grid does not turn the tile grid back on");
    }

    #[test]
    fn export_sheet_opens_the_options_and_the_preview_follows_them() {
        let mut app = App::new();
        app.run(Cmd::ExportSheet);
        assert!(matches!(app.modal, Some(ref m) if m.kind == ModalKind::SheetExport));
        let plain = app.sheet_preview().map(|s| s.image.w);
        assert_eq!(plain, Some(app.doc.w));
        app.sheet.padding = 3;
        let padded = app.sheet_preview().map(|s| s.image.w);
        assert_eq!(padded, Some(app.doc.w + 6), "the preview is rebuilt when the options change");
    }

    #[test]
    fn grid_size_dialog_accepts_only_sensible_spacing() {
        let mut app = App::new();
        app.run(Cmd::GridSize);
        app.modal.as_mut().unwrap().fields = vec!["16".into()];
        app.modal_accept(0);
        assert_eq!(app.grid_size, 16);
        assert!(app.settings_dirty);

        app.run(Cmd::GridSize);
        app.modal.as_mut().unwrap().fields = vec!["1".into()];
        app.modal_accept(0);
        assert_eq!(app.grid_size, 16, "values under 2 are refused");
    }

    #[test]
    fn existing_guides_can_be_grabbed_and_moved_with_undo() {
        let mut app = App::new();
        app.doc = Sprite::new(8, 8);
        app.guide_press(true, (0, 3));
        app.guide_release();
        assert_eq!(app.doc.guides, vec![Guide::Horizontal(3)]);
        let undo_before = app.undo_steps();
        // A click near the guide grabs it; releasing without moving records nothing.
        app.guide_press(true, (0, 4));
        app.guide_release();
        assert_eq!(app.undo_steps(), undo_before);
        assert_eq!(app.doc.guides.len(), 1);
        app.guide_press(true, (0, 4));
        app.guide_move((0, 6));
        app.guide_release();
        assert_eq!(app.doc.guides, vec![Guide::Horizontal(6)]);
        app.run(Cmd::Undo);
        assert_eq!(app.doc.guides, vec![Guide::Horizontal(3)]);
    }

    #[test]
    fn grid_snapping_rounds_guides_and_moves_to_grid_lines() {
        let mut app = App::new();
        app.grid_size = 8;
        assert_eq!(app.snap_coord(13), 13, "snapping is off by default");
        app.snap_to_grid = true;
        assert_eq!(app.snap_coord(13), 16);
        assert_eq!(app.snap_coord(11), 8);
        assert_eq!(app.snap_coord(-3), 0);
        app.run(Cmd::ToggleSnapGrid);
        assert!(!app.snap_to_grid);
        app.snap_to_grid = true;
        app.guide_press(true, (5, 13));
        assert!(matches!(app.doc.guides.last(), Some(Guide::Horizontal(16))));
        app.guide_move((6, 21));
        assert!(matches!(app.doc.guides.last(), Some(Guide::Horizontal(24))));
        app.guide_release();
    }

    #[test]
    fn split_view_keeps_each_pane_its_own_zoom_and_pan() {
        let mut app = App::new();
        app.zoom = 4.0;
        app.run(Cmd::ToggleSplitView);
        assert!(app.split_view);
        assert_eq!(app.other_view.0, 4.0, "the second pane starts as the first");
        app.zoom = 8.0;
        app.pan = (3.0, 0.0);
        app.switch_pane();
        assert_eq!(app.active_pane, 1);
        assert_eq!(app.zoom, 4.0, "switching brings back the other pane's zoom");
        app.switch_pane();
        assert_eq!(app.zoom, 8.0);
        assert_eq!(app.pan, (3.0, 0.0));
        app.run(Cmd::ToggleSplitView);
        assert!(!app.split_view);
        assert_eq!(app.active_pane, 0);
        assert_eq!(app.zoom, 8.0, "the active pane's view stays when split is turned off");
    }

    #[test]
    fn ctrl_click_picks_layers_and_delete_takes_them_all() {
        let mut app = App::new();
        app.run(Cmd::LayerNew);
        app.run(Cmd::LayerNew);
        assert_eq!(app.doc.layers.len(), 3);
        app.run(Cmd::LayerSelect(0));
        app.run(Cmd::LayerPick(2));
        assert_eq!(app.selected_layers(), vec![0, 2]);
        app.run(Cmd::LayerPick(0));
        assert_eq!(app.selected_layers(), vec![2], "a pick that isn't the current layer comes off again");
        app.run(Cmd::LayerPick(1));
        assert_eq!(app.selected_layers(), vec![1, 2]);
        app.run(Cmd::FrameNew);
        assert_eq!(app.selected_layers(), vec![1], "a frame command drops the layer picks");
        app.run(Cmd::LayerPick(2));
        assert_eq!(app.selected_layers(), vec![1, 2]);
        app.run(Cmd::LayerDelete);
        assert_eq!(app.doc.layers.len(), 1, "deleting removes every selected layer");
        assert_eq!((app.layer, app.selected_layers()), (0, vec![0]));
    }

    #[test]
    fn ctrl_click_picks_frames_and_delete_takes_them_all() {
        let mut app = App::new();
        for _ in 1..4 {
            app.run(Cmd::FrameNew);
        }
        app.run(Cmd::FrameSelect(0));
        app.run(Cmd::FramePick(2));
        assert_eq!(app.selected_frames(), vec![0, 2], "the range and the picked frame are both selected");
        app.run(Cmd::FramePick(0));
        assert_eq!(app.selected_frames(), vec![2], "a pick that isn't the current frame comes off again");
        app.run(Cmd::FramePick(1));
        app.run(Cmd::FramePick(3));
        assert_eq!(app.selected_frames(), vec![1, 2, 3]);
        app.run(Cmd::LayerSelect(0));
        assert_eq!(app.selected_frames(), vec![1, 2, 3], "changing layer keeps the picked frames");
        app.run(Cmd::FrameDelete);
        assert_eq!(app.doc.frames.len(), 1, "deleting removes every selected frame");
        assert_eq!(app.frame, 0);
        assert!(app.frame_picks.is_empty());
    }

    #[test]
    fn a_new_frame_joins_linked_and_copied_layers() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameSelect(0));
        app.run(Cmd::LayerModeSet(0, FrameMode::Linked));
        app.doc.insert_layer(1, Layer::new("Copy"), None);
        app.doc.layers[1].mode = FrameMode::Copied;
        app.doc.cel_mut(0, 0).set(1, 1, [4, 5, 6, 255]);
        app.doc.cel_mut(0, 1).set(1, 1, [7, 8, 9, 255]);
        app.run(Cmd::FrameNew);
        assert_eq!(app.frame, 1);
        assert_eq!(app.doc.link_of(1, 0), app.doc.link_of(0, 0), "the new frame is linked to the current one");
        assert!(app.doc.link_of(1, 0).is_some());
        assert_eq!(app.doc.frames[1].cels[1].get(1, 1), [7, 8, 9, 255], "a copied layer gets a copy");
        assert_eq!(app.doc.frames[1].cels[0].get(1, 1), [4, 5, 6, 255]);
        // A paint on the first frame now reaches the new one.
        app.run(Cmd::FrameSelect(0));
        app.doc.cel_mut(0, 0).set(2, 2, [1, 1, 1, 255]);
        app.end_frame();
        app.run(Cmd::FrameSelect(1));
        assert_eq!(app.doc.frames[1].cels[0].get(2, 2), [1, 1, 1, 255]);
    }

    #[test]
    fn choosing_linked_links_the_selected_frames_at_once() {
        let mut app = App::new();
        for _ in 0..2 {
            app.run(Cmd::FrameNew);
        }
        app.run(Cmd::FrameSelect(0));
        app.run(Cmd::FrameExtend(1));
        app.run(Cmd::LayerModeSet(0, FrameMode::Linked));
        assert_eq!(app.doc.link_of(1, 0), app.doc.link_of(0, 0), "frames 1 and 2 are linked by the mode alone");
        assert!(app.doc.link_of(0, 0).is_some());
        app.undo();
        assert_eq!(app.doc.layers[0].mode, FrameMode::Independent);
        assert_eq!(app.doc.link_of(1, 0), None);
    }

    #[test]
    fn a_paint_on_a_linked_frame_reaches_the_others_at_the_end_of_the_frame() {
        let mut app = App::new();
        for _ in 0..2 {
            app.run(Cmd::FrameNew);
        }
        app.run(Cmd::FrameSelect(0));
        app.run(Cmd::FrameExtend(2));
        app.doc.layers[0].mode = FrameMode::Linked;
        app.run(Cmd::ContinueFrames);
        // Paint on frame 1 during the frame's drawing, then end the frame, as the main loop does.
        app.run(Cmd::FrameSelect(1));
        app.doc.cel_mut(1, 0).set(2, 2, [5, 6, 7, 255]);
        app.end_frame();
        // Moving to frame 3 must show the paint, not a stale copy from before it.
        app.run(Cmd::FrameSelect(2));
        assert_eq!(app.doc.frames[2].cels[0].get(2, 2), [5, 6, 7, 255]);
        assert_eq!(app.doc.frames[0].cels[0].get(2, 2), [5, 6, 7, 255]);
    }

    #[test]
    fn shift_click_selects_a_range_that_continue_frames_uses() {
        let mut app = App::new();
        for _ in 0..4 {
            app.run(Cmd::FrameNew);
        }
        // Frames 0..5. Select frame 1, then shift-click frame 3, and continue them linked.
        app.run(Cmd::FrameSelect(1));
        app.run(Cmd::FrameExtend(3));
        assert_eq!(app.frame_range(), 1..4);
        app.run(Cmd::FrameSelect(1));
        app.run(Cmd::FrameExtend(3));
        app.doc.layers[0].mode = FrameMode::Linked;
        app.doc.cel_mut(1, 0).set(0, 0, [7, 7, 7, 255]);
        app.run(Cmd::ContinueFrames);
        assert_eq!(app.doc.frames[3].cels[0].get(0, 0), [7, 7, 7, 255]);
        assert_eq!(app.doc.frames[4].cels[0].get(0, 0)[3], 0, "outside the range is untouched");
        app.undo();
        assert_eq!(app.doc.frames[3].cels[0].get(0, 0)[3], 0, "continuing can be undone");
        // A plain selection starts again from the frame clicked, whichever way the range ran.
        app.run(Cmd::FrameExtend(0));
        assert_eq!(app.frame_range(), 0..2);
        app.run(Cmd::FramePrev);
        assert_eq!(app.frame_range(), app.frame..app.frame + 1);
    }

    #[test]
    fn the_onion_opacity_moves_in_steps_and_stays_in_range() {
        let mut app = App::new();
        app.onion_opacity = 50;
        app.run(Cmd::AdjustOnionOpacity(1));
        assert_eq!(app.onion_opacity, 55);
        app.onion_opacity = 52;
        app.run(Cmd::AdjustOnionOpacity(1));
        assert_eq!(app.onion_opacity, 55);
        app.onion_opacity = 52;
        app.run(Cmd::AdjustOnionOpacity(-1));
        assert_eq!(app.onion_opacity, 45);
        app.onion_opacity = 98;
        app.run(Cmd::AdjustOnionOpacity(1));
        assert_eq!(app.onion_opacity, 100);
        app.onion_opacity = 2;
        app.run(Cmd::AdjustOnionOpacity(-1));
        assert_eq!(app.onion_opacity, 0);
    }

    #[test]
    fn the_onion_skin_mode_and_front_are_set_from_commands() {
        use crate::animation::OnionMode;
        let mut app = App::new();
        assert_eq!((app.onion_mode, app.onion_in_front), (OnionMode::Normal, false));
        app.run(Cmd::CycleOnionMode);
        assert_eq!(app.onion_mode, OnionMode::RedBlue);
        app.run(Cmd::ToggleOnionInFront);
        assert!(app.onion_in_front);
        assert!(app.settings_dirty, "the choice is saved with the settings");
    }

    #[test]
    fn the_onion_skin_can_show_only_the_current_layer() {
        let mut app = App::new();
        assert!(!app.onion_current_only);
        app.run(Cmd::ToggleOnionCurrentOnly);
        assert!(app.onion_current_only);
        app.run(Cmd::ToggleOnionCurrentOnly);
        assert!(!app.onion_current_only);
    }

    #[test]
    fn the_onion_skin_resets_to_its_first_values() {
        let mut app = App::new();
        app.onion_before = 3;
        app.onion_after = 0;
        app.onion_opacity = 20;
        app.run(Cmd::OnionReset);
        assert_eq!((app.onion_before, app.onion_after, app.onion_opacity), (1, 1, 50));
    }

    #[test]
    fn a_layer_can_be_left_out_of_the_onion_skin_and_undone() {
        let mut app = App::new();
        app.run(Cmd::LayerOnionToggle(0));
        assert!(!app.doc.layers[0].onion);
        app.undo();
        assert!(app.doc.layers[0].onion);
    }

    #[test]
    fn a_locked_layer_refuses_painting_until_unlocked() {
        let mut app = App::new();
        app.run(Cmd::LayerLockToggle(0));
        assert!(app.doc.layers[0].locked);
        assert!(app.layer_blocked(), "a locked layer can't be painted on");
        app.undo();
        assert!(!app.layer_blocked());
    }

    #[test]
    fn hiding_a_layer_in_a_frame_is_undoable() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameFirst);
        app.run(Cmd::FrameLayerToggle(0, 0));
        assert!(!app.doc.layer_shown(0, 0));
        assert!(app.doc.layer_shown(1, 0), "the other frame still shows it");
        app.undo();
        assert!(app.doc.layer_shown(0, 0));
    }

    #[test]
    fn frame_commands_stay_within_their_animation() {
        let mut app = App::new();
        app.run(Cmd::FrameNew); // frames 0, 1 in animation 0
                                // Animation 1 is frames 0 and 1; a second animation starts at frame 2.
        app.doc.add_animation(100);
        app.frame = 2;
        assert_eq!((app.frame, app.doc.animations.len()), (2, 2));
        app.run(Cmd::FrameNext);
        assert_eq!(app.frame, 2, "next wraps to the start of this animation, not frame 0");
        app.run(Cmd::FramePrev);
        assert_eq!(app.frame, 2, "previous from the first frame wraps to this animation's last frame");
        app.run(Cmd::FrameNew);
        assert_eq!((app.frame, app.doc.anim_range(1)), (3, 2..4));
        app.frame = 0;
        app.frame_anchor = 0;
        assert_eq!(app.frame, 0);
        app.run(Cmd::FrameLast);
        assert_eq!(app.frame, 1);
        // Deleting the last frame of an animation selects the new last frame of that animation.
        app.run(Cmd::FrameDelete);
        assert_eq!((app.frame, app.doc.frames.len()), (0, 3));
        app.frame = app.doc.anim_range(1).start;
        app.frame_anchor = app.frame;
        assert_eq!(app.frame, 1);
        app.run(Cmd::FrameDelete);
        assert_eq!((app.frame, app.doc.anim_range(1)), (1, 1..2));
        app.run(Cmd::FrameDelete);
        assert_eq!(app.doc.animations.len(), 1, "an empty animation is removed");
        assert_eq!(app.frame, 0);
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameMove(0, 1));
        assert_eq!(app.frame, 1, "moves within an animation still work");
        app.doc.add_animation(100);
        app.frame = 2;
        app.run(Cmd::FrameMove(0, 2));
        assert_eq!(app.frame, 2, "a frame can't be moved into another animation");
    }

    #[test]
    fn clear_canvas_empties_every_layer_of_the_frame_and_undoes() {
        let mut app = App::new();
        app.doc = Sprite::new(4, 4);
        app.doc.insert_layer(
            1,
            Layer {
                name: "Top".into(),
                visible: true,
                opacity: 255,
                locked: false,
                mode: FrameMode::Independent,
                onion: true,
                depth: 0,
                folder: false,
                collapsed: false,
                blend: crate::core::BlendMode::Normal,
                reference: false,
                background: false,
                tilemap: false,
                effects: Vec::new(),
            },
            None,
        );
        app.doc.cel_mut(0, 0).set(1, 1, [9, 9, 9, 255]);
        app.doc.cel_mut(0, 1).set(2, 2, [8, 8, 8, 255]);
        app.run(Cmd::ClearCanvas);
        assert_eq!(app.doc.cel(0, 0).get(1, 1)[3], 0);
        assert_eq!(app.doc.cel(0, 1).get(2, 2)[3], 0);
        app.run(Cmd::Undo);
        assert_eq!(app.doc.cel(0, 0).get(1, 1), [9, 9, 9, 255]);
        assert_eq!(app.doc.cel(0, 1).get(2, 2), [8, 8, 8, 255]);
    }

    #[test]
    fn new_replaces_a_blank_tab_and_adds_one_otherwise() {
        let mut app = App::new();
        accept_new(&mut app);
        assert_eq!(app.tab_titles().len(), 1, "an untouched blank document is replaced");
        edit(&mut app, 1);
        accept_new(&mut app);
        assert_eq!((app.tab_titles().len(), app.active_tab), (2, 1));
    }

    #[test]
    fn tabs_keep_their_own_document_and_history() {
        let mut app = App::new();
        edit(&mut app, 1);
        accept_new(&mut app);
        edit(&mut app, 2);
        app.run(Cmd::SwitchTab(0));
        assert_eq!(app.cel().get(1, 0), [255, 0, 0, 255]);
        assert_eq!(app.cel().get(2, 0), CLEAR);
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(1, 0), CLEAR);
        app.run(Cmd::NextTab);
        assert_eq!(app.cel().get(2, 0), [255, 0, 0, 255], "undo in one tab leaves the other alone");
    }

    #[test]
    fn the_start_page_hides_once_a_sprite_is_open_and_returns_when_the_last_tab_closes() {
        let mut app = App::new();
        assert!(app.start_page, "a fresh window shows the start page");
        app.reset_document(Sprite::new(8, 8), None, "Test".into());
        assert!(!app.start_page);
        app.close_tab();
        assert!(app.start_page, "closing the last tab shows the start page again");
    }

    #[test]
    fn new_sprites_start_with_the_default_palette_and_projects_bring_their_own() {
        let dir = std::env::temp_dir().join(format!("sprixel-palette-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("p.sprixel");
        let saved = vec![[9, 8, 7, 255], [1, 1, 1, 255]];
        crate::formats::save_project(&path, &Sprite::new(4, 4), &saved).unwrap();

        let mut app = App::new();
        app.palette = vec![[1, 2, 3, 255]];
        accept_new(&mut app);
        assert_eq!(app.palette, DEFAULT_PALETTE.to_vec(), "a new sprite resets to the default palette");

        app.palette = vec![[1, 2, 3, 255]];
        app.open_path(&path);
        assert_eq!(app.palette, saved, "opening a project uses the palette saved in it");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn imported_pngs_get_only_the_colours_they_use() {
        let dir = std::env::temp_dir().join(format!("sprixel-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pic.png");
        let img = Image::from_pixels(3, 1, vec![[200, 10, 10, 255], [0, 0, 0, 0], [200, 10, 10, 255]]);
        crate::formats::save_png(&path, &img).unwrap();
        let mut app = App::new();
        app.open_path(&path);
        assert_eq!(app.palette, vec![[200, 10, 10, 255]], "only the colours in the layers, none repeated");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_default_palette_is_used_by_new_sprites_and_reset() {
        let mut app = App::new();
        app.palette = vec![[9, 9, 9, 255], [8, 8, 8, 255]];
        app.run(Cmd::SetDefaultPalette);
        assert!(app.settings_dirty, "the default is saved with the settings");
        assert!(!app.dirty, "setting the default is not an edit to the sprite");

        app.palette = vec![[1, 2, 3, 255]];
        app.run(Cmd::PaletteReset);
        assert_eq!(app.palette, vec![[9, 9, 9, 255], [8, 8, 8, 255]], "reset uses the default");

        accept_new(&mut app);
        assert_eq!(app.palette, vec![[9, 9, 9, 255], [8, 8, 8, 255]], "a new sprite uses the default");

        app.run(Cmd::ResetDefaultPalette);
        app.run(Cmd::PaletteReset);
        assert_eq!(app.palette, DEFAULT_PALETTE.to_vec(), "the built-in palette is back");
    }

    #[test]
    fn palette_presets_replace_the_palette() {
        let mut app = App::new();
        app.palette_presets = vec![
            PalettePreset { name: "One".into(), colours: vec![[1, 2, 3, 255]], path: None },
            PalettePreset { name: "Two".into(), colours: vec![[9, 9, 9, 255], [8, 8, 8, 255]], path: None },
        ];
        app.run(Cmd::PalettePreset(1));
        assert_eq!(app.palette, vec![[9, 9, 9, 255], [8, 8, 8, 255]]);
        assert_eq!(app.palette_sel, 0);
        assert!(app.dirty);
        app.run(Cmd::PalettePreset(999));
        assert_eq!(app.palette, vec![[9, 9, 9, 255], [8, 8, 8, 255]], "an unknown preset changes nothing");
    }

    #[test]
    fn opening_an_open_file_switches_to_it() {
        let dir = std::env::temp_dir().join(format!("sprixel-tabs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.sprixel");
        crate::formats::save_project(&path, &Sprite::new(4, 4), &[]).unwrap();
        let mut app = App::new();
        app.open_path(&path);
        assert_eq!(app.tab_titles().len(), 1, "the file replaced the blank tab");
        accept_new(&mut app);
        assert_eq!((app.tab_titles().len(), app.active_tab), (2, 1));
        app.open_path(&path);
        assert_eq!((app.tab_titles().len(), app.active_tab), (2, 0), "no second copy; its tab is shown");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn close_asks_first_and_reopen_restores_history() {
        let mut app = App::new();
        edit(&mut app, 1);
        accept_new(&mut app);
        edit(&mut app, 3);
        app.run(Cmd::CloseTab);
        assert!(matches!(app.modal, Some(ref m) if m.kind == ModalKind::Confirm(Pending::CloseTab)));
        app.modal_accept(1); // Don't Save
        assert_eq!(app.tab_titles().len(), 1);
        app.run(Cmd::ReopenClosed);
        assert_eq!(app.tab_titles().len(), 2);
        assert_eq!(app.cel().get(3, 0), [255, 0, 0, 255]);
        assert!(app.dirty, "a reopened tab still has its unsaved changes");
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(3, 0), CLEAR);
    }

    #[test]
    fn saving_before_closing_waits_for_the_file_dialog() {
        let dir = std::env::temp_dir().join(format!("sprixel-dialog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        edit(&mut app, 1);
        accept_new(&mut app);
        edit(&mut app, 3);
        assert_eq!(app.tab_titles().len(), 2);

        // Cancelling the Save As dialog leaves the tab open and unsaved.
        app.file_dialog = Some((DialogFor::Save { then: Some(Pending::CloseTab) }, platform::FileDialog::closed(None)));
        app.poll_file_dialog();
        assert!(app.file_dialog.is_none());
        assert_eq!(app.tab_titles().len(), 2);
        assert!(app.dirty);

        // Choosing a file saves the sprite there, then closes the tab.
        let chosen = dir.join("saved");
        app.file_dialog =
            Some((DialogFor::Save { then: Some(Pending::CloseTab) }, platform::FileDialog::closed(Some(chosen))));
        app.poll_file_dialog();
        assert!(dir.join("saved.sprixel").exists(), "the extension is added");
        assert_eq!(app.tab_titles().len(), 1, "the tab closes once it is saved");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_second_file_dialog_waits_for_the_first() {
        let mut app = App::new();
        app.file_dialog = Some((DialogFor::Open, platform::FileDialog::closed(None)));
        app.run(Cmd::ExportPng);
        assert_eq!(app.status, "A file dialog is already open");
        assert!(matches!(app.file_dialog, Some((DialogFor::Open, _))));
    }

    #[test]
    fn an_image_sequence_adds_a_frame_per_file_in_name_order() {
        let dir = std::env::temp_dir().join(format!("sprixel-sequence-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut blue = Image::new(4, 4);
        blue.map_pixels(|_| [0, 0, 255, 255]);
        let mut red = Image::new(4, 4);
        red.map_pixels(|_| [255, 0, 0, 255]);
        // Given out of order: the file names decide the order.
        let (b, a) = (dir.join("b.bmp"), dir.join("a.bmp"));
        formats::save_image(&b, &red).unwrap();
        formats::save_image(&a, &blue).unwrap();
        let mut app = App::new();
        app.doc = Sprite::from_image(Image::new(4, 4));
        app.frame = 0;
        app.layer = 0;
        app.import_sequence(&[b, a]);
        assert_eq!(app.doc.frames.len(), 3);
        assert_eq!(app.frame, 1, "the first imported frame is selected");
        assert_eq!(app.doc.cel(1, 0).pixel(0), [0, 0, 255, 255]);
        assert_eq!(app.doc.cel(2, 0).pixel(0), [255, 0, 0, 255]);
        assert!(app.can_undo(), "one undo step covers the whole import");
    }

    #[test]
    fn each_selected_layer_is_exported_as_its_own_image() {
        let dir = std::env::temp_dir().join(format!("sprixel-layers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        app.doc = Sprite::from_image(Image::new(2, 2));
        app.doc.layers.push(Layer::new("Ink & Shade"));
        app.doc.frames[0].cels.push(Arc::new(Image::new(2, 2)));
        app.doc.cel_mut(0, 1).set_pixel(0, [0, 255, 0, 255]);
        app.layer = 0;
        app.layer_picks = [1].into_iter().collect();
        app.export_layers_to(&dir.join("sheet.bmp"));
        app.finish_background();
        assert!(dir.join("sheet-01-Layer 1.bmp").exists(), "{}", app.status);
        let back = formats::load_image(&dir.join("sheet-02-Ink _ Shade.bmp")).unwrap();
        assert_eq!(back.pixel(0), [0, 255, 0, 255]);
    }

    #[test]
    fn a_sequence_picture_bigger_than_the_sprite_is_shrunk_and_a_smaller_one_centred() {
        let big = Image::new(8, 8);
        let cel = fit_to_sprite(&big, 4, 4);
        assert_eq!((cel.w, cel.h), (4, 4));
        let mut small = Image::new(2, 2);
        small.map_pixels(|_| [9, 9, 9, 255]);
        let cel = fit_to_sprite(&small, 6, 6);
        assert_eq!(cel.pixel(2 * 6 + 2), [9, 9, 9, 255], "centred");
        assert_eq!(cel.pixel(0), CLEAR, "the rest is clear");
    }

    #[test]
    fn a_sequence_import_refuses_a_bad_file_and_changes_nothing() {
        let dir = std::env::temp_dir().join(format!("sprixel-sequence-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("broken.pcx");
        std::fs::write(&bad, b"not an image").unwrap();
        let mut app = App::new();
        app.doc = Sprite::from_image(Image::new(4, 4));
        app.import_sequence(&[bad]);
        assert_eq!(app.doc.frames.len(), 1);
        assert!(app.status.starts_with("Could not import"), "{}", app.status);
    }

    #[test]
    fn the_sheet_options_stay_open_until_the_sheet_is_written() {
        let dir = std::env::temp_dir().join(format!("sprixel-sheet-dialog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        app.run(Cmd::ExportSheet);
        assert!(matches!(app.modal, Some(ref m) if m.kind == ModalKind::SheetExport));
        app.file_dialog = Some((DialogFor::ExportSheet, platform::FileDialog::closed(None)));
        app.poll_file_dialog();
        assert!(app.modal.is_some(), "cancelling keeps the options open");
        app.file_dialog = Some((DialogFor::ExportSheet, platform::FileDialog::closed(Some(dir.join("sheet")))));
        app.poll_file_dialog();
        app.finish_background();
        assert!(dir.join("sheet.png").exists());
        assert!(app.modal.is_none(), "the options close once the sheet is written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn window_commands_become_requests() {
        let mut app = App::new();
        app.run(Cmd::ToggleFullscreen);
        app.run(Cmd::ToggleMaximize);
        assert!(app.custom_title_bar);
        app.run(Cmd::ToggleTitleBar);
        assert!(!app.custom_title_bar);
        assert_eq!(
            app.window_requests,
            [WindowRequest::ToggleFullscreen, WindowRequest::ToggleMaximize, WindowRequest::SetDecorations(true)]
        );
    }

    #[test]
    fn closing_the_last_tab_leaves_a_blank_one() {
        let mut app = App::new();
        app.run(Cmd::CloseTab);
        assert_eq!(app.tab_titles().len(), 1);
        assert!(!app.has_closed_tabs(), "blank documents aren't kept for reopening");
    }

    #[test]
    fn quit_asks_about_each_unsaved_tab() {
        let mut app = App::new();
        edit(&mut app, 1);
        accept_new(&mut app);
        edit(&mut app, 2);
        app.run(Cmd::DuplicateSprite);
        app.dirty = false;
        app.run(Cmd::Quit);
        let prompts = (0..3)
            .take_while(|_| {
                let asking = app.modal.is_some();
                if asking {
                    app.modal_accept(1);
                }
                asking
            })
            .count();
        assert_eq!(prompts, 2);
        assert!(app.quit);
    }

    #[test]
    fn a_command_with_no_built_in_shortcut_can_be_given_one() {
        use crate::platform::{Chord, Key};
        let mut app = App::new();
        assert_eq!(app.shortcut_of("about"), None, "About has no shortcut by default");
        assert_eq!(app.rebound_command(Chord::new(Key::Y, true, true, true)), None);
        app.set_shortcut("about", Chord::new(Key::Y, true, true, true)).unwrap();
        assert_eq!(app.rebound_command(Chord::new(Key::Y, true, true, true)), Some(Some(Cmd::About)));
        assert_eq!(app.shortcut_for_cmd(Cmd::About), Some(Chord::new(Key::Y, true, true, true)));
        // Clearing the change puts the command back with no shortcut.
        app.shortcut_overrides.retain(|(id, _)| id != "about");
        assert_eq!(app.shortcut_of("about"), None);
    }

    #[test]
    fn closed_tabs_share_a_memory_budget_and_the_oldest_go_first() {
        let mut app = App::new();
        for _ in 0..3 {
            // A painted tab, since a blank one takes no pixel memory.
            app.doc = Sprite::new(16, 16);
            app.doc.cel_mut(0, 0).set(0, 0, [1, 2, 3, 255]);
            let closed = app.stash();
            app.closed.push(closed);
        }
        let one = app.closed[0].bytes();
        assert!(one >= 16 * 16 * 4, "a closed tab counts its pixels");
        app.trim_closed(one * 2);
        assert_eq!(app.closed.len(), 2, "the oldest closed tab is dropped first");
        app.trim_closed(0);
        assert!(app.closed.is_empty());
    }

    #[test]
    fn palette_slice_and_layer_exports_run_in_the_background() {
        let dir = std::env::temp_dir().join(format!("sprixel-bg-misc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();

        let palette = dir.join("colours.gpl");
        app.dialog_done(DialogFor::ExportPalette, palette.clone());
        assert_eq!(app.status, "Exporting…");
        app.finish_background();
        assert_eq!(app.status, format!("Exported palette {}", palette.display()));
        assert!(palette.exists());

        let slices = dir.join("slices.json");
        app.dialog_done(DialogFor::ExportSlices, slices.clone());
        app.finish_background();
        assert_eq!(app.status, format!("Exported the slices to {}", slices.display()));
        assert!(slices.exists());

        app.export_layers_to(&dir.join("layers.png"));
        app.finish_background();
        assert!(app.status.starts_with("Exported 1 layer as images beside "), "got {:?}", app.status);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_gif_export_runs_in_the_background_and_reports_its_file() {
        let dir = std::env::temp_dir().join(format!("sprixel-bg-gif-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        let target = dir.join("anim.gif");
        app.dialog_done(DialogFor::ExportGif(1), target.clone());
        assert_eq!(app.status, "Exporting…");
        app.finish_background();
        assert_eq!(app.status, format!("Exported GIF {}", target.display()));
        assert!(target.exists());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_background_export_writes_the_image_and_reports_when_it_finishes() {
        let dir = std::env::temp_dir().join(format!("sprixel-bg-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        let target = dir.join("out.png");
        let (p, img) = (target.clone(), Image::new(2, 2));
        app.export_in_background(format!("Exported {}", target.display()), move || formats::save_image(&p, &img));
        assert_eq!(app.status, "Exporting…");
        app.finish_background();
        assert!(app.export_jobs.is_empty());
        assert_eq!(app.status, format!("Exported {}", target.display()));
        assert!(target.exists());

        // A failed export reports the error, and does not stop the app.
        let missing = dir.join("missing").join("out.png");
        let (p, img) = (missing.clone(), Image::new(2, 2));
        app.export_in_background("Exported".into(), move || formats::save_image(&p, &img));
        app.finish_background();
        assert!(app.status.starts_with("Export failed: "), "got {:?}", app.status);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_sprite_sheet_export_writes_the_sheet_and_its_metadata_from_a_copy() {
        let dir = std::env::temp_dir().join(format!("sprixel-sheet-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        app.reset_document(Sprite::new(4, 3), None, "Art".into());
        app.doc.cel_mut(0, 0).set(1, 1, [9, 8, 7, 255]);
        app.sheet.json = true;
        // No preview has been built, so the sheet is built on the export's thread.
        app.export_sheet_to(&dir.join("sheet.png"));
        app.finish_background();
        let image = formats::load_image(&dir.join("sheet.png")).expect("the sheet is written");
        assert!(image.w > 0 && image.h > 0);
        assert!(dir.join("sheet.json").exists(), "the metadata is written when the options ask for it");
        // With the preview built, the export uses its sheet, and writes the same picture.
        app.sheet_preview();
        app.export_sheet_to(&dir.join("cached.png"));
        app.finish_background();
        assert_eq!(std::fs::read(dir.join("sheet.png")).unwrap(), std::fs::read(dir.join("cached.png")).unwrap());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn exports_composite_the_sprite_on_their_thread() {
        let dir = std::env::temp_dir().join(format!("sprixel-export-thread-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        app.reset_document(Sprite::new(4, 3), None, "Art".into());
        app.doc.layers[0].name = "Ink".into();
        app.doc.cel_mut(0, 0).set(1, 1, [200, 10, 20, 255]);
        let second = app.doc.new_frame_after(0);
        app.doc.cel_mut(second, 0).set(2, 2, [5, 6, 7, 255]);

        // The current frame, as one image.
        app.dialog_done(DialogFor::ExportPng, dir.join("frame.png"));
        app.finish_background();
        let frame = formats::load_image(&dir.join("frame.png")).expect("the frame is written");
        assert_eq!(frame.get(1, 1), [200, 10, 20, 255]);

        // Every frame, as numbered images.
        app.dialog_done(DialogFor::ExportSequence(false), dir.join("seq.png"));
        app.finish_background();
        let last = formats::load_image(&dir.join("seq-0002.png")).expect("the second frame is written");
        assert_eq!(last.get(2, 2), [5, 6, 7, 255]);

        // The layer's cel, named by its place and name.
        app.export_layers_to(&dir.join("art.png"));
        app.finish_background();
        let layer = formats::load_image(&dir.join("art-01-Ink.png")).expect("the layer is written");
        assert_eq!(layer.get(1, 1), [200, 10, 20, 255]);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_background_save_writes_the_file_and_is_recorded_when_it_finishes() {
        let dir = std::env::temp_dir().join(format!("sprixel-bg-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        app.doc.cel_mut(0, 0).set(0, 0, [9, 8, 7, 255]);
        app.dirty = true;

        let target = dir.join("bg.sprixel");
        app.save_in_background(target.clone());
        assert!(!app.dirty, "the marker clears as the save starts");
        assert!(app.save_job.is_some(), "the write runs on its own thread");
        app.poll_save(true);
        assert!(app.save_job.is_none());
        assert_eq!(app.status, format!("Saved {}", target.display()));
        assert_eq!(app.path.as_deref(), Some(target.as_path()));
        let (saved, _) = crate::formats::load_project(&target).unwrap();
        assert_eq!(saved.layers.len(), app.doc.layers.len());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn an_edit_made_during_a_background_save_keeps_the_unsaved_marker() {
        let dir = std::env::temp_dir().join(format!("sprixel-bg-edit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        app.save_in_background(dir.join("edit.sprixel"));
        app.dirty = true; // an edit while the write runs
        app.poll_save(true);
        assert!(app.dirty, "recording the save must not clear an edit made after it started");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_failed_background_save_brings_the_unsaved_marker_back() {
        let dir = std::env::temp_dir().join(format!("sprixel-bg-fail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        app.dirty = true;
        app.save_in_background(dir.join("missing").join("nope.sprixel"));
        app.poll_save(true);
        assert!(app.status.starts_with("Save failed: "), "got {:?}", app.status);
        assert!(app.dirty, "a failed save keeps the unsaved marker");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn saving_confirms_the_file_in_the_status_bar_and_a_failed_save_says_so() {
        let dir = std::env::temp_dir().join(format!("sprixel-save-status-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        app.doc.cel_mut(0, 0).set(0, 0, [1, 2, 3, 255]);
        app.dirty = true;

        let target = dir.join("confirm.sprixel");
        assert!(app.save_to(target.clone()));
        assert_eq!(app.status, format!("Saved {}", target.display()));
        assert!(!app.dirty, "a successful save clears the unsaved marker");
        assert_eq!(app.path.as_deref(), Some(target.as_path()));

        // A save into a folder that does not exist fails with a message and keeps the unsaved marker.
        app.dirty = true;
        assert!(!app.save_to(dir.join("missing").join("nope.sprixel")));
        assert!(app.status.starts_with("Save failed: "), "got {:?}", app.status);
        assert!(app.dirty, "a failed save keeps the unsaved marker");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn vsync_and_frame_rate_commands_are_saved_and_clamped() {
        let mut app = App::new();
        assert!(app.vsync && app.frame_rate == 60, "VSync on and 60 frames a second by default");
        app.run(Cmd::SetVsync(false));
        app.run(Cmd::SetFrameRate(120));
        assert!(!app.vsync);
        assert_eq!(app.frame_rate, 120);
        assert!(app.settings_dirty, "a change is written out with the other preferences");
        app.run(Cmd::SetFrameRate(2));
        assert_eq!(app.frame_rate, 15, "the same limits as a settings file");
    }
}
