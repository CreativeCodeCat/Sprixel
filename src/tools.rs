//! Tools: the tool list, what each tool does on the canvas, and the
//! rasterising they use (lines, rectangles, ellipses, fills).

use crate::app::App;
use crate::core::{IRect, Rgba, CLEAR};
use crate::doc::{rect_between, Image};
use crate::icons::Icon;
use crate::platform::Input;
use crate::selection::SelectKind;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    EllipseSelect,
    Lasso,
    PolygonLasso,
    MagicWand,
    Pencil,
    Brush,
    Eraser,
    Fill,
    Picker,
    Line,
    Rectangle,
    Ellipse,
    Freehand,
    Polygon,
    Spray,
    Airbrush,
    Gradient,
    Outline,
    FilledRectangle,
    FilledEllipse,
    Zoom,
    Blur,
    Jumble,
    Curve,
    Bezier,
    Text,
    Move,
    Hand,
    Smudge,
    Shading,
    ColourReplace,
    Dither,
    /// Places the chosen tile in the cells of a tilemap layer.
    Tile,
    /// Draws, selects, moves and resizes slices.
    Slice,
    /// A tool added by a plugin; which one is `App::plugin_tool`. It is chosen from File › Extensions › Plugin Commands, not the
    /// tool column.
    Plugin,
}

impl Tool {
    /// The tool column: one button per set. A set with more than one tool shows
    /// the tool last used from it, and a side menu lists the rest.
    pub const GROUPS: [&'static [Tool]; 13] = [
        &[Tool::Select, Tool::EllipseSelect, Tool::Lasso, Tool::PolygonLasso, Tool::MagicWand],
        &[Tool::Pencil, Tool::Brush, Tool::Spray, Tool::Airbrush, Tool::Tile],
        &[Tool::Eraser],
        &[Tool::Picker],
        &[Tool::Zoom, Tool::Hand],
        &[Tool::Move],
        &[Tool::Fill, Tool::Gradient, Tool::ColourReplace, Tool::Dither],
        &[Tool::Line, Tool::Curve, Tool::Bezier],
        &[Tool::Rectangle, Tool::FilledRectangle, Tool::Ellipse, Tool::FilledEllipse],
        &[Tool::Polygon, Tool::Freehand],
        &[Tool::Blur, Tool::Jumble, Tool::Smudge, Tool::Shading, Tool::Outline],
        &[Tool::Text],
        &[Tool::Slice],
    ];
    /// Records `current` as the tool last used from its set, so that set's button shows it.
    pub fn remember(shown: &mut [Tool], current: Tool) {
        for (i, set) in Tool::GROUPS.iter().enumerate() {
            if set.contains(&current) {
                if let Some(s) = shown.get_mut(i) {
                    *s = current;
                }
            }
        }
    }
    /// Every tool, in the order of `GROUPS`.
    pub const ALL: [Tool; 35] = [
        Tool::Select,
        Tool::EllipseSelect,
        Tool::Lasso,
        Tool::PolygonLasso,
        Tool::MagicWand,
        Tool::Pencil,
        Tool::Brush,
        Tool::Spray,
        Tool::Airbrush,
        Tool::Tile,
        Tool::Eraser,
        Tool::Picker,
        Tool::Zoom,
        Tool::Hand,
        Tool::Move,
        Tool::Fill,
        Tool::Gradient,
        Tool::ColourReplace,
        Tool::Dither,
        Tool::Line,
        Tool::Curve,
        Tool::Bezier,
        Tool::Rectangle,
        Tool::FilledRectangle,
        Tool::Ellipse,
        Tool::FilledEllipse,
        Tool::Polygon,
        Tool::Freehand,
        Tool::Blur,
        Tool::Jumble,
        Tool::Smudge,
        Tool::Shading,
        Tool::Outline,
        Tool::Text,
        Tool::Slice,
    ];
    /// Whether the tool paints with a colour, so the right button's setting (secondary colour, pick or erase)
    /// applies to it.
    pub fn paints(self) -> bool {
        matches!(
            self,
            Tool::Pencil
                | Tool::Brush
                | Tool::Fill
                | Tool::Line
                | Tool::Curve
                | Tool::Bezier
                | Tool::Rectangle
                | Tool::FilledRectangle
                | Tool::Ellipse
                | Tool::FilledEllipse
                | Tool::Polygon
                | Tool::Freehand
                | Tool::Spray
                | Tool::Airbrush
                | Tool::Dither
                | Tool::ColourReplace
                | Tool::Gradient
        )
    }

    /// The single-key shortcut that selects this tool.
    pub fn key(self) -> &'static str {
        match self {
            Tool::Select => "M",
            Tool::Pencil => "B",
            Tool::Brush => "",
            Tool::Dither => "",
            Tool::Tile => "",
            Tool::Slice => "",
            Tool::Plugin => "",
            Tool::Eraser => "E",
            Tool::Fill => "G",
            Tool::Picker => "I",
            Tool::Line => "L",
            Tool::Rectangle => "U",
            Tool::Ellipse => "O",
            Tool::Freehand => "F",
            Tool::Polygon => "P",
            Tool::Spray => "S",
            Tool::Airbrush => "A",
            Tool::Gradient => "D",
            Tool::Outline => "T",
            Tool::Zoom => "Z",
            Tool::Blur => "R",
            Tool::Jumble => "J",
            Tool::Curve => "C",
            Tool::Text => "Y",
            Tool::Bezier => "W",
            Tool::Smudge => "K",
            Tool::Shading => "Q",
            Tool::ColourReplace => "N",
            Tool::FilledRectangle | Tool::FilledEllipse => "",
            Tool::EllipseSelect | Tool::Lasso | Tool::PolygonLasso | Tool::MagicWand => "",
            Tool::Move => "V",
            Tool::Hand => "H",
        }
    }
    pub fn icon(self) -> Icon {
        match self {
            Tool::Select => Icon::Select,
            Tool::EllipseSelect => Icon::EllipseSelect,
            Tool::Lasso => Icon::Lasso,
            Tool::PolygonLasso => Icon::PolygonLasso,
            Tool::MagicWand => Icon::MagicWand,
            Tool::Pencil => Icon::Pencil,
            Tool::Brush => Icon::Brush,
            Tool::Dither => Icon::Dither,
            Tool::Tile => Icon::Tile,
            Tool::Slice => Icon::Slice,
            Tool::Plugin => Icon::Presets,
            Tool::Eraser => Icon::Eraser,
            Tool::Fill => Icon::Fill,
            Tool::Picker => Icon::Picker,
            Tool::Line => Icon::Line,
            Tool::Rectangle => Icon::Rectangle,
            Tool::Ellipse => Icon::Ellipse,
            Tool::Freehand => Icon::Freehand,
            Tool::Polygon => Icon::Polygon,
            Tool::Spray => Icon::Spray,
            Tool::Airbrush => Icon::Airbrush,
            Tool::Gradient => Icon::Gradient,
            Tool::Outline => Icon::Outline,
            Tool::Zoom => Icon::Zoom,
            Tool::Blur => Icon::Blur,
            Tool::Jumble => Icon::Jumble,
            Tool::Curve => Icon::Curve,
            Tool::Text => Icon::Text,
            Tool::FilledRectangle => Icon::FilledRectangle,
            Tool::FilledEllipse => Icon::FilledEllipse,
            Tool::Move => Icon::Move,
            Tool::Hand => Icon::Hand,
            Tool::Bezier => Icon::Bezier,
            Tool::Smudge => Icon::Smudge,
            Tool::Shading => Icon::Shading,
            Tool::ColourReplace => Icon::ColourReplace,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "Rectangular Marquee (M)",
            Tool::EllipseSelect => "Elliptical Marquee",
            Tool::Lasso => "Freehand Lasso",
            Tool::PolygonLasso => "Polygonal Lasso",
            Tool::MagicWand => "Magic Wand",
            Tool::Pencil => "Pencil (B)",
            Tool::Brush => "Brush",
            Tool::Dither => "Dither",
            Tool::Tile => "Tile",
            Tool::Slice => "Slice",
            Tool::Plugin => "Plugin tool",
            Tool::Eraser => "Eraser (E)",
            Tool::Fill => "Fill (G)",
            Tool::Picker => "Eyedropper (I)",
            Tool::Line => "Line (L)",
            Tool::Rectangle => "Rectangle (U)",
            Tool::Ellipse => "Ellipse (O)",
            Tool::Freehand => "Freehand (F)",
            Tool::Polygon => "Polygon (P)",
            Tool::Spray => "Spray (S)",
            Tool::Airbrush => "Airbrush (A)",
            Tool::Gradient => "Gradient (D)",
            Tool::Outline => "Outline (T)",
            Tool::Zoom => "Zoom (Z)",
            Tool::Blur => "Blur (R)",
            Tool::Jumble => "Jumble (J)",
            Tool::Curve => "Curve (C)",
            Tool::Text => "Text (Y)",
            Tool::FilledRectangle => "Filled Rectangle",
            Tool::FilledEllipse => "Filled Ellipse",
            Tool::Move => "Move (V)",
            Tool::Hand => "Hand (H)",
            Tool::Bezier => "Bezier (W)",
            Tool::Smudge => "Smudge (K)",
            Tool::Shading => "Shading (Q)",
            Tool::ColourReplace => "Colour replace (N)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ShapeKind {
    Line,
    Rect,
    Ellipse,
}

/// The state of a drag with the Slice tool.
pub enum SliceDrag {
    /// A new slice from `start` to the pointer at `end`.
    New { start: (i32, i32), end: (i32, i32) },
    /// The slice at `index`, moved by the pointer's distance from `last`.
    Move { index: usize, last: (i32, i32) },
    /// The slice at `index`, resized from its corner opposite `anchor`.
    Resize { index: usize, anchor: (i32, i32) },
}

pub enum Drag {
    /// Pencil/eraser stroke. With pixel-perfect on, `base` is the cel before
    /// the stroke and `trail` the recent points, so L-shaped corners can be undone.
    Paint {
        color: Rgba,
        last: (i32, i32),
        button: usize,
        trail: Vec<(i32, i32)>,
        base: Option<Image>,
    },
    Shape {
        kind: ShapeKind,
        start: (i32, i32),
        base: Image,
        color: Rgba,
        fill: bool,
        button: usize,
    },
    Select {
        start: (i32, i32),
        button: usize,
        kind: SelectKind,
        /// The points the drag has passed through (used by the freehand lasso).
        path: Vec<(i32, i32)>,
    },
    Move {
        start: (i32, i32),
        orig: (i32, i32),
        button: usize,
    },
    Pan {
        start: (i32, i32),
        pan0: (f32, f32),
        button: usize,
    },
    /// Placing tiles in the cells the pointer passes over.
    Tiles {
        button: usize,
    },
    /// A slice being drawn, moved or resized.
    Slice(SliceDrag),
    Pick {
        secondary: bool,
        button: usize,
    },
    /// A freehand shape: the path so far. Releasing closes it back to its start.
    Freehand {
        points: Vec<(i32, i32)>,
        color: Rgba,
        button: usize,
    },
    /// An airbrush stroke in progress: it builds up while held.
    Airbrush {
        color: Rgba,
        button: usize,
    },
    /// A blur or jumble stroke in progress.
    Effect {
        tool: Tool,
        seed: u32,
        button: usize,
    },
    /// A curve being drawn (`bend` false) or bent (`bend` true).
    Curve {
        bend: bool,
        button: usize,
    },
    /// A spray in progress: its colour and the random state that places the dots.
    Spray {
        color: Rgba,
        seed: u32,
        button: usize,
    },
    /// A gradient being dragged out from `start`, over the picture as it was before.
    Gradient {
        start: (i32, i32),
        base: Image,
        from: Rgba,
        to: Rgba,
        button: usize,
    },
    /// A dithering stroke in progress: the two colours of its pattern.
    Dither {
        last: (i32, i32),
        first: Rgba,
        second: Rgba,
        button: usize,
    },
    /// A brush stroke in progress: the distance walked since the last dab, and the random
    /// state that turns each dab.
    Brush {
        last: (i32, i32),
        dist: f64,
        seed: u32,
        color: Rgba,
        button: usize,
    },
    /// A Bezier curve being placed: `part` is the point dragged (0 end, 1 and 2 control points, 3 start).
    Bezier {
        part: usize,
        button: usize,
    },
    /// A smudge stroke in progress: the colour it carries along as it drags.
    Smudge {
        last: (i32, i32),
        carry: Rgba,
        button: usize,
    },
    /// A shading stroke in progress: lightening, or darkening when `lighten` is false.
    Shade {
        last: (i32, i32),
        lighten: bool,
        button: usize,
    },
    /// A colour replacement stroke: paints `color` over pixels that are `source`.
    Replace {
        last: (i32, i32),
        source: Rgba,
        color: Rgba,
        button: usize,
    },
}

impl Drag {
    pub fn button(&self) -> usize {
        match self {
            Drag::Paint { button, .. }
            | Drag::Tiles { button, .. }
            | Drag::Shape { button, .. }
            | Drag::Select { button, .. }
            | Drag::Move { button, .. }
            | Drag::Pan { button, .. }
            | Drag::Pick { button, .. }
            | Drag::Freehand { button, .. }
            | Drag::Spray { button, .. }
            | Drag::Airbrush { button, .. }
            | Drag::Effect { button, .. }
            | Drag::Curve { button, .. }
            | Drag::Gradient { button, .. }
            | Drag::Bezier { button, .. }
            | Drag::Brush { button, .. }
            | Drag::Dither { button, .. }
            | Drag::Smudge { button, .. }
            | Drag::Shade { button, .. }
            | Drag::Replace { button, .. } => *button,
            Drag::Slice(_) => 0,
        }
    }
}

/// A polygon being built with clicks: its points so far, and the picture from
/// before its first point (restored if it is cancelled).
pub struct PolygonDraft {
    pub pts: Vec<(i32, i32)>,
    pub base: Image,
    pub color: Rgba,
}

/// One step of a xorshift random generator (the state must not be zero).
pub(crate) fn next_rand(seed: &mut u32) -> u32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed
}

/// Draws `text`, laid out as `layout` with its top-left at `at`, by calling `put(x, y, colour, soft)` for each
/// pixel. `soft` marks an outline font's anti-aliased edge, which goes over what is there; the pixel and bitmap
/// fonts draw whole pixels, each font pixel as a block of `size` by `size`.
fn paint_text(
    face: &TextFace,
    text: &str,
    layout: &TextBox,
    at: (i32, i32),
    size: i32,
    color: Rgba,
    put: &mut dyn FnMut(i32, i32, Rgba, bool),
) {
    let (ax, ay) = at;
    let start = |i: usize| ax + layout.starts.get(i).copied().unwrap_or(0);
    let block = |put: &mut dyn FnMut(i32, i32, Rgba, bool), x: i32, y: i32, s: i32| {
        for dy in 0..s {
            for dx in 0..s {
                put(x + dx, y + dy, color, false);
            }
        }
    };
    match face {
        TextFace::Pixel => {
            let s = size.clamp(PIXEL_SIZE_MIN, PIXEL_SIZE_MAX);
            for (i, ch) in text.chars().enumerate() {
                for (row, bits) in crate::renderer::text_glyph(ch).iter().enumerate() {
                    for col in 0..5 {
                        if bits & (1 << (4 - col)) != 0 {
                            block(put, start(i) + col * s, ay + row as i32 * s, s);
                        }
                    }
                }
            }
        }
        TextFace::Bitmap(font) => {
            let s = size.clamp(PIXEL_SIZE_MIN, PIXEL_SIZE_MAX);
            let baseline = ay + font.ascent * s;
            for (i, ch) in text.chars().enumerate() {
                let Some(g) = font.glyph(ch) else { continue };
                let (x0, y0) = (start(i) + g.xoff * s, baseline - (g.yoff + g.h) * s);
                for row in 0..g.h {
                    for col in 0..g.w {
                        if g.bits[(row * g.w + col) as usize] {
                            block(put, x0 + col * s, y0 + row * s, s);
                        }
                    }
                }
            }
        }
        TextFace::Outline(font) => {
            let px = size.clamp(OUTLINE_SIZE_MIN, OUTLINE_SIZE_MAX) as f32;
            let baseline = ay + layout.ascent;
            for (i, ch) in text.chars().enumerate() {
                let (m, coverage) = font.rasterize(ch, px);
                let gx = start(i) + m.xmin;
                let gy = baseline - (m.ymin + m.height as i32);
                for row in 0..m.height {
                    for col in 0..m.width {
                        let a = coverage[row * m.width + col];
                        if a > 0 {
                            let alpha = (color[3] as u32 * a as u32 / 255) as u8;
                            put(gx + col as i32, gy + row as i32, [color[0], color[1], color[2], alpha], true);
                        }
                    }
                }
            }
        }
    }
}

/// What the middle or right mouse button does on the canvas, set in Preferences.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonAction {
    Pan,
    /// Paint with the secondary colour, as the right button always used to.
    Secondary,
    /// Pick the colour under the pointer as the primary colour.
    Pick,
    Erase,
    Nothing,
}

impl ButtonAction {
    /// The choices for the middle button and for the right button, the default first.
    pub const MIDDLE: [ButtonAction; 3] = [ButtonAction::Pan, ButtonAction::Pick, ButtonAction::Nothing];
    pub const RIGHT: [ButtonAction; 3] = [ButtonAction::Secondary, ButtonAction::Pick, ButtonAction::Erase];
    /// The choices for the back and forward buttons, the default first. Secondary colour is left out so that
    /// each choice list fits on one row of Preferences.
    pub const SIDE: [ButtonAction; 4] =
        [ButtonAction::Nothing, ButtonAction::Pan, ButtonAction::Pick, ButtonAction::Erase];

    pub fn name(self) -> &'static str {
        match self {
            ButtonAction::Pan => "Pan",
            ButtonAction::Secondary => "Secondary colour",
            ButtonAction::Pick => "Pick colour",
            ButtonAction::Erase => "Erase",
            ButtonAction::Nothing => "Nothing",
        }
    }

    /// The name in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            ButtonAction::Pan => "pan",
            ButtonAction::Secondary => "secondary",
            ButtonAction::Pick => "pick",
            ButtonAction::Erase => "erase",
            ButtonAction::Nothing => "none",
        }
    }

    pub fn from_key(key: &str) -> Option<ButtonAction> {
        [ButtonAction::Pan, ButtonAction::Secondary, ButtonAction::Pick, ButtonAction::Erase, ButtonAction::Nothing]
            .into_iter()
            .find(|a| a.key() == key)
    }
}

/// The kind of font text is drawn with.
enum TextFace {
    /// The built-in pixel font.
    Pixel,
    Outline(std::rc::Rc<fontdue::Font>),
    Bitmap(std::rc::Rc<crate::fonts::BitmapFont>),
}

/// How text sits on the point it was placed at: starting there, centred on it, or ending there.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Centre,
    Right,
}

impl TextAlign {
    pub const ALL: [TextAlign; 3] = [TextAlign::Left, TextAlign::Centre, TextAlign::Right];

    pub fn name(self) -> &'static str {
        match self {
            TextAlign::Left => "Left",
            TextAlign::Centre => "Centre",
            TextAlign::Right => "Right",
        }
    }

    /// How far left of the placing point a text `width` pixels wide starts.
    pub fn offset(self, width: i32) -> i32 {
        match self {
            TextAlign::Left => 0,
            TextAlign::Centre => width / 2,
            TextAlign::Right => width,
        }
    }
}

/// Text being typed onto the canvas: where it starts, what has been typed, and
/// the picture from before it started.
pub struct TextDraft {
    /// The top-left corner of the text box, worked out from `anchor` and `align` on each redraw.
    pub at: (i32, i32),
    /// The point the text was placed at, which Alt and the arrow keys move.
    pub anchor: (i32, i32),
    pub align: TextAlign,
    pub text: String,
    /// Where typing goes, counted in characters (0 is before the first one).
    pub caret: usize,
    pub base: Image,
    pub color: Rgba,
    /// Pixel font: pixels per font pixel (1 to 3). Outline font: size in pixels.
    pub size: i32,
    /// The outline font to draw with, or None for the built-in pixel font.
    pub font: Option<std::path::PathBuf>,
    /// Where each character starts and the box the text fills. Set by each redraw.
    pub layout: TextBox,
    /// Fill colour behind the text, when the background option is on.
    pub back: Option<Rgba>,
    /// The text as it was placed, when this draft reopens placed text for editing.
    pub original: Option<PlacedText>,
}

/// Where each character of a text starts, and the box the text fills, relative to its top-left.
#[derive(Clone, Default)]
pub struct TextBox {
    /// Start of each character, then the end of the last one: one more entry than there are characters.
    pub starts: Vec<i32>,
    /// Height of the box (the line height for an outline font).
    pub height: i32,
    /// Distance from the top of the box down to the baseline (outline fonts only).
    pub ascent: i32,
}

impl TextBox {
    /// Width of the whole text.
    pub fn width(&self) -> i32 {
        self.starts.last().copied().unwrap_or(0)
    }

    /// The layout of the built-in pixel font at `size` times normal.
    fn pixel(text: &str, size: i32) -> TextBox {
        let n = text.chars().count() as i32;
        TextBox { starts: (0..=n).map(|i| TEXT_ADVANCE * size * i).collect(), height: 7 * size, ascent: 0 }
    }
}

/// Text that has been placed on the canvas, kept so a click can reopen it for editing.
#[derive(Clone)]
pub struct PlacedText {
    pub frame: usize,
    pub layer: usize,
    pub at: (i32, i32),
    pub anchor: (i32, i32),
    pub align: TextAlign,
    pub text: String,
    pub color: Rgba,
    pub size: i32,
    pub font: Option<std::path::PathBuf>,
    pub layout: TextBox,
    pub back: Option<Rgba>,
    /// Each pixel the text changed: (x, y, colour before, colour drawn).
    pub pixels: Vec<(i32, i32, Rgba, Rgba)>,
}

/// Most placed texts kept per document; the oldest is forgotten first.
pub const MAX_PLACED_TEXT: usize = 64;
/// Pixels from one character to the next in the text tool (5 wide plus a gap).
pub const TEXT_ADVANCE: i32 = 6;
/// Longest text the text tool accepts.
pub const TEXT_MAX: usize = 40;

/// Pixel-font sizes are whole multiples of the built-in font: 1 is normal, 5 is five times.
pub const PIXEL_SIZE_MIN: i32 = 1;
pub const PIXEL_SIZE_MAX: i32 = 5;
/// Outline-font sizes are in pixels.
pub const OUTLINE_SIZE_MIN: i32 = 6;
pub const OUTLINE_SIZE_MAX: i32 = 96;
pub const OUTLINE_SIZE_DEFAULT: i32 = 16;

/// Whether sprite pixel `p` is inside the box of `layout` placed at `at`.
pub(crate) fn text_box_hit(at: (i32, i32), layout: &TextBox, p: (i32, i32)) -> bool {
    p.0 >= at.0 - 1 && p.0 <= at.0 + layout.width() && p.1 >= at.1 - 1 && p.1 <= at.1 + layout.height
}

/// A curve being drawn: from `a` to `b`, bent towards `control`. Its picture
/// from before it started is kept, so it can be redrawn or cancelled.
pub struct CurveDraft {
    pub a: (i32, i32),
    pub b: (i32, i32),
    pub control: (i32, i32),
    pub base: Image,
    pub color: Rgba,
}

/// A Bezier curve being placed: from `a` to `b`, with two control points. `stage` is
/// how many points are placed so far: 1 the end, 2 the first control point, 3 the second.
/// Its picture from before it started is kept, so it can be redrawn or cancelled.
pub struct BezierDraft {
    pub a: (i32, i32),
    pub b: (i32, i32),
    pub c1: (i32, i32),
    pub c2: (i32, i32),
    pub stage: u8,
    pub base: Image,
    pub color: Rgba,
}

/// Points along a cubic Bezier curve from `a` to `b`, pulled towards `c1` and `c2`.
pub fn cubic_points(a: (i32, i32), c1: (i32, i32), c2: (i32, i32), b: (i32, i32)) -> Vec<(i32, i32)> {
    let span = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
    let steps = span * 2;
    (0..=steps)
        .map(|i| {
            let t = i as f64 / steps as f64;
            let u = 1.0 - t;
            let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            let x = w0 * a.0 as f64 + w1 * c1.0 as f64 + w2 * c2.0 as f64 + w3 * b.0 as f64;
            let y = w0 * a.1 as f64 + w1 * c1.1 as f64 + w2 * c2.1 as f64 + w3 * b.1 as f64;
            (x.round() as i32, y.round() as i32)
        })
        .collect()
}

/// `a` moved the fraction `t` of the way towards `b`, channel by channel.
fn blend_colour(a: Rgba, b: Rgba, t: f64) -> Rgba {
    let mix = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round() as u8;
    [mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2]), mix(a[3], b[3])]
}

/// The point a third (`k` = 1) or two thirds (`k` = 2) of the way from `a` to `b`.
fn third_point(a: (i32, i32), b: (i32, i32), k: i32) -> (i32, i32) {
    (a.0 + (b.0 - a.0) * k / 3, a.1 + (b.1 - a.1) * k / 3)
}

/// Points along a quadratic Bezier curve from `a` to `b`, pulled towards `c`.
pub fn quad_points(a: (i32, i32), c: (i32, i32), b: (i32, i32)) -> Vec<(i32, i32)> {
    let span = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
    let steps = span * 2;
    (0..=steps)
        .map(|i| {
            let t = i as f64 / steps as f64;
            let u = 1.0 - t;
            let x = u * u * a.0 as f64 + 2.0 * u * t * c.0 as f64 + t * t * b.0 as f64;
            let y = u * u * a.1 as f64 + 2.0 * u * t * c.1 as f64 + t * t * b.1 as f64;
            (x.round() as i32, y.round() as i32)
        })
        .collect()
}

/// The middle of a pixel, in canvas pixels, for handles that are dragged across the picture.
fn cell_centre(p: (i32, i32)) -> (f64, f64) {
    (p.0 as f64 + 0.5, p.1 as f64 + 0.5)
}

/// Calls `plot` for every pixel inside the polygon (even-odd rule), row by row.
/// The outline is closed from the last point back to the first.
pub fn polygon_fill(points: &[(i32, i32)], mut plot: impl FnMut(i32, i32)) {
    if points.len() < 3 {
        return;
    }
    let y0 = points.iter().map(|p| p.1).min().unwrap_or(0);
    let y1 = points.iter().map(|p| p.1).max().unwrap_or(0);
    for y in y0..=y1 {
        let mut xs = Vec::new();
        for i in 0..points.len() {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            if a.1 == b.1 || y < a.1.min(b.1) || y >= a.1.max(b.1) {
                continue;
            }
            let x = a.0 as f64 + (y - a.1) as f64 * (b.0 - a.0) as f64 / (b.1 - a.1) as f64;
            xs.push(x.round() as i32);
        }
        xs.sort_unstable();
        for pair in xs.windows(2).step_by(2) {
            for x in pair[0]..=pair[1] {
                plot(x, y);
            }
        }
    }
}

/// Bresenham line through integer points, calling `plot` for each.
pub fn line(a: (i32, i32), b: (i32, i32), mut plot: impl FnMut(i32, i32)) {
    let (mut x0, mut y0) = a;
    let dx = (b.0 - x0).abs();
    let sx = if x0 < b.0 { 1 } else { -1 };
    let dy = -(b.1 - y0).abs();
    let sy = if y0 < b.1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        plot(x0, y0);
        if x0 == b.0 && y0 == b.1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

pub fn rect_outline(r: IRect, mut plot: impl FnMut(i32, i32)) {
    if r.is_empty() {
        return;
    }
    let (x1, y1) = (r.x + r.w - 1, r.y + r.h - 1);
    for x in r.x..=x1 {
        plot(x, r.y);
        plot(x, y1);
    }
    for y in r.y..=y1 {
        plot(r.x, y);
        plot(x1, y);
    }
}

/// Ellipse outline inscribed in `r`, sampled per column and per row so the
/// outline stays connected for any aspect ratio.
pub fn ellipse_outline(r: IRect, mut plot: impl FnMut(i32, i32)) {
    if r.is_empty() {
        return;
    }
    let (x0, y0) = (r.x as f32, r.y as f32);
    let (x1, y1) = ((r.x + r.w - 1) as f32, (r.y + r.h - 1) as f32);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (rx, ry) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
    if rx < 0.5 || ry < 0.5 {
        rect_outline(r, plot);
        return;
    }
    for x in r.x..r.x + r.w {
        let t = ((x as f32 - cx) / rx).clamp(-1.0, 1.0);
        let o = ry * (1.0 - t * t).sqrt();
        plot(x, (cy - o + 0.5).floor() as i32);
        plot(x, (cy + o - 0.5).ceil() as i32);
    }
    for y in r.y..r.y + r.h {
        let t = ((y as f32 - cy) / ry).clamp(-1.0, 1.0);
        let o = rx * (1.0 - t * t).sqrt();
        plot((cx - o + 0.5).floor() as i32, y);
        plot((cx + o - 0.5).ceil() as i32, y);
    }
}

/// 4-connected flood fill of the region matching the colour at (x, y).
/// Every fully transparent colour counts as the same colour.
/// Pixels next to a pixel, for flood fill: four, or eight when diagonal steps count.
pub(crate) const NEIGHBOURS_4: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
pub(crate) const NEIGHBOURS_8: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, 1), (1, -1), (-1, -1)];

/// Fills the region of matching pixels that holds (x, y). With `diagonal`, pixels that touch
/// only at a corner are part of the same region.
pub fn flood_fill(img: &mut Image, x: i32, y: i32, color: Rgba, limit: Option<IRect>, diagonal: bool) {
    let bounds = img_bounds(img);
    let inside = move |px: i32, py: i32| bounds.contains(px, py) && limit.is_none_or(|r| r.contains(px, py));
    if !inside(x, y) {
        return;
    }
    let same = |a: Rgba, b: Rgba| a == b || (a[3] == 0 && b[3] == 0);
    let target = img.get(x, y);
    if same(target, color) {
        return;
    }
    let mut seen = vec![false; img.w * img.h];
    let mut stack = vec![(x, y)];
    while let Some((px, py)) = stack.pop() {
        if !inside(px, py) {
            continue;
        }
        let i = py as usize * img.w + px as usize;
        if seen[i] || !same(img.pixel(i), target) {
            continue;
        }
        seen[i] = true;
        img.set_pixel(i, color);
        let around: &[(i32, i32)] = if diagonal { &NEIGHBOURS_8 } else { &NEIGHBOURS_4 };
        stack.extend(around.iter().map(|&(dx, dy)| (px + dx, py + dy)));
    }
}

/// Replaces every pixel matching the colour at (x, y), anywhere in the image
/// (inside `limit` if given). Fully transparent colours all match each other.
pub fn replace_color(img: &mut Image, x: i32, y: i32, color: Rgba, limit: Option<IRect>) {
    if !img.in_bounds(x, y) || limit.is_some_and(|r| !r.contains(x, y)) {
        return;
    }
    let target = img.get(x, y);
    let same = |a: Rgba| a == target || (a[3] == 0 && target[3] == 0);
    let w = img.w;
    for i in 0..img.pixel_count() {
        let (px, py) = ((i % w) as i32, (i / w) as i32);
        if same(img.pixel(i)) && limit.is_none_or(|r| r.contains(px, py)) {
            img.set_pixel(i, color);
        }
    }
}

/// For a closed outline, the horizontal span (y, min x, max x) of each row.
pub fn row_spans(points: &[(i32, i32)]) -> Vec<(i32, i32, i32)> {
    let mut rows: std::collections::BTreeMap<i32, (i32, i32)> = std::collections::BTreeMap::new();
    for &(x, y) in points {
        let e = rows.entry(y).or_insert((x, x));
        e.0 = e.0.min(x);
        e.1 = e.1.max(x);
    }
    rows.into_iter().map(|(y, (a, b))| (y, a, b)).collect()
}

/// Constrains the end point of a line from `a` to horizontal, vertical or 45°.
pub fn snap_45(a: (i32, i32), b: (i32, i32)) -> (i32, i32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (ax, ay) = (dx.abs(), dy.abs());
    if ax > 2 * ay {
        (b.0, a.1)
    } else if ay > 2 * ax {
        (a.0, b.1)
    } else {
        let m = ax.max(ay);
        (a.0 + m * dx.signum(), a.1 + m * dy.signum())
    }
}

pub fn line_points(a: (i32, i32), b: (i32, i32)) -> Vec<(i32, i32)> {
    let mut v = Vec::new();
    line(a, b, |x, y| v.push((x, y)));
    v
}

fn img_bounds(img: &Image) -> IRect {
    IRect::new(0, 0, img.w as i32, img.h as i32)
}

impl App {
    /// Whether painting on the current layer is refused, because it is locked or hidden in this frame.
    pub(crate) fn layer_blocked(&mut self) -> bool {
        if self.doc.layers[self.layer].reference {
            self.set_status("The current layer is a reference layer");
            return true;
        }
        if self.doc.layer_locked(self.layer) {
            self.set_status("The current layer is locked");
            return true;
        }
        let hidden = !self.doc.layer_shown(self.frame, self.layer);
        if hidden {
            self.set_status("The current layer is hidden in this frame");
        }
        hidden
    }

    pub(crate) fn pick(&mut self, p: (i32, i32), secondary: bool) {
        if !self.doc.bounds().contains(p.0, p.1) {
            return;
        }
        let c = self.doc.sample(self.frame, p.0, p.1);
        if secondary {
            self.set_secondary(c);
        } else {
            self.set_primary(c);
            if let Some(i) = self.palette.iter().position(|&q| q == c) {
                self.palette_sel = i;
            }
        }
    }

    pub(crate) fn shape_rect(start: (i32, i32), p: (i32, i32), square: bool) -> IRect {
        let mut end = p;
        if square {
            let (dx, dy) = (p.0 - start.0, p.1 - start.1);
            let m = dx.abs().max(dy.abs());
            let sx = if dx < 0 { -1 } else { 1 };
            let sy = if dy < 0 { -1 } else { 1 };
            end = (start.0 + m * sx, start.1 + m * sy);
        }
        IRect::from_points(start, end)
    }

    /// The Tile tool pressed at `p`: places the chosen tile (the empty tile with the right button), or
    /// with Alt, picks the tile under the pointer.
    fn tile_press(&mut self, p: (i32, i32), button: usize, pick: bool) {
        if self.doc.tileset.is_none() {
            self.set_status("Make a tilemap layer first: Layer › Convert to Tilemap… makes one");
            return;
        }
        if pick {
            let found = if self.doc.layers[self.layer].tilemap {
                self.doc.tile_at(self.frame, self.layer, p)
            } else {
                self.doc.tile_matching(self.frame, self.layer, p)
            };
            match found {
                Some(t) => {
                    self.tile_brush = t;
                    self.set_status(format!("Tile {t}"));
                }
                None if !self.doc.layers[self.layer].tilemap => {
                    self.set_status("No tile matches that cell's pixels");
                }
                None => {}
            }
            return;
        }
        if self.layer_blocked() {
            return;
        }
        self.push_undo();
        let t = if button == 0 { self.tile_brush } else { 0 };
        self.place_tile_here(p, t);
        self.drag = Some(Drag::Tiles { button });
    }

    /// Puts tile `t` in the cell under `p`: on a tilemap layer the cell follows the tile, and on an
    /// ordinary layer the tile's pixels are copied in.
    fn place_tile_here(&mut self, p: (i32, i32), t: u32) {
        if self.doc.layers[self.layer].tilemap {
            self.doc.place_tile(self.frame, self.layer, p, t);
        } else {
            let blank = self.doc.layers[self.layer].background.then_some(self.secondary);
            self.doc.stamp_tile(self.frame, self.layer, p, t, blank);
        }
    }

    /// Mouse button pressed over the canvas. `button`: 0 left, 1 right, 2 middle, 3 back, 4 forward.
    pub fn canvas_press(&mut self, button: usize, p: (i32, i32), mouse: (i32, i32), inp: &Input) {
        if self.pending_change.is_some() {
            return;
        }
        self.step_label = self.tool.label();
        // The pen's barrel button, held with the tip, does what Preferences sets instead of painting. The middle
        // and side buttons, and the right button on a painting tool, do what Preferences sets.
        let barrel = if button == 0 {
            inp.pen.and_then(|p| {
                if p.barrel2 {
                    self.pen_barrel2
                } else if p.barrel {
                    self.pen_barrel
                } else {
                    None
                }
            })
        } else {
            None
        };
        let action = match (barrel, button) {
            (Some(a), _) => a,
            (None, 2) => self.middle_button,
            (None, 3) => self.back_button,
            (None, 4) => self.forward_button,
            (None, 1) if self.tool.paints() => self.right_button,
            _ => ButtonAction::Secondary,
        };
        if action == ButtonAction::Pan || self.tool == Tool::Hand || inp.space {
            self.drag = Some(Drag::Pan { start: mouse, pan0: self.pan, button });
            return;
        }
        match action {
            ButtonAction::Nothing => return,
            ButtonAction::Pick => {
                self.pick(p, false);
                return;
            }
            _ => {}
        }
        // While handles are shown, a press either grabs one or does nothing.
        if let Some(draft) = self.transform.as_mut() {
            let tol = (7.0 / self.zoom as f64).max(0.5);
            draft.grab = draft.hit(cell_centre(p), tol);
            return;
        }
        if self.tool != Tool::Move {
            self.commit_floating();
        }
        let color = if button == 0 { self.primary } else { self.secondary };
        crate::palette::remember(&mut self.recent_colours, color);
        let tool = if action == ButtonAction::Erase || inp.pen.is_some_and(|p| p.eraser) {
            Tool::Eraser
        } else if inp.alt
            && matches!(
                self.tool,
                Tool::Pencil
                    | Tool::Fill
                    | Tool::Line
                    | Tool::Rectangle
                    | Tool::Ellipse
                    | Tool::Freehand
                    | Tool::Polygon
            )
        {
            Tool::Picker
        } else {
            self.tool
        };
        match tool {
            Tool::Tile => self.tile_press(p, button, inp.alt),
            Tool::Slice => self.slice_press(p, button, inp.double),
            Tool::Plugin => self.plugin_tool_event(crate::plugins::Phase::Press, p),
            Tool::Pencil | Tool::Eraser => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                let c = if tool == Tool::Eraser { self.clear_colour(self.layer) } else { color };
                let base = (tool == Tool::Pencil && self.pixel_perfect && self.brush == 1).then(|| self.cel().clone());
                let pts = match self.last_paint {
                    Some(last) if inp.shift => line_points(last, p),
                    _ => vec![p],
                };
                let mut trail = Vec::new();
                self.paint_points(&pts, c, &mut trail, base.as_ref());
                self.drag = Some(Drag::Paint { color: c, last: p, button, trail, base });
            }
            Tool::Fill => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                let limit = self.selection;
                let (f, l) = (self.frame, self.layer);
                // Fill is not mirrored: only the region under the click changes.
                let cel = self.doc.cel_mut(f, l);
                if self.contiguous {
                    flood_fill(cel, p.0, p.1, color, limit, self.fill_diagonal);
                } else {
                    replace_color(cel, p.0, p.1, color, limit);
                }
            }
            Tool::Picker => {
                self.pick(p, button == 1);
                self.drag = Some(Drag::Pick { secondary: button == 1, button });
            }
            Tool::Line | Tool::Rectangle | Tool::Ellipse | Tool::FilledRectangle | Tool::FilledEllipse => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                let base = self.cel().clone();
                let kind = match tool {
                    Tool::Line => ShapeKind::Line,
                    Tool::Rectangle | Tool::FilledRectangle => ShapeKind::Rect,
                    _ => ShapeKind::Ellipse,
                };
                let fill = matches!(tool, Tool::FilledRectangle | Tool::FilledEllipse) || self.fill_shapes;
                self.drag = Some(Drag::Shape { kind, start: p, base, color, fill, button });
                self.canvas_drag(p, mouse, inp.shift);
            }
            Tool::Freehand => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                self.stamp(p.0, p.1, color);
                self.drag = Some(Drag::Freehand { points: vec![p], color, button });
            }
            Tool::Polygon => {
                if self.layer_blocked() {
                    return;
                }
                if self.polygon.is_none() {
                    self.push_undo();
                    self.polygon = Some(PolygonDraft { pts: Vec::new(), base: self.cel().clone(), color });
                }
                let Some(draft) = self.polygon.as_mut() else { return };
                // Clicking the first point closes the shape; a double-click finishes it.
                let closes = draft.pts.len() > 1 && draft.pts.first() == Some(&p);
                if !closes && draft.pts.last() != Some(&p) {
                    draft.pts.push(p);
                }
                if inp.double || closes {
                    self.finish_polygon();
                } else {
                    self.redraw_polygon();
                }
            }
            Tool::Airbrush => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                self.airbrush_at(p, color);
                self.drag = Some(Drag::Airbrush { color, button });
            }
            Tool::Spray => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                let mut seed = ((p.0 as u32).wrapping_mul(2_654_435_761) ^ (p.1 as u32).wrapping_mul(40_503)) | 1;
                self.spray_at(p, color, &mut seed);
                self.drag = Some(Drag::Spray { color, seed, button });
            }
            Tool::Gradient => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                let base = self.cel().clone();
                self.drag = Some(Drag::Gradient { start: p, base, from: self.primary, to: self.secondary, button });
                self.canvas_drag(p, mouse, inp.shift);
            }
            Tool::Outline => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                self.outline_shapes(color, self.outline_inner);
            }
            Tool::Zoom => {
                self.run(if button == 1 { crate::app::Cmd::ZoomOut } else { crate::app::Cmd::ZoomIn });
            }
            Tool::Blur | Tool::Jumble => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                let mut seed = ((p.0 as u32).wrapping_mul(2_654_435_761) ^ (p.1 as u32).wrapping_mul(40_503)) | 1;
                self.effect_at(p, tool, &mut seed);
                self.drag = Some(Drag::Effect { tool, seed, button });
            }
            Tool::Curve => {
                if self.curve.is_some() {
                    // A curve is already pending: this press bends it.
                    self.drag = Some(Drag::Curve { bend: true, button });
                } else {
                    if self.layer_blocked() {
                        return;
                    }
                    self.push_undo();
                    let base = self.cel().clone();
                    self.curve = Some(CurveDraft { a: p, b: p, control: p, base, color });
                    self.drag = Some(Drag::Curve { bend: false, button });
                }
                self.canvas_drag(p, mouse, inp.shift);
            }
            Tool::Dither => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                let (first, second) =
                    if button == 0 { (self.primary, self.secondary) } else { (self.secondary, self.primary) };
                self.dither_at(p, first, second);
                self.drag = Some(Drag::Dither { last: p, first, second, button });
            }
            Tool::Brush => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                let mut seed = ((p.0 as u32).wrapping_mul(2_654_435_761) ^ (p.1 as u32).wrapping_mul(40_503)) | 1;
                self.brush_dab(p, color, &mut seed);
                self.drag = Some(Drag::Brush { last: p, dist: 0.0, seed, color, button });
            }
            Tool::Bezier => {
                if self.bezier.is_some() {
                    self.bezier_press(p, button);
                } else {
                    if self.layer_blocked() {
                        return;
                    }
                    self.push_undo();
                    let base = self.cel().clone();
                    self.bezier = Some(BezierDraft { a: p, b: p, c1: p, c2: p, stage: 1, base, color });
                    self.drag = Some(Drag::Bezier { part: 0, button });
                }
                self.canvas_drag(p, mouse, inp.shift);
            }
            Tool::Smudge => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                let carry = self.footprint_average(p);
                self.drag = Some(Drag::Smudge { last: p, carry, button });
            }
            Tool::Shading => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                let lighten = button == 0;
                self.shade_at(p, lighten);
                self.drag = Some(Drag::Shade { last: p, lighten, button });
            }
            Tool::ColourReplace => {
                if self.layer_blocked() || p.0 < 0 || p.1 < 0 || p.0 >= self.doc.w as i32 || p.1 >= self.doc.h as i32 {
                    return;
                }
                let source = self.cel().get(p.0, p.1);
                self.push_undo();
                self.replace_at(p, source, color);
                self.drag = Some(Drag::Replace { last: p, source, color, button });
            }
            Tool::Text => {
                if self.text_click(p) {
                    self.redraw_text();
                    return;
                }
                self.finish_text();
                if self.layer_blocked() || self.reopen_text(p) {
                    return;
                }
                self.push_undo();
                let base = self.cel().clone();
                self.text_draft = Some(TextDraft {
                    at: p,
                    anchor: p,
                    align: self.text_align,
                    text: String::new(),
                    caret: 0,
                    base,
                    color,
                    size: self.text_size,
                    font: self.text_font.clone(),
                    layout: TextBox::default(),
                    back: self.text_back_colour(),
                    original: None,
                });
                self.redraw_text();
            }
            Tool::Select | Tool::EllipseSelect | Tool::Lasso | Tool::MagicWand => {
                self.selection = None;
                self.selection_mask = None;
                let kind = match tool {
                    Tool::EllipseSelect => SelectKind::Ellipse,
                    Tool::Lasso => SelectKind::Lasso,
                    Tool::MagicWand => SelectKind::Wand,
                    _ => SelectKind::Rect,
                };
                self.drag = Some(Drag::Select { start: p, button, kind, path: vec![p] });
            }
            Tool::PolygonLasso => {
                let n = {
                    let pts = self.lasso.get_or_insert_with(Vec::new);
                    pts.push(p);
                    pts.len()
                };
                self.set_status(format!("Lasso: {n} points  ·  Enter closes it, Esc cancels"));
            }
            Tool::Move => {
                if self.floating.is_none() && !self.lift() {
                    return;
                }
                let f = self.floating.as_ref().unwrap();
                self.drag = Some(Drag::Move { start: p, orig: (f.x, f.y), button });
            }
            Tool::Hand => {}
        }
    }

    pub fn canvas_drag(&mut self, p: (i32, i32), mouse: (i32, i32), shift: bool) {
        if self.tool == Tool::Plugin {
            self.plugin_tool_event(crate::plugins::Phase::Drag, p);
            return;
        }
        if let Some(draft) = self.transform.as_mut() {
            if draft.grab.is_some() {
                draft.drag(cell_centre(p));
                return;
            }
        }
        let Some(mut drag) = self.drag.take() else { return };
        match &mut drag {
            Drag::Tiles { button } => {
                let t = if *button == 0 { self.tile_brush } else { 0 };
                self.place_tile_here(p, t);
            }
            Drag::Slice(d) => self.slice_drag(d, p),
            Drag::Paint { color, last, trail, base, .. } => {
                if *last != p {
                    let pts = line_points(*last, p);
                    self.paint_points(&pts[1..], *color, trail, base.as_ref());
                    *last = p;
                }
            }
            Drag::Shape { kind, start, base, color, fill, .. } => {
                *self.cel_mut() = base.clone();
                let c = *color;
                if *kind == ShapeKind::Line {
                    let end = if shift { snap_45(*start, p) } else { p };
                    for (x, y) in line_points(*start, end) {
                        self.stamp(x, y, c);
                    }
                } else {
                    let r = Self::shape_rect(*start, p, shift);
                    let mut outline = Vec::new();
                    if *kind == ShapeKind::Ellipse {
                        ellipse_outline(r, |x, y| outline.push((x, y)));
                    } else {
                        rect_outline(r, |x, y| outline.push((x, y)));
                    }
                    if *fill {
                        for (y, x0, x1) in row_spans(&outline) {
                            for x in x0..=x1 {
                                self.put(x, y, c);
                            }
                        }
                    }
                    for (x, y) in outline {
                        self.stamp(x, y, c);
                    }
                }
            }
            Drag::Freehand { points, color, .. } => {
                if let Some(&last) = points.last() {
                    if last != p {
                        for (x, y) in line_points(last, p).into_iter().skip(1) {
                            self.stamp(x, y, *color);
                        }
                        points.push(p);
                    }
                }
            }
            Drag::Effect { tool, seed, .. } => {
                let t = *tool;
                self.effect_at(p, t, seed);
            }
            Drag::Curve { bend, .. } => {
                let bend = *bend;
                self.drag_curve(p, bend);
            }
            Drag::Airbrush { color, .. } => {
                let c = *color;
                self.airbrush_at(p, c);
            }
            Drag::Spray { color, seed, .. } => {
                let c = *color;
                self.spray_at(p, c, seed);
            }
            Drag::Gradient { start, base, from, to, .. } => {
                let (s, e) = (*start, p);
                let (dx, dy) = ((e.0 - s.0) as f64, (e.1 - s.1) as f64);
                let len2 = dx * dx + dy * dy;
                let (from, to) = (*from, *to);
                *self.cel_mut() = base.clone();
                let area = self.selection.unwrap_or(self.doc.bounds());
                for y in area.y..area.y + area.h {
                    for x in area.x..area.x + area.w {
                        // Position along the drag, 0 at the start and 1 at the end.
                        let t = if len2 == 0.0 {
                            0.0
                        } else {
                            (((x - s.0) as f64 * dx + (y - s.1) as f64 * dy) / len2).clamp(0.0, 1.0)
                        };
                        let mix = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * t).round() as u8;
                        let c = [mix(from[0], to[0]), mix(from[1], to[1]), mix(from[2], to[2]), mix(from[3], to[3])];
                        self.cel_mut().set(x, y, c);
                    }
                }
            }
            Drag::Dither { last, first, second, .. } => {
                if *last != p {
                    let (from, a, b) = (*last, *first, *second);
                    for pt in line_points(from, p).into_iter().skip(1) {
                        self.dither_at(pt, a, b);
                    }
                    *last = p;
                }
            }
            Drag::Brush { last, dist, seed, color, .. } => {
                if *last != p {
                    let (from, c, mut d, mut s) = (*last, *color, *dist, *seed);
                    let interval = self.brush_interval();
                    for pt in line_points(from, p).into_iter().skip(1) {
                        d += 1.0;
                        if d >= interval {
                            d = 0.0;
                            self.brush_dab(pt, c, &mut s);
                        }
                    }
                    *last = p;
                    *dist = d;
                    *seed = s;
                }
            }
            Drag::Bezier { part, .. } => {
                let part = *part;
                self.drag_bezier(p, part);
            }
            Drag::Smudge { last, carry, .. } => {
                if *last != p {
                    let (from, mut c) = (*last, *carry);
                    for pt in line_points(from, p).into_iter().skip(1) {
                        self.smudge_at(pt, &mut c);
                    }
                    *last = p;
                    *carry = c;
                }
            }
            Drag::Shade { last, lighten, .. } => {
                if *last != p {
                    let (from, lighten) = (*last, *lighten);
                    for pt in line_points(from, p).into_iter().skip(1) {
                        self.shade_at(pt, lighten);
                    }
                    *last = p;
                }
            }
            Drag::Replace { last, source, color, .. } => {
                if *last != p {
                    let (from, s, c) = (*last, *source, *color);
                    for pt in line_points(from, p).into_iter().skip(1) {
                        self.replace_at(pt, s, c);
                    }
                    *last = p;
                }
            }
            Drag::Select { start, kind, path, .. } => {
                let start = *start;
                match *kind {
                    SelectKind::Rect => {
                        if p == start {
                            // A click selects the cluster of same-coloured pixels under it.
                            self.select_cluster(p);
                        } else {
                            let r = IRect::from_points(start, p).intersect(&self.doc.bounds());
                            self.selection = if r.is_empty() { None } else { Some(r) };
                            self.selection_mask = None;
                        }
                    }
                    SelectKind::Ellipse => {
                        let r = IRect::from_points(start, p).intersect(&self.doc.bounds());
                        if p == start || r.is_empty() {
                            self.selection = None;
                            self.selection_mask = None;
                        } else {
                            self.select_ellipse(r);
                        }
                    }
                    SelectKind::Lasso => {
                        if path.last() != Some(&p) {
                            path.push(p);
                        }
                        self.select_lasso(path.as_slice());
                    }
                    SelectKind::Wand => {
                        if p == start {
                            let (tolerance, global) = (self.wand_tolerance, self.wand_global);
                            self.select_by_colour(p, tolerance, global);
                        }
                    }
                }
            }
            Drag::Move { start, orig, .. } => {
                let (dx, dy) = (self.snap_coord(p.0 - start.0), self.snap_coord(p.1 - start.1));
                if let Some(f) = &mut self.floating {
                    f.x = orig.0 + dx;
                    f.y = orig.1 + dy;
                }
                self.apply_floating();
            }
            Drag::Pan { start, pan0, .. } => {
                self.pan = (pan0.0 + (mouse.0 - start.0) as f32, pan0.1 + (mouse.1 - start.1) as f32);
            }
            Drag::Pick { secondary, .. } => {
                let s = *secondary;
                self.pick(p, s);
            }
        }
        self.drag = Some(drag);
    }

    /// Moves one point of the pending Bezier curve to `p` (see `BezierDraft::stage`). While
    /// only the end is placed, the control points stay at the thirds of the way along.
    fn drag_bezier(&mut self, p: (i32, i32), part: usize) {
        let Some(draft) = self.bezier.as_mut() else { return };
        match part {
            0 => draft.b = p,
            1 => draft.c1 = p,
            2 => draft.c2 = p,
            _ => draft.a = p,
        }
        if part == 0 && draft.stage == 1 {
            draft.c1 = third_point(draft.a, draft.b, 1);
            draft.c2 = third_point(draft.a, draft.b, 2);
        }
        self.redraw_bezier();
    }

    /// A press while a Bezier curve is pending: the next two presses place its control
    /// points, and later presses pick up whichever of its points is nearest.
    fn bezier_press(&mut self, p: (i32, i32), button: usize) {
        let Some(draft) = self.bezier.as_mut() else { return };
        let part = match draft.stage {
            1 => {
                draft.c1 = p;
                draft.stage = 2;
                1
            }
            2 => {
                draft.c2 = p;
                draft.stage = 3;
                2
            }
            _ => {
                let dist = |q: (i32, i32)| (q.0 - p.0).pow(2) + (q.1 - p.1).pow(2);
                [(dist(draft.b), 0), (dist(draft.c1), 1), (dist(draft.c2), 2), (dist(draft.a), 3)]
                    .into_iter()
                    .min()
                    .map_or(0, |m| m.1)
            }
        };
        self.drag = Some(Drag::Bezier { part, button });
    }

    /// Shows the pending Bezier curve on its picture from before it started.
    fn redraw_bezier(&mut self) {
        let Some(draft) = self.bezier.take() else { return };
        *self.cel_mut() = draft.base.clone();
        let pts = cubic_points(draft.a, draft.c1, draft.c2, draft.b);
        self.draw_outline(&pts, false, draft.color);
        self.bezier = Some(draft);
    }

    /// The average colour of the footprint at `p`, counting pixels outside the picture as nothing.
    fn footprint_average(&self, p: (i32, i32)) -> Rgba {
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        let mut sum = [0u32; 4];
        let mut n = 0u32;
        for (dx, dy) in crate::brushes::brush_offsets(self.brush) {
            let (x, y) = (p.0 + dx, p.1 + dy);
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            for (s, v) in sum.iter_mut().zip(self.cel().get(x, y)) {
                *s += v as u32;
            }
            n += 1;
        }
        if n == 0 {
            return CLEAR;
        }
        [(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8, (sum[3] / n) as u8]
    }

    /// One step of smudging at `p`: the footprint takes on part of the carried colour,
    /// and the carried colour is then pulled towards the average of the footprint.
    fn smudge_at(&mut self, p: (i32, i32), carry: &mut Rgba) {
        const DEPOSIT: f64 = 0.5;
        const PICKUP: f64 = 0.5;
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        let avg = self.footprint_average(p);
        for (dx, dy) in crate::brushes::brush_offsets(self.brush) {
            let (x, y) = (p.0 + dx, p.1 + dy);
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            let out = blend_colour(self.cel().get(x, y), *carry, DEPOSIT);
            self.plot(x, y, out);
        }
        *carry = blend_colour(*carry, avg, PICKUP);
    }

    /// One step of shading at `p`: each painted pixel of the footprint moves a fixed part of
    /// the way towards white (lighten) or black (darken). Alpha is kept.
    fn shade_at(&mut self, p: (i32, i32), lighten: bool) {
        const STEP: f64 = 0.15;
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        // The ramp: the manual one if set, otherwise the palette in its order.
        let ramp: Vec<Rgba> = if self.shade_ramp.is_empty() { self.palette.clone() } else { self.shade_ramp.clone() };
        let shade = |v: u8| {
            let v = v as f64;
            let out = if lighten { v + (255.0 - v) * STEP } else { v * (1.0 - STEP) };
            out.round() as u8
        };
        for (dx, dy) in crate::brushes::brush_offsets(self.brush) {
            let (x, y) = (p.0 + dx, p.1 + dy);
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            let c = self.cel().get(x, y);
            if c[3] == 0 {
                continue;
            }
            if self.shade_ink {
                if let Some(i) = ramp.iter().position(|&k| k == c) {
                    // One step along the ramp; the ends of the ramp stay as they are.
                    let j = if lighten { i + 1 } else { i.wrapping_sub(1) };
                    if let Some(&next) = ramp.get(j) {
                        self.plot(x, y, next);
                    }
                    continue;
                }
            }
            self.plot(x, y, [shade(c[0]), shade(c[1]), shade(c[2]), c[3]]);
        }
    }

    /// Paints `color` over each footprint pixel at `p` that currently matches `source`.
    fn replace_at(&mut self, p: (i32, i32), source: Rgba, color: Rgba) {
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        for (dx, dy) in crate::brushes::brush_offsets(self.brush) {
            let (x, y) = (p.0 + dx, p.1 + dy);
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            if self.cel().get(x, y) == source {
                self.plot(x, y, color);
            }
        }
    }

    /// Applies one step of blur or jumble at `p`, over the brush's footprint.
    fn effect_at(&mut self, p: (i32, i32), tool: Tool, seed: &mut u32) {
        let offsets = crate::brushes::brush_offsets(self.brush);
        match tool {
            Tool::Blur => self.blur_at(p, &offsets),
            Tool::Jumble => self.jumble_at(p, &offsets, seed),
            _ => {}
        }
    }

    /// Replaces each pixel of the footprint with the average of its 3×3 neighbourhood
    /// (colour weighted by alpha), reading from the picture as it was before the step.
    fn blur_at(&mut self, p: (i32, i32), offsets: &[(i32, i32)]) {
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        let src = self.cel().clone();
        for &(dx, dy) in offsets {
            let (x, y) = (p.0 + dx, p.1 + dy);
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            let (mut r, mut g, mut b, mut a, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
            for ny in y - 1..=y + 1 {
                for nx in x - 1..=x + 1 {
                    if nx < 0 || ny < 0 || nx >= w || ny >= h {
                        continue;
                    }
                    let c = src.get(nx, ny);
                    let weight = c[3] as u32;
                    n += 1;
                    a += weight;
                    r += c[0] as u32 * weight;
                    g += c[1] as u32 * weight;
                    b += c[2] as u32 * weight;
                }
            }
            let out = match a {
                0 => [0, 0, 0, 0],
                _ => [(r / a) as u8, (g / a) as u8, (b / a) as u8, (a / n) as u8],
            };
            self.plot(x, y, out);
        }
    }

    /// Swaps each pixel of the footprint with a random neighbour, so colours move
    /// around without being added or lost.
    fn jumble_at(&mut self, p: (i32, i32), offsets: &[(i32, i32)], seed: &mut u32) {
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        for &(dx, dy) in offsets {
            let (x, y) = (p.0 + dx, p.1 + dy);
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            let r = next_rand(seed);
            let (nx, ny) = (x + (r % 3) as i32 - 1, y + ((r / 3) % 3) as i32 - 1);
            if (nx, ny) == (x, y) || nx < 0 || ny < 0 || nx >= w || ny >= h {
                continue;
            }
            let (a, b) = (self.cel().get(x, y), self.cel().get(nx, ny));
            self.plot(x, y, b);
            self.plot(nx, ny, a);
        }
    }

    /// Moves the end of the pending curve (or bends it, when `bend` is set) to `p`, and redraws it.
    fn drag_curve(&mut self, p: (i32, i32), bend: bool) {
        let Some(draft) = self.curve.as_mut() else { return };
        if bend {
            draft.control = p;
        } else {
            draft.b = p;
            draft.control = ((draft.a.0 + p.0) / 2, (draft.a.1 + p.1) / 2);
        }
        self.redraw_curve();
    }

    /// Shows the pending curve on its picture from before it started.
    fn redraw_curve(&mut self) {
        let Some(draft) = self.curve.take() else { return };
        *self.cel_mut() = draft.base.clone();
        let pts = quad_points(draft.a, draft.control, draft.b);
        self.draw_outline(&pts, false, draft.color);
        self.curve = Some(draft);
    }

    /// Background colour for new text: the secondary colour when the option is on.
    fn text_back_colour(&self) -> Option<Rgba> {
        self.text_background.then_some(self.secondary)
    }

    /// The layout of `text` in `font` at `size`, and the face to draw it with. A font that cannot be read falls
    /// back to the built-in pixel font.
    fn text_layout(&mut self, font: &Option<std::path::PathBuf>, size: i32, text: &str) -> (TextFace, TextBox) {
        if let Some(path) = font.as_deref().filter(|p| crate::fonts::is_bitmap(p)) {
            if let Some(f) = self.fonts.get_bitmap(path) {
                // A bitmap font is scaled by whole blocks, like the built-in pixel font.
                let s = size.clamp(PIXEL_SIZE_MIN, PIXEL_SIZE_MAX);
                let mut starts = vec![0];
                let mut pen = 0;
                for ch in text.chars() {
                    pen += f.advance(ch) * s;
                    starts.push(pen);
                }
                let layout = TextBox { starts, height: (f.ascent + f.descent) * s, ascent: f.ascent * s };
                return (TextFace::Bitmap(f), layout);
            }
        } else if let Some(path) = font {
            if let Some(f) = self.fonts.get(path) {
                let px = size.clamp(OUTLINE_SIZE_MIN, OUTLINE_SIZE_MAX) as f32;
                if let Some(line) = f.horizontal_line_metrics(px) {
                    let mut starts = vec![0];
                    let mut pen = 0.0f32;
                    for ch in text.chars() {
                        pen += f.metrics(ch, px).advance_width;
                        starts.push(pen.round() as i32);
                    }
                    let layout = TextBox {
                        starts,
                        height: (line.ascent - line.descent).ceil() as i32,
                        ascent: line.ascent.ceil() as i32,
                    };
                    return (TextFace::Outline(f), layout);
                }
            }
        }
        (TextFace::Pixel, TextBox::pixel(text, size.clamp(PIXEL_SIZE_MIN, PIXEL_SIZE_MAX)))
    }

    /// Draws the text being typed on the picture from before it started, with its background if any.
    fn redraw_text(&mut self) {
        let Some(mut draft) = self.text_draft.take() else { return };
        let (font, layout) = self.text_layout(&draft.font, draft.size, &draft.text);
        draft.layout = layout;
        draft.at = (draft.anchor.0 - draft.align.offset(draft.layout.width()), draft.anchor.1);
        *self.cel_mut() = draft.base.clone();
        let (ax, ay) = draft.at;
        let (w, h) = (draft.layout.width(), draft.layout.height);
        if let Some(bg) = draft.back {
            for y in ay - 1..=ay + h {
                for x in ax - 1..=ax + w {
                    self.cel_mut().set(x, y, bg);
                }
            }
        }
        let mut pixels = Vec::new();
        let (text, layout) = (&draft.text, &draft.layout);
        paint_text(&font, text, layout, draft.at, draft.size, draft.color, &mut |x, y, c, soft| {
            pixels.push((x, y, c, soft))
        });
        for (x, y, c, soft) in pixels {
            let c = if soft { crate::core::over(self.cel().get(x, y), c) } else { c };
            self.plot(x, y, c);
        }
        self.text_draft = Some(draft);
    }

    /// A sample of the text font at the text size, drawn in `colour` on a clear image, for the options bar.
    pub(crate) fn text_preview(&mut self, sample: &str, colour: Rgba) -> Image {
        let font = self.text_font.clone();
        let (face, layout) = self.text_layout(&font, self.text_size, sample);
        let (w, h) = (layout.width().clamp(1, 512), layout.height.clamp(1, 256));
        let mut img = Image::new(w as usize, h as usize);
        paint_text(&face, sample, &layout, (0, 0), self.text_size, colour, &mut |x, y, c, soft| {
            let c = if soft { crate::core::over(img.get(x, y), c) } else { c };
            img.set(x, y, c);
        });
        img
    }

    /// Applies the current font, size and background to the text being typed, and redraws it.
    pub(crate) fn restyle_text(&mut self) {
        let back = self.text_back_colour();
        let align = self.text_align;
        if let Some(draft) = self.text_draft.as_mut() {
            draft.align = align;
            draft.size = self.text_size;
            draft.font = self.text_font.clone();
            draft.back = back;
        }
        self.redraw_text();
    }

    /// Adds a typed character at the caret, which then moves past it.
    pub(crate) fn text_type(&mut self, ch: char) {
        let Some(draft) = self.text_draft.as_mut() else { return };
        if draft.text.chars().count() < TEXT_MAX {
            let at = draft.caret.min(draft.text.chars().count());
            let byte = draft.text.char_indices().nth(at).map_or(draft.text.len(), |(i, _)| i);
            draft.text.insert(byte, ch);
            draft.caret = at + 1;
        }
        self.redraw_text();
    }

    /// Removes the character before the caret.
    pub(crate) fn text_backspace(&mut self) {
        if let Some(draft) = self.text_draft.as_mut() {
            if draft.caret > 0 {
                let at = draft.caret - 1;
                let byte = draft.text.char_indices().nth(at).map_or(0, |(i, _)| i);
                draft.text.remove(byte);
                draft.caret = at;
            }
        }
        self.redraw_text();
    }

    /// Removes the character after the caret.
    pub(crate) fn text_delete(&mut self) {
        if let Some(draft) = self.text_draft.as_mut() {
            if draft.caret < draft.text.chars().count() {
                let byte = draft.text.char_indices().nth(draft.caret).map_or(0, |(i, _)| i);
                draft.text.remove(byte);
            }
        }
        self.redraw_text();
    }

    /// Moves the text being typed by `dx`, `dy` pixels before it is placed.
    pub(crate) fn text_move(&mut self, dx: i32, dy: i32) {
        if let Some(draft) = self.text_draft.as_mut() {
            draft.anchor = (draft.anchor.0 + dx, draft.anchor.1 + dy);
        }
        self.redraw_text();
    }

    /// Moves the caret by `dx` characters, staying inside the text.
    pub(crate) fn text_step(&mut self, dx: isize) {
        if let Some(draft) = self.text_draft.as_mut() {
            let n = draft.text.chars().count() as isize;
            draft.caret = (draft.caret as isize + dx).clamp(0, n) as usize;
        }
    }

    /// Moves the caret to the start (`false`) or end (`true`) of the text.
    pub(crate) fn text_jump(&mut self, end: bool) {
        if let Some(draft) = self.text_draft.as_mut() {
            draft.caret = if end { draft.text.chars().count() } else { 0 };
        }
    }

    /// Places the caret at the character nearest to sprite pixel `p`, if `p` is in the text box.
    /// Returns whether `p` was inside the box.
    pub(crate) fn text_click(&mut self, p: (i32, i32)) -> bool {
        let Some(draft) = self.text_draft.as_mut() else { return false };
        if !text_box_hit(draft.at, &draft.layout, p) {
            return false;
        }
        let dx = p.0 - draft.at.0;
        let nearest = (0..draft.layout.starts.len()).min_by_key(|&i| (draft.layout.starts[i] - dx).abs()).unwrap_or(0);
        draft.caret = nearest;
        true
    }

    /// Places the text being typed. Empty text is dropped, as if nothing was typed.
    pub(crate) fn finish_text(&mut self) {
        let Some(draft) = self.text_draft.take() else { return };
        if draft.text.is_empty() {
            *self.cel_mut() = draft.base;
            self.discard_undo_step();
            return;
        }
        let cel = self.cel();
        let pixels: Vec<(i32, i32, Rgba, Rgba)> = cel
            .pixels()
            .zip(draft.base.pixels())
            .enumerate()
            .filter(|(_, (drawn, before))| drawn != before)
            .map(|(i, (drawn, before))| ((i % cel.w) as i32, (i / cel.w) as i32, before, drawn))
            .collect();
        let (frame, layer) = (self.frame, self.layer);
        let placed = PlacedText {
            frame,
            layer,
            at: draft.at,
            anchor: draft.anchor,
            align: draft.align,
            text: draft.text,
            color: draft.color,
            size: draft.size,
            font: draft.font,
            layout: draft.layout,
            back: draft.back,
            pixels,
        };
        self.remember_text(placed);
    }

    /// Keeps a placed text so it can be reopened, forgetting the oldest if there are too many.
    fn remember_text(&mut self, placed: PlacedText) {
        self.placed_texts.push(placed);
        if self.placed_texts.len() > MAX_PLACED_TEXT {
            self.placed_texts.remove(0);
        }
    }

    /// Drops the text being typed and its undo step. A reopened text goes back to how it was placed.
    pub(crate) fn cancel_text(&mut self) {
        let Some(draft) = self.text_draft.take() else { return };
        *self.cel_mut() = draft.base;
        self.discard_undo_step();
        if let Some(orig) = draft.original {
            for &(x, y, _, drawn) in &orig.pixels {
                self.cel_mut().set(x, y, drawn);
            }
            self.remember_text(orig);
        }
    }

    /// Reopens the placed text under sprite pixel `p` for editing. Returns false when no
    /// text is there, or when the picture has changed since the text was placed.
    fn reopen_text(&mut self, p: (i32, i32)) -> bool {
        let (frame, layer) = (self.frame, self.layer);
        let Some(idx) = self
            .placed_texts
            .iter()
            .rposition(|t| t.frame == frame && t.layer == layer && text_box_hit(t.at, &t.layout, p))
        else {
            return false;
        };
        let orig = self.placed_texts.remove(idx);
        let cel = self.cel();
        if !orig.pixels.iter().all(|&(x, y, _, drawn)| cel.get(x, y) == drawn) {
            return false;
        }
        self.push_undo();
        for &(x, y, before, _) in &orig.pixels {
            self.cel_mut().set(x, y, before);
        }
        let base = self.cel().clone();
        let caret = orig.text.chars().count();
        self.text_draft = Some(TextDraft {
            at: orig.at,
            anchor: orig.anchor,
            align: orig.align,
            text: orig.text.clone(),
            caret,
            base,
            color: orig.color,
            size: orig.size,
            font: orig.font.clone(),
            layout: TextBox::default(),
            back: orig.back,
            original: Some(orig),
        });
        self.redraw_text();
        self.text_click(p);
        true
    }

    /// Places the pending curve: it stays as drawn, and can no longer be bent.
    pub(crate) fn finish_curve(&mut self) {
        self.curve = None;
    }

    /// Drops the pending curve and its undo step, so the picture is as it was.
    pub(crate) fn cancel_curve(&mut self) {
        if let Some(draft) = self.curve.take() {
            *self.cel_mut() = draft.base;
            self.discard_undo_step();
        }
    }

    /// Places the pending Bezier curve: it stays as drawn.
    pub(crate) fn finish_bezier(&mut self) {
        self.bezier = None;
    }

    /// Drops the pending Bezier curve and its undo step, so the picture is as it was.
    pub(crate) fn cancel_bezier(&mut self) {
        if let Some(draft) = self.bezier.take() {
            *self.cel_mut() = draft.base;
            self.discard_undo_step();
        }
    }

    /// Adds a soft dab of `c` around `p`: strongest at the centre, fading to nothing
    /// at the edge of a disc that grows with the brush size. Each dab is blended over
    /// what is there, so holding still builds the colour up.
    fn airbrush_at(&mut self, p: (i32, i32), c: Rgba) {
        const FLOW: f64 = 0.08;
        // The radius follows the brush size, which pen pressure can set.
        let r = 2 * self.brush_size_now() + 2;
        for dy in -r..=r {
            for dx in -r..=r {
                let d = ((dx * dx + dy * dy) as f64).sqrt();
                if d > r as f64 {
                    continue;
                }
                let alpha = (c[3] as f64 * (1.0 - d / r as f64) * FLOW).round() as u8;
                if alpha == 0 {
                    continue;
                }
                let src = [c[0], c[1], c[2], alpha];
                for (x, y) in self.mirrored(p.0 + dx, p.1 + dy) {
                    let dst = self.cel().get(x, y);
                    self.plot(x, y, crate::core::over(dst, src));
                }
            }
        }
    }

    /// Scatters dots of `c` at random within a disc around `p`. The disc grows with
    /// the brush size, and so does the number of dots.
    fn spray_at(&mut self, p: (i32, i32), c: Rgba, seed: &mut u32) {
        // The disc follows the brush size, which pen pressure can set.
        let size = self.brush_size_now();
        let r = 3 * size;
        for _ in 0..6 * size * size {
            let dx = (next_rand(seed) % (2 * r as u32 + 1)) as i32 - r;
            let dy = (next_rand(seed) % (2 * r as u32 + 1)) as i32 - r;
            if dx * dx + dy * dy <= r * r {
                self.put(p.0 + dx, p.1 + dy, c);
            }
        }
    }

    /// Paints `c` on the transparent pixels next to the picture's opaque pixels
    /// (including diagonally), so the shapes get a one-pixel outline. The shapes
    /// themselves don't change.
    fn outline_shapes(&mut self, c: Rgba, inner: bool) {
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        let cel = self.cel().clone();
        let mut edge = Vec::new();
        for y in 0..h {
            for x in 0..w {
                // Outer: the empty pixels beside a shape. Inner: the shape's own edge pixels.
                if (cel.get(x, y)[3] != 0) != inner {
                    continue;
                }
                let touches = (-1..=1).any(|dy| {
                    (-1..=1).any(|dx| {
                        let (nx, ny) = (x + dx, y + dy);
                        nx >= 0 && ny >= 0 && nx < w && ny < h && (cel.get(nx, ny)[3] != 0) != inner
                    })
                });
                if touches {
                    edge.push((x, y));
                }
            }
        }
        for (x, y) in edge {
            self.plot(x, y, c);
        }
    }

    /// Draws the outline through `pts` with the brush, closed back to the first
    /// point when `closed` is set. Drawing again over the same pixels is harmless.
    fn draw_outline(&mut self, pts: &[(i32, i32)], closed: bool, c: Rgba) {
        if let [only] = pts {
            self.stamp(only.0, only.1, c);
            return;
        }
        for w in pts.windows(2) {
            for (x, y) in line_points(w[0], w[1]) {
                self.stamp(x, y, c);
            }
        }
        if closed && pts.len() > 2 {
            for (x, y) in line_points(pts[pts.len() - 1], pts[0]) {
                self.stamp(x, y, c);
            }
        }
    }

    /// Shows the polygon in progress: its picture so far plus the outline of its points.
    fn redraw_polygon(&mut self) {
        let Some(draft) = self.polygon.take() else { return };
        *self.cel_mut() = draft.base.clone();
        self.draw_outline(&draft.pts, false, draft.color);
        self.polygon = Some(draft);
    }

    /// Completes the polygonal lasso in progress: the pixels inside its points are selected.
    pub(crate) fn finish_lasso(&mut self) {
        let Some(pts) = self.lasso.take() else { return };
        if pts.len() < 3 {
            self.set_status("A lasso needs at least three points");
            return;
        }
        self.select_lasso(&pts);
        self.set_status(format!("Lasso selected: {} points", pts.len()));
    }

    /// Completes the polygon in progress: closed, and filled when Filled is on.
    pub(crate) fn finish_polygon(&mut self) {
        let Some(draft) = self.polygon.take() else { return };
        *self.cel_mut() = draft.base;
        self.draw_outline(&draft.pts, true, draft.color);
        if self.fill_shapes {
            polygon_fill(&draft.pts, |x, y| self.put(x, y, draft.color));
        }
    }

    /// Drops the polygon in progress, and its undo step, so the picture is as it was.
    pub(crate) fn cancel_polygon(&mut self) {
        if let Some(draft) = self.polygon.take() {
            *self.cel_mut() = draft.base;
            self.discard_undo_step();
        }
    }

    /// Ends a freehand shape: the path closes back to its start, filled when Filled is on.
    fn close_freehand(&mut self, points: &[(i32, i32)], c: Rgba) {
        self.draw_outline(points, true, c);
        if self.fill_shapes {
            polygon_fill(points, |x, y| self.put(x, y, c));
        }
    }

    pub fn canvas_release(&mut self) {
        if self.tool == Tool::Plugin {
            self.plugin_release();
            return;
        }
        if let Some(draft) = self.transform.as_mut() {
            draft.grab = None;
        }
        let freehand = match &self.drag {
            Some(Drag::Freehand { points, color, .. }) => Some((points.clone(), *color)),
            _ => None,
        };
        if let Some((points, color)) = freehand {
            self.close_freehand(&points, color);
        }
        if let Some(Drag::Paint { last, .. }) = self.drag {
            self.last_paint = Some(last);
        }
        if let Some(Drag::Pick { .. }) = self.drag {
            if self.tool == Tool::Picker {
                self.set_status("Colour picked");
            }
        }
        if let Some(Drag::Slice(SliceDrag::New { start, end })) = self.drag {
            self.slice_sel = self.doc.add_slice(rect_between(start, end));
        }
        if matches!(self.drag, Some(Drag::Slice(_))) {
            // A slice step that changed nothing leaves no undo step behind.
            self.drop_undo_if_no_slice_change();
        }
        self.drag = None;
    }

    /// Slice tool press. A corner of the selected slice resizes it; a slice under the pointer is selected
    /// and dragged, and a double-click opens its properties; anywhere else starts a new slice.
    fn slice_press(&mut self, p: (i32, i32), button: usize, double: bool) {
        if button != 0 {
            return;
        }
        // The corner handle is a few screen pixels across, so a small slice's middle is not mistaken for it.
        let tol = ((3.0 / self.zoom).ceil() as i32).max(1);
        if let Some(i) = self.slice_selected() {
            let r = self.doc.slices[i].rect;
            let (cx, cy) = (r.x + r.w, r.y + r.h);
            if (p.0 - cx).abs() <= tol && (p.1 - cy).abs() <= tol {
                self.push_undo();
                self.drag = Some(Drag::Slice(SliceDrag::Resize { index: i, anchor: (r.x, r.y) }));
                return;
            }
        }
        match self.doc.slice_at(p) {
            Some(i) => {
                self.slice_sel = Some(i);
                if double {
                    self.open_slice_properties(i);
                } else {
                    self.push_undo();
                    self.drag = Some(Drag::Slice(SliceDrag::Move { index: i, last: p }));
                }
            }
            None => {
                self.slice_sel = None;
                self.push_undo();
                self.drag = Some(Drag::Slice(SliceDrag::New { start: p, end: p }));
            }
        }
    }

    /// Moves the pointer of a slice drag to `p`.
    fn slice_drag(&mut self, d: &mut SliceDrag, p: (i32, i32)) {
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        let p = (p.0.clamp(0, w), p.1.clamp(0, h));
        match d {
            SliceDrag::New { end, .. } => *end = p,
            SliceDrag::Move { index, last } => {
                self.doc.move_slice(*index, p.0 - last.0, p.1 - last.1);
                *last = p;
            }
            SliceDrag::Resize { index, anchor } => {
                self.doc.resize_slice(*index, rect_between(*anchor, p));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Cmd;

    fn input() -> Input {
        Input::default()
    }

    #[test]
    fn the_slice_tool_draws_moves_and_resizes_a_slice() {
        let mut app = App::new();
        app.tool = Tool::Slice;
        app.zoom = 1.0;
        app.canvas_press(0, (2, 2), (0, 0), &input());
        app.canvas_drag((8, 6), (0, 0), false);
        app.canvas_release();
        assert_eq!(app.doc.slices.len(), 1);
        assert_eq!(app.doc.slices[0].rect, IRect::new(2, 2, 6, 4));
        assert_eq!(app.slice_selected(), Some(0));
        // Drag from inside to move it right and down.
        app.canvas_press(0, (4, 3), (0, 0), &input());
        app.canvas_drag((6, 4), (0, 0), false);
        app.canvas_release();
        assert_eq!(app.doc.slices[0].rect, IRect::new(4, 3, 6, 4));
        // Drag from the bottom-right corner to resize it.
        app.canvas_press(0, (10, 7), (0, 0), &input());
        app.canvas_drag((12, 9), (0, 0), false);
        app.canvas_release();
        assert_eq!(app.doc.slices[0].rect, IRect::new(4, 3, 8, 6));
        assert_eq!(app.doc.slices.len(), 1, "a corner press resizes rather than starting another slice");
    }

    #[test]
    fn a_slice_step_that_changes_nothing_leaves_no_undo_step() {
        let mut app = App::new();
        app.tool = Tool::Slice;
        app.zoom = 1.0;
        app.canvas_press(0, (2, 2), (0, 0), &input());
        app.canvas_drag((8, 6), (0, 0), false);
        app.canvas_release();
        let steps = app.undo_steps();
        // A press on the empty sprite with no drag makes no slice and no undo step.
        app.canvas_press(0, (20, 20), (0, 0), &input());
        app.canvas_release();
        assert_eq!(app.undo_steps(), steps);
        // A click on a slice selects it, and leaves nothing to undo either.
        app.canvas_press(0, (3, 3), (0, 0), &input());
        app.canvas_release();
        assert_eq!(app.undo_steps(), steps);
        assert_eq!(app.slice_selected(), Some(0));
    }

    #[test]
    fn a_double_click_on_a_slice_opens_its_properties() {
        let mut app = App::new();
        app.tool = Tool::Slice;
        app.zoom = 1.0;
        app.doc.add_slice(IRect::new(1, 1, 3, 3));
        let mut inp = input();
        inp.double = true;
        app.canvas_press(0, (2, 2), (0, 0), &inp);
        assert!(matches!(app.modal, Some(ref m) if m.kind == crate::app::ModalKind::SliceProperties(0)));
    }

    #[test]
    fn a_set_button_shows_the_tool_last_used_from_it() {
        let mut shown: Vec<Tool> = Tool::GROUPS.iter().map(|g| g[0]).collect();
        Tool::remember(&mut shown, Tool::Airbrush);
        let paint = Tool::GROUPS.iter().position(|g| g.contains(&Tool::Pencil)).unwrap();
        assert_eq!(shown[paint], Tool::Airbrush);
        Tool::remember(&mut shown, Tool::Select);
        assert_eq!(shown[paint], Tool::Airbrush, "other sets are left alone");
    }

    #[test]
    fn tool_groups_list_every_tool_once_and_keys_are_unique() {
        let flat: Vec<Tool> = Tool::GROUPS.iter().flat_map(|g| g.iter().copied()).collect();
        assert_eq!(flat, Tool::ALL.to_vec(), "ALL follows the groups");
        let mut keys: Vec<&str> = Tool::ALL.iter().map(|t| t.key()).filter(|k| !k.is_empty()).collect();
        let with_key = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), with_key, "each key is used by one tool");
    }

    #[test]
    fn repeat_cells_copy_each_stroke_into_every_cell() {
        let mut app = sketch_app();
        app.doc = crate::doc::Sprite::new(64, 64);
        app.tool = Tool::Pencil;
        app.repeat_cell = Some((16, 16));
        app.canvas_press(0, (5, 5), (0, 0), &input());
        app.canvas_release();
        for j in 0..4 {
            for i in 0..4 {
                assert_ne!(app.doc.cel(0, 0).get(5 + 16 * i, 5 + 16 * j)[3], 0, "cell {i},{j} has the stroke");
            }
        }
        // Off, the stroke stays in one cell.
        app.repeat_cell = None;
        app.canvas_press(0, (40, 40), (0, 0), &input());
        app.canvas_release();
        assert_eq!(app.doc.cel(0, 0).get(56, 40)[3], 0, "no copy when the mode is off");
    }

    #[test]
    fn mirror_and_repeat_cells_mirror_inside_every_cell() {
        let mut app = sketch_app();
        app.doc = crate::doc::Sprite::new(64, 64);
        app.tool = Tool::Pencil;
        app.repeat_cell = Some((16, 16));
        app.mirror_x = true;
        app.canvas_press(0, (5, 5), (0, 0), &input());
        app.canvas_release();
        // Each cell has the stroke at local x 5 and its mirror image at local x 10 (15 - 5), in every cell.
        for k in 0..4 {
            assert_ne!(app.doc.cel(0, 0).get(16 * k + 5, 5)[3], 0, "cell {k}: the stroke");
            assert_ne!(app.doc.cel(0, 0).get(16 * k + 10, 5)[3], 0, "cell {k}: its mirror image");
        }
    }

    #[test]
    fn repeat_cells_copy_lines_and_shapes_too() {
        let mut app = sketch_app();
        app.doc = crate::doc::Sprite::new(64, 64);
        app.tool = Tool::Line;
        app.repeat_cell = Some((16, 16));
        app.canvas_press(0, (2, 2), (0, 0), &input());
        app.canvas_drag((6, 2), (0, 0), false);
        app.canvas_release();
        assert_ne!(app.doc.cel(0, 0).get(18, 2)[3], 0, "the line's copy in the next cell");
        assert_ne!(app.doc.cel(0, 0).get(50, 2)[3], 0, "and in the cell after that");
    }

    #[test]
    fn pen_pressure_sets_the_spray_and_airbrush_size() {
        let mut app = sketch_app();
        app.brush = 4;
        app.pressure_size = true;
        app.pen_pressure = 0.5;
        // Half the pressure makes a brush of 2, so the spray's disc is 6 pixels across its radius.
        app.tool = Tool::Spray;
        app.canvas_press(0, (10, 10), (0, 0), &input());
        app.canvas_release();
        let painted =
            (0..24).flat_map(|y| (0..24).map(move |x| (x, y))).filter(|&(x, y)| app.doc.cel(0, 0).get(x, y)[3] != 0);
        let far = painted.clone().filter(|&(x, y)| (x - 10).pow(2) + (y - 10).pow(2) > 36).count();
        assert!(painted.count() > 0 && far == 0, "no dot lands outside the pressed size");
        // With pressure off the spray is the full brush size, so its dots can go further out.
        app.pressure_size = false;
        for y in 0..24 {
            for x in 0..24 {
                app.doc.cel_mut(0, 0).set(x, y, CLEAR);
            }
        }
        app.canvas_press(0, (10, 10), (0, 0), &input());
        app.canvas_release();
        let reach = (0..24)
            .flat_map(|y| (0..24).map(move |x| (x, y)))
            .filter(|&(x, y)| app.doc.cel(0, 0).get(x, y)[3] != 0)
            .filter(|&(x, y)| (x - 10).pow(2) + (y - 10).pow(2) > 36)
            .count();
        assert!(reach > 0, "the full size reaches past the pressed size");
    }

    #[test]
    fn spray_scatters_dots_within_its_radius() {
        let mut app = sketch_app();
        app.tool = Tool::Spray;
        let inp = input();
        app.canvas_press(0, (6, 6), (0, 0), &inp);
        for _ in 0..5 {
            app.canvas_drag((6, 6), (0, 0), false);
        }
        app.canvas_release();
        let cel = app.doc.cel(0, 0);
        let mut marks = 0;
        for y in 0..12 {
            for x in 0..12 {
                if cel.get(x, y) != CLEAR {
                    marks += 1;
                    assert!((x - 6).pow(2) + (y - 6).pow(2) <= 9, "({x}, {y}) is outside the spray radius");
                }
            }
        }
        assert!(marks > 0, "the spray leaves dots");
    }

    #[test]
    fn gradient_runs_from_primary_to_secondary_along_the_drag() {
        let mut app = sketch_app();
        app.tool = Tool::Gradient;
        app.primary = [255, 0, 0, 255];
        app.secondary = [0, 0, 255, 255];
        let inp = input();
        app.canvas_press(0, (0, 0), (0, 0), &inp);
        app.canvas_drag((10, 0), (0, 0), false);
        app.canvas_release();
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(0, 3), [255, 0, 0, 255]);
        assert_eq!(cel.get(10, 3), [0, 0, 255, 255]);
        assert_eq!(cel.get(5, 3), [128, 0, 128, 255], "halfway is the mix");
    }

    #[test]
    fn outline_rings_the_shapes_without_changing_them() {
        let mut app = sketch_app();
        app.tool = Tool::Outline;
        app.primary = [7, 7, 7, 255];
        for y in 2..4 {
            for x in 2..4 {
                app.doc.cel_mut(0, 0).set(x, y, [1, 2, 3, 255]);
            }
        }
        app.canvas_press(0, (0, 0), (0, 0), &input());
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(1, 1), [7, 7, 7, 255], "diagonal neighbour is outlined");
        assert_eq!(cel.get(4, 3), [7, 7, 7, 255], "side neighbour is outlined");
        assert_eq!(cel.get(2, 2), [1, 2, 3, 255], "the shape is untouched");
        assert_eq!(cel.get(0, 0), CLEAR, "far pixels stay clear");
    }

    #[test]
    fn airbrush_is_strongest_in_the_middle_and_builds_up_while_held() {
        let mut app = sketch_app();
        app.tool = Tool::Airbrush;
        let inp = input();
        app.canvas_press(0, (6, 6), (0, 0), &inp);
        let once = app.doc.cel(0, 0).get(6, 6)[3];
        for _ in 0..9 {
            app.canvas_drag((6, 6), (0, 0), false);
        }
        app.canvas_release();
        let cel = app.doc.cel(0, 0);
        let centre = cel.get(6, 6)[3];
        assert!(once > 0 && once < 255, "one dab is partial");
        assert!(centre > once, "holding still builds the colour up");
        assert!(cel.get(9, 6)[3] < centre, "the edge is softer than the centre");
        assert_eq!(cel.get(0, 0)[3], 0, "far pixels stay clear");
    }

    #[test]
    fn zoom_tool_zooms_in_on_click_and_out_on_right_click() {
        let mut app = sketch_app();
        app.tool = Tool::Zoom;
        let before = app.zoom;
        app.canvas_press(0, (0, 0), (0, 0), &input());
        assert!(app.zoom > before, "left click zooms in");
        let zoomed = app.zoom;
        app.canvas_press(1, (0, 0), (0, 0), &input());
        assert!(app.zoom < zoomed, "right click zooms out");
    }

    #[test]
    fn blur_softens_the_pixel_under_the_brush() {
        let mut app = sketch_app();
        app.tool = Tool::Blur;
        app.doc.cel_mut(0, 0).set(6, 6, [9, 9, 9, 255]);
        app.canvas_press(0, (6, 6), (0, 0), &input());
        let a = app.doc.cel(0, 0).get(6, 6)[3];
        assert!(a > 0 && a < 255, "the pixel spreads into its neighbours");
    }

    #[test]
    fn jumble_moves_colours_without_adding_or_losing_any() {
        let mut app = sketch_app();
        app.tool = Tool::Jumble;
        app.doc.cel_mut(0, 0).set(5, 5, [255, 0, 0, 255]);
        app.doc.cel_mut(0, 0).set(6, 5, [0, 0, 255, 255]);
        let opaque = |app: &App| app.doc.cel(0, 0).pixels().filter(|c| c[3] != 0).count();
        assert_eq!(opaque(&app), 2);
        app.canvas_press(0, (5, 5), (0, 0), &input());
        assert_eq!(opaque(&app), 2, "no pixels are added or lost");
        let cel = app.doc.cel(0, 0);
        assert!(cel.to_pixels().contains(&[255, 0, 0, 255]) && cel.to_pixels().contains(&[0, 0, 255, 255]));
    }

    #[test]
    fn curve_bends_between_its_ends_and_is_placed_with_enter() {
        let mut app = sketch_app();
        app.tool = Tool::Curve;
        app.primary = [4, 4, 4, 255];
        let inp = input();
        app.canvas_press(0, (1, 1), (0, 0), &inp);
        app.canvas_drag((9, 1), (0, 0), false);
        app.canvas_release();
        app.canvas_press(0, (5, 9), (0, 0), &inp);
        app.canvas_drag((5, 9), (0, 0), false);
        app.canvas_release();
        assert!(app.curve.is_some(), "still pending until Enter");
        app.finish_curve();
        assert!(app.curve.is_none());
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(1, 1), app.primary);
        assert_eq!(cel.get(9, 1), app.primary);
        assert_eq!(cel.get(5, 5), app.primary, "the bent curve passes through the middle");
        assert_eq!(cel.get(5, 1), CLEAR, "and not along the old straight line");
    }

    #[test]
    fn brush_dab_at_full_hardness_and_opacity_is_the_primary_colour() {
        let mut app = sketch_app();
        app.tool = Tool::Brush;
        app.brush = 3;
        app.primary = [9, 9, 9, 255];
        app.canvas_press(0, (6, 6), (0, 0), &input());
        app.canvas_release();
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(6, 6), app.primary);
        assert_eq!(cel.get(7, 6), app.primary, "the flat nib reaches one pixel to the side");
        assert_eq!(cel.get(6, 8), CLEAR, "and not as far down");
    }

    #[test]
    fn brush_hardness_zero_fades_the_edge_of_the_dab() {
        let mut app = sketch_app();
        app.tool = Tool::Brush;
        app.brush = 5;
        app.brush_hardness = 0;
        app.primary = [9, 9, 9, 255];
        app.canvas_press(0, (6, 6), (0, 0), &input());
        app.canvas_release();
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(6, 6), app.primary, "the centre is still solid");
        let edge = cel.get(7, 6)[3];
        assert!(edge > 0 && edge < 255, "the pixel beside it is part way: {edge}");
    }

    #[test]
    fn brush_opacity_lays_down_only_part_of_the_colour() {
        let mut app = sketch_app();
        app.tool = Tool::Brush;
        app.brush_opacity = 50;
        app.primary = [9, 9, 9, 255];
        app.canvas_press(0, (6, 6), (0, 0), &input());
        app.canvas_release();
        assert_eq!(app.doc.cel(0, 0).get(6, 6), [9, 9, 9, 128]);
    }

    #[test]
    fn brush_spacing_puts_dabs_a_set_distance_apart_along_a_stroke() {
        let mut app = sketch_app();
        app.tool = Tool::Brush;
        app.brush_spacing = 300;
        app.primary = [9, 9, 9, 255];
        let inp = input();
        app.canvas_press(0, (0, 5), (0, 0), &inp);
        app.canvas_drag((11, 5), (0, 0), false);
        app.canvas_release();
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(0, 5), app.primary, "a dab where the stroke starts");
        assert_eq!(cel.get(3, 5), app.primary);
        assert_eq!(cel.get(6, 5), app.primary);
        assert_eq!(cel.get(1, 5), CLEAR, "no dab between them");
        assert_eq!(cel.get(2, 5), CLEAR);
    }

    #[test]
    fn brush_angle_turns_the_long_side_of_the_nib() {
        let dab = |angle: i32| {
            let mut app = sketch_app();
            app.tool = Tool::Brush;
            app.brush = 7;
            app.brush_angle = angle;
            app.primary = [9, 9, 9, 255];
            app.canvas_press(0, (6, 6), (0, 0), &input());
            app.canvas_release();
            let cel = app.doc.cel(0, 0);
            (cel.get(9, 6)[3] > 0, cel.get(6, 9)[3] > 0)
        };
        assert_eq!(dab(0), (true, false), "flat along the x axis");
        assert_eq!(dab(90), (false, true), "turned to run along the y axis");
    }

    #[test]
    fn a_brush_tip_is_stamped_in_place_of_the_nib() {
        let mut app = sketch_app();
        app.tool = Tool::Brush;
        app.brush_tip = Some(crate::brushes::BrushTip { w: 3, h: 3, alpha: vec![0, 255, 0, 255, 255, 255, 0, 255, 0] });
        app.primary = [9, 9, 9, 255];
        app.canvas_press(0, (6, 6), (0, 0), &input());
        app.canvas_release();
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(6, 5), app.primary, "the plus shape reaches up");
        assert_eq!(cel.get(7, 6), app.primary, "and to the side");
        assert_eq!(cel.get(5, 5), CLEAR, "but not into the corners");
    }

    #[test]
    fn bezier_is_a_straight_line_until_its_control_points_are_placed() {
        let mut app = sketch_app();
        app.tool = Tool::Bezier;
        app.primary = [4, 4, 4, 255];
        let inp = input();
        app.canvas_press(0, (1, 1), (0, 0), &inp);
        app.canvas_drag((9, 1), (0, 0), false);
        app.canvas_release();
        app.finish_bezier();
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(5, 1), app.primary, "the default control points lie on the line");
        assert_eq!(cel.get(5, 5), CLEAR);
    }

    #[test]
    fn bezier_bends_towards_the_control_points_it_is_given() {
        let mut app = sketch_app();
        app.tool = Tool::Bezier;
        app.primary = [4, 4, 4, 255];
        let inp = input();
        app.canvas_press(0, (1, 1), (0, 0), &inp);
        app.canvas_drag((9, 1), (0, 0), false);
        app.canvas_release();
        app.canvas_press(0, (3, 9), (0, 0), &inp);
        app.canvas_release();
        app.canvas_press(0, (7, 9), (0, 0), &inp);
        app.canvas_release();
        assert!(app.bezier.is_some(), "still pending until Enter");
        app.finish_bezier();
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(5, 7), app.primary, "the middle of the curve is pulled down");
        assert_eq!(cel.get(5, 1), CLEAR, "and not along the straight line");
    }

    #[test]
    fn smudge_drags_the_colour_under_the_press_into_the_pixels_it_passes() {
        let mut app = sketch_app();
        app.tool = Tool::Smudge;
        app.cel_mut().set(2, 2, [255, 0, 0, 255]);
        let inp = input();
        app.canvas_press(0, (2, 2), (0, 0), &inp);
        app.canvas_drag((4, 2), (0, 0), false);
        app.canvas_release();
        let cel = app.doc.cel(0, 0);
        let moved = cel.get(3, 2);
        assert!(moved[0] > 0 && moved[3] > 0, "red is carried into the next pixel");
        assert_eq!(moved[1], 0, "and no other colour appears");
        assert!(cel.get(4, 2)[0] > 0, "and on along the drag");
    }

    #[test]
    fn shading_lightens_with_the_left_button_and_darkens_with_the_right() {
        let mut app = sketch_app();
        app.tool = Tool::Shading;
        app.cel_mut().set(1, 6, [100, 100, 100, 255]);
        app.cel_mut().set(6, 6, [100, 100, 100, 255]);
        let inp = input();
        app.canvas_press(0, (1, 6), (0, 0), &inp);
        app.canvas_release();
        app.canvas_press(1, (6, 6), (0, 0), &inp);
        app.canvas_release();
        let cel = app.doc.cel(0, 0);
        assert!(cel.get(1, 6)[0] > 100, "lightened");
        assert!(cel.get(6, 6)[0] < 100, "darkened");
        assert_eq!(cel.get(1, 6)[3], 255, "alpha is kept");
    }

    #[test]
    fn colour_replace_paints_only_pixels_that_match_the_colour_under_the_press() {
        let mut app = sketch_app();
        app.tool = Tool::ColourReplace;
        app.primary = [0, 0, 255, 255];
        app.cel_mut().set(2, 6, [255, 0, 0, 255]);
        app.cel_mut().set(3, 6, [255, 0, 0, 255]);
        app.cel_mut().set(4, 6, [0, 255, 0, 255]);
        let inp = input();
        app.canvas_press(0, (2, 6), (0, 0), &inp);
        app.canvas_drag((4, 6), (0, 0), false);
        app.canvas_release();
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(2, 6), app.primary);
        assert_eq!(cel.get(3, 6), app.primary, "the drag reaches the next red pixel");
        assert_eq!(cel.get(4, 6), [0, 255, 0, 255], "other colours are left alone");
    }

    #[test]
    fn text_tool_types_pixel_letters_until_enter() {
        let mut app = sketch_app();
        app.tool = Tool::Text;
        app.primary = [5, 5, 5, 255];
        app.canvas_press(0, (1, 1), (0, 0), &input());
        let mut typed = input();
        typed.chars = vec!['H'];
        app.handle_keys(&typed);
        assert!(app.text_draft.is_some(), "still typing");
        assert_eq!(app.doc.cel(0, 0).get(1, 1), app.primary, "the H has a stem");
        assert_eq!(app.doc.cel(0, 0).get(2, 1), CLEAR, "and a gap beside it");
        let mut enter = input();
        enter.keys = vec![crate::platform::Key::Enter];
        app.handle_keys(&enter);
        assert!(app.text_draft.is_none());
        assert_eq!(app.doc.cel(0, 0).get(1, 1), app.primary, "the text is placed");
    }

    fn type_text(app: &mut App, s: &str) {
        let mut typed = input();
        typed.chars = s.chars().collect();
        app.handle_keys(&typed);
    }

    #[test]
    fn text_alignment_sets_where_the_text_sits_on_the_click() {
        use crate::tools::TextAlign;
        // The box is two letters and the gap after each: 12 pixels.
        for (align, left) in [(TextAlign::Left, 20), (TextAlign::Centre, 20 - 6), (TextAlign::Right, 20 - 12)] {
            let mut app = sketch_app();
            app.tool = Tool::Text;
            app.text_align = align;
            app.canvas_press(0, (20, 2), (0, 0), &input());
            type_text(&mut app, "HI");
            let draft = app.text_draft.as_ref().unwrap();
            assert_eq!(draft.layout.width(), 12);
            assert_eq!(draft.at, (left, 2), "{} alignment", align.name());
        }
    }

    #[test]
    fn changing_the_alignment_moves_the_text_being_typed() {
        use crate::tools::TextAlign;
        let mut app = sketch_app();
        app.tool = Tool::Text;
        app.canvas_press(0, (20, 2), (0, 0), &input());
        type_text(&mut app, "HI");
        app.run(Cmd::SetTextAlign(TextAlign::Right));
        assert_eq!(app.text_draft.as_ref().unwrap().at, (8, 2), "the box now ends at the click");
        assert_eq!(app.doc.cel(0, 0).get(8, 2), app.primary, "the H's stem is redrawn there");
        assert_eq!(app.doc.cel(0, 0).get(20, 2), CLEAR, "and the old place is cleared");
    }

    #[test]
    fn alt_and_the_arrow_keys_move_the_text_before_it_is_placed() {
        use crate::platform::Key;
        let mut app = sketch_app();
        app.tool = Tool::Text;
        app.canvas_press(0, (1, 1), (0, 0), &input());
        type_text(&mut app, "H");
        let mut nudge = input();
        nudge.alt = true;
        nudge.keys = vec![Key::Right, Key::Right, Key::Down];
        app.handle_keys(&nudge);
        assert_eq!(app.text_draft.as_ref().unwrap().at, (3, 2));
        assert_eq!(app.doc.cel(0, 0).get(1, 1), CLEAR, "the old place is cleared");
        assert_eq!(app.doc.cel(0, 0).get(3, 2), app.primary, "the H is drawn at the new place");
        assert_eq!(app.text_draft.as_ref().unwrap().caret, 1, "the caret stays where it was");
    }

    #[test]
    fn the_font_preview_is_the_sample_in_the_chosen_font_and_size() {
        let mut app = sketch_app();
        let ink = [200, 200, 200, 255];
        let one = app.text_preview("H", ink);
        assert_eq!((one.w, one.h), (6, 7), "one pixel-font letter and its gap");
        assert_eq!(one.get(0, 0), ink, "the H's stem");
        assert_eq!(one.get(1, 0)[3], 0);
        app.text_size = 2;
        let two = app.text_preview("H", ink);
        assert_eq!((two.w, two.h), (12, 14), "twice the size");
        assert_eq!(two.get(1, 1), ink, "each font pixel is a 2 by 2 block");
        assert_eq!(app.doc.cel(0, 0).pixels().filter(|p| p[3] > 0).count(), 0, "the canvas is not drawn on");
    }

    #[test]
    fn text_in_a_bitmap_font_is_drawn_from_its_glyphs() {
        let dir = std::env::temp_dir().join(format!("sprixel-bdf-text-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Tiny.bdf");
        std::fs::write(&path, crate::fonts::tests::TINY_BDF).unwrap();
        let mut app = sketch_app();
        app.tool = Tool::Text;
        app.text_font = Some(path);
        app.canvas_press(0, (1, 1), (0, 0), &input());
        type_text(&mut app, "AA");
        let cel = app.doc.cel(0, 0);
        // The A's point is the middle of its top row; its baseline is 5 rows down.
        assert_eq!(cel.get(2, 1), app.primary);
        assert_eq!(cel.get(1, 1), CLEAR);
        assert_eq!(cel.get(1, 2), app.primary, "the A's left side");
        assert_eq!(cel.get(7, 1), app.primary, "the second A starts one advance (5) further on");
        assert_eq!(app.text_draft.as_ref().unwrap().layout.width(), 10);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_held_pen_barrel_button_does_what_preferences_say() {
        use crate::platform::PenInput;
        use crate::tools::ButtonAction;
        let mut app = sketch_app();
        app.tool = Tool::Pencil;
        app.cel_mut().set(4, 4, [9, 8, 7, 255]);
        let barrel = Input { pen: Some(PenInput { barrel: true, ..Default::default() }), ..Default::default() };
        // Unset, the barrel changes nothing: the tip paints.
        app.canvas_press(0, (1, 1), (0, 0), &barrel);
        app.canvas_release();
        assert_ne!(app.doc.cel(0, 0).get(1, 1), CLEAR);
        // Pick takes the colour under the tip, as the primary colour.
        app.pen_barrel = Some(ButtonAction::Pick);
        app.canvas_press(0, (4, 4), (0, 0), &barrel);
        app.canvas_release();
        assert_eq!(app.primary, [9, 8, 7, 255]);
        // Nothing neither paints nor picks.
        app.pen_barrel = Some(ButtonAction::Nothing);
        app.canvas_press(0, (2, 2), (0, 0), &barrel);
        assert!(app.drag.is_none());
        assert_eq!(app.doc.cel(0, 0).get(2, 2), CLEAR);

        // The second barrel button uses its own mapping.
        let barrel2 = Input { pen: Some(PenInput { barrel2: true, ..Default::default() }), ..Default::default() };
        app.pen_barrel = Some(ButtonAction::Nothing);
        app.pen_barrel2 = Some(ButtonAction::Pick);
        app.canvas_press(0, (4, 4), (0, 0), &barrel2);
        assert_eq!(app.primary, [9, 8, 7, 255]);
    }

    #[test]
    fn the_side_buttons_do_what_preferences_say() {
        use crate::tools::ButtonAction;
        let mut app = sketch_app();
        app.tool = Tool::Pencil;
        app.cel_mut().set(4, 4, [9, 8, 7, 255]);
        // Nothing by default: a side button neither paints nor pans.
        app.canvas_press(3, (1, 1), (0, 0), &input());
        assert!(app.drag.is_none());
        assert_eq!(app.doc.cel(0, 0).get(1, 1), CLEAR);
        // Back picks the colour under it as the primary colour.
        app.back_button = ButtonAction::Pick;
        app.canvas_press(3, (4, 4), (0, 0), &input());
        app.canvas_release();
        assert_eq!(app.primary, [9, 8, 7, 255]);
        // Forward erases for as long as it is held.
        app.forward_button = ButtonAction::Erase;
        app.canvas_press(4, (4, 4), (0, 0), &input());
        app.canvas_release();
        assert_eq!(app.doc.cel(0, 0).get(4, 4), CLEAR);
        // Forward set to pan drags the canvas, as the middle button does.
        app.forward_button = ButtonAction::Pan;
        app.canvas_press(4, (1, 1), (0, 0), &input());
        assert!(matches!(app.drag, Some(Drag::Pan { button: 4, .. })));
    }

    #[test]
    fn the_right_and_middle_buttons_do_what_preferences_say() {
        use crate::tools::ButtonAction;
        let mut app = sketch_app();
        app.tool = Tool::Pencil;
        app.cel_mut().set(4, 4, [9, 8, 7, 255]);
        // The right button picks the colour under it as the primary colour.
        app.right_button = ButtonAction::Pick;
        app.canvas_press(1, (4, 4), (0, 0), &input());
        app.canvas_release();
        assert_eq!(app.primary, [9, 8, 7, 255]);
        // Or erases, for as long as it is held.
        app.right_button = ButtonAction::Erase;
        app.canvas_press(1, (4, 4), (0, 0), &input());
        app.canvas_release();
        assert_eq!(app.doc.cel(0, 0).get(4, 4), CLEAR);
        // A middle button set to nothing neither pans nor paints.
        app.middle_button = ButtonAction::Nothing;
        app.canvas_press(2, (1, 1), (0, 0), &input());
        assert!(app.drag.is_none());
        assert_eq!(app.doc.cel(0, 0).get(1, 1), CLEAR);
        app.middle_button = ButtonAction::Pan;
        app.canvas_press(2, (1, 1), (0, 0), &input());
        assert!(matches!(app.drag, Some(Drag::Pan { .. })), "panning is the default");
    }

    #[test]
    fn tab_hides_everything_and_shift_tab_goes_back_a_tool() {
        use crate::platform::Key;
        let mut app = sketch_app();
        app.run(Cmd::SetTool(Tool::Pencil));
        app.run(Cmd::SetTool(Tool::Fill));
        let mut tab = input();
        tab.keys = vec![Key::Tab];
        app.handle_keys(&tab);
        assert!(app.canvas_only);
        app.handle_keys(&tab);
        assert!(!app.canvas_only, "Tab again brings everything back");
        let mut back = input();
        back.shift = true;
        back.keys = vec![Key::Tab];
        app.handle_keys(&back);
        assert_eq!(app.tool, Tool::Pencil);
        app.handle_keys(&back);
        assert_eq!(app.tool, Tool::Fill, "pressing it again swaps back");
        assert_eq!(app.recent_tools.first(), Some(&Tool::Pencil));
        // Typing text keeps Tab for itself.
        app.run(Cmd::SetTool(Tool::Text));
        app.canvas_press(0, (1, 1), (0, 0), &input());
        app.handle_keys(&tab);
        assert!(!app.canvas_only);
    }

    #[test]
    fn quick_preview_plays_while_its_key_is_held() {
        let mut app = sketch_app();
        app.start_page = false;
        app.doc.new_frame_after(0);
        app.doc.frames[0].duration = 100;
        app.doc.frames[1].duration = 50;
        let mut held = input();
        held.preview_key = true;
        app.handle_keys(&held);
        assert_eq!(app.quick_preview.as_ref().map(|q| q.frame), Some(0));
        app.tick(120.0);
        assert_eq!(app.quick_preview.as_ref().map(|q| q.frame), Some(1));
        app.tick(40.0);
        assert_eq!(app.quick_preview.as_ref().map(|q| q.frame), Some(0), "it loops after the last frame");
        app.handle_keys(&input());
        assert!(app.quick_preview.is_none(), "letting go stops it");
        app.modal = Some(crate::app::Modal::new(crate::app::ModalKind::GridSize, vec!["8".into()]));
        app.handle_keys(&held);
        assert!(app.quick_preview.is_none(), "not while a dialog is open");
    }

    #[test]
    fn text_caret_inserts_and_deletes_where_it_is() {
        let mut app = sketch_app();
        app.tool = Tool::Text;
        app.primary = [5, 5, 5, 255];
        app.canvas_press(0, (1, 1), (0, 0), &input());
        app.text_type('A');
        app.text_type('C');
        app.text_step(-1);
        app.text_type('B');
        assert_eq!(app.text_draft.as_ref().map(|d| d.text.clone()).as_deref(), Some("ABC"));
        assert_eq!(app.text_draft.as_ref().map(|d| d.caret), Some(2), "caret after the B");
        app.text_delete();
        assert_eq!(app.text_draft.as_ref().map(|d| d.text.clone()).as_deref(), Some("AB"));
        app.text_jump(false);
        app.text_backspace();
        assert_eq!(app.text_draft.as_ref().map(|d| d.text.clone()).as_deref(), Some("AB"), "nothing before 0");
        app.text_jump(true);
        assert_eq!(app.text_draft.as_ref().map(|d| d.caret), Some(2));
    }

    #[test]
    fn clicking_inside_the_text_box_moves_the_caret() {
        let mut app = sketch_app();
        app.tool = Tool::Text;
        app.canvas_press(0, (1, 1), (0, 0), &input());
        app.text_type('A');
        app.text_type('B');
        app.text_type('C');
        app.canvas_press(0, (7, 3), (0, 0), &input());
        assert_eq!(app.text_draft.as_ref().map(|d| d.caret), Some(1), "one step in from the start");
        assert_eq!(app.text_draft.as_ref().map(|d| d.at), Some((1, 1)), "a click in the box starts nothing new");
    }

    #[test]
    fn clicking_placed_text_reopens_it_for_editing() {
        let mut app = sketch_app();
        app.tool = Tool::Text;
        app.primary = [5, 5, 5, 255];
        app.canvas_press(0, (1, 1), (0, 0), &input());
        app.text_type('A');
        app.text_type('B');
        app.finish_text();
        assert_eq!(app.placed_texts.len(), 1, "placed text is remembered");
        let undo_before = app.undo_steps();
        app.canvas_press(0, (3, 3), (0, 0), &input());
        let draft = app.text_draft.as_ref().expect("reopened for editing");
        assert_eq!(draft.text, "AB");
        assert!(app.placed_texts.is_empty(), "it is taken back while editing");
        assert_eq!(app.undo_steps(), undo_before + 1, "reopening is undoable");
        app.text_type('C');
        app.finish_text();
        let placed = app.placed_texts.last().expect("placed again");
        assert_eq!(placed.text, "CAB", "the click put the caret before the first letter");
    }

    #[test]
    fn escape_on_a_reopened_text_puts_it_back() {
        let mut app = sketch_app();
        app.tool = Tool::Text;
        app.primary = [5, 5, 5, 255];
        app.canvas_press(0, (1, 1), (0, 0), &input());
        app.text_type('A');
        app.finish_text();
        let placed_pixels = app.placed_texts[0].pixels.clone();
        app.canvas_press(0, (3, 3), (0, 0), &input());
        app.text_type('Z');
        let mut esc = input();
        esc.keys = vec![crate::platform::Key::Escape];
        app.handle_keys(&esc);
        assert_eq!(app.placed_texts.len(), 1, "the text is still there");
        assert_eq!(app.placed_texts[0].text, "A");
        for (x, y, _, drawn) in placed_pixels {
            assert_eq!(app.doc.cel(0, 0).get(x, y), drawn);
        }
    }

    #[test]
    fn a_placed_text_changed_since_placing_is_not_reopened() {
        let mut app = sketch_app();
        app.tool = Tool::Text;
        app.primary = [5, 5, 5, 255];
        app.canvas_press(0, (1, 1), (0, 0), &input());
        app.text_type('A');
        app.finish_text();
        let (x, y, _, _) = app.placed_texts[0].pixels[0];
        app.doc.cel_mut(0, 0).set(x, y, CLEAR);
        app.canvas_press(0, (2, 2), (0, 0), &input());
        assert!(app.placed_texts.is_empty(), "the stale record is dropped");
        assert_eq!(app.text_draft.as_ref().map(|d| d.text.len()), Some(0), "a new text starts instead");
    }

    #[test]
    fn text_scale_draws_blocks_of_pixels() {
        let mut app = sketch_app();
        app.tool = Tool::Text;
        app.primary = [5, 5, 5, 255];
        app.text_size = 2;
        app.canvas_press(0, (1, 1), (0, 0), &input());
        app.text_type('H');
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(2, 2), app.primary, "the top-left font pixel covers a 2x2 block");
        assert_eq!(cel.get(3, 1), CLEAR, "the next font column is off");
    }

    #[test]
    fn text_background_fills_the_box_with_the_secondary_colour() {
        let mut app = sketch_app();
        app.tool = Tool::Text;
        app.primary = [5, 5, 5, 255];
        app.secondary = [200, 200, 0, 255];
        app.text_background = true;
        app.canvas_press(0, (2, 2), (0, 0), &input());
        app.text_type('A');
        assert_eq!(app.doc.cel(0, 0).get(1, 1), app.secondary, "the box corner takes the background");
        app.finish_text();
        assert_eq!(app.placed_texts[0].back, Some(app.secondary));
    }

    #[test]
    fn text_in_a_missing_outline_font_falls_back_to_the_pixel_font() {
        let mut app = sketch_app();
        app.tool = Tool::Text;
        app.primary = [5, 5, 5, 255];
        app.text_font = Some(std::path::PathBuf::from("/nonexistent/no-such-font.ttf"));
        app.canvas_press(0, (1, 1), (0, 0), &input());
        app.text_type('A');
        assert_eq!(app.doc.cel(0, 0).get(2, 1), app.primary, "the pixel font draws the A");
    }

    #[test]
    fn outline_text_is_drawn_with_an_installed_font() {
        let mut app = sketch_app();
        // Nothing to check on a machine with no fonts installed.
        let Some(path) = app.fonts.files.first().cloned() else { return };
        app.tool = Tool::Text;
        app.primary = [5, 5, 5, 255];
        app.text_font = Some(path);
        app.text_size = 10;
        app.canvas_press(0, (1, 1), (0, 0), &input());
        app.text_type('H');
        let layout = &app.text_draft.as_ref().expect("still typing").layout;
        assert!(layout.width() > 0 && layout.height > 0, "laid out in the outline font");
        assert!(app.doc.cel(0, 0).pixels().any(|p| p[3] > 0), "some pixels are drawn");
    }

    #[test]
    fn lowercase_letters_have_their_own_pixel_shapes() {
        for c in 'a'..='z' {
            assert_ne!(crate::renderer::text_glyph(c), crate::renderer::bitmap_glyph(c), "{c} is drawn as its capital");
        }
        // 'l' has a stem two columns in from the left; the capital 'L' sits on the left edge.
        let mut app = sketch_app();
        app.tool = Tool::Text;
        app.primary = [5, 5, 5, 255];
        app.canvas_press(0, (1, 1), (0, 0), &input());
        app.text_type('l');
        assert_eq!(app.doc.cel(0, 0).get(3, 2), app.primary, "the lowercase stem");
        assert_eq!(app.doc.cel(0, 0).get(1, 2), CLEAR, "not the capital's left edge");
    }

    #[test]
    fn letters_typed_into_text_are_not_tool_shortcuts() {
        let mut app = sketch_app();
        app.tool = Tool::Text;
        app.canvas_press(0, (1, 1), (0, 0), &input());
        let mut m = input();
        m.keys = vec![crate::platform::Key::M];
        app.handle_keys(&m);
        assert_eq!(app.tool, Tool::Text, "M is not the Rectangular Marquee shortcut while typing");
    }

    #[test]
    fn escape_cancels_typed_text_and_its_undo_step() {
        let mut app = sketch_app();
        app.tool = Tool::Text;
        let before = app.doc.cel(0, 0).to_pixels();
        let undo_steps = app.undo_steps();
        app.canvas_press(0, (1, 1), (0, 0), &input());
        let mut typed = input();
        typed.chars = vec!['A'];
        app.handle_keys(&typed);
        let mut esc = input();
        esc.keys = vec![crate::platform::Key::Escape];
        app.handle_keys(&esc);
        assert!(app.text_draft.is_none());
        assert_eq!(app.doc.cel(0, 0).to_pixels(), before);
        assert_eq!(app.undo_steps(), undo_steps);
    }

    #[test]
    fn filled_shape_tools_fill_without_the_filled_option() {
        let mut app = sketch_app();
        app.tool = Tool::FilledRectangle;
        app.fill_shapes = false;
        let inp = input();
        app.canvas_press(0, (2, 2), (0, 0), &inp);
        app.canvas_drag((8, 8), (0, 0), false);
        app.canvas_release();
        assert_eq!(app.doc.cel(0, 0).get(5, 5), app.primary, "the inside is filled");
    }

    fn sketch_app() -> App {
        let mut app = App::new();
        app.doc = crate::doc::Sprite::new(12, 12);
        app.layer = 0;
        app.frame = 0;
        app
    }

    #[test]
    fn polygon_clicks_build_a_closed_outline() {
        let mut app = sketch_app();
        app.tool = Tool::Polygon;
        let inp = input();
        for p in [(1, 1), (9, 1), (9, 9), (1, 9)] {
            app.canvas_press(0, p, (0, 0), &inp);
        }
        assert!(app.polygon.is_some(), "still drawing until it is closed");
        app.canvas_press(0, (1, 1), (0, 0), &inp);
        assert!(app.polygon.is_none());
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(5, 1), app.primary, "top edge");
        assert_eq!(cel.get(1, 5), app.primary, "closing edge back to the first point");
        assert_eq!(cel.get(5, 5), CLEAR, "not filled unless Filled is on");
    }

    #[test]
    fn polygon_fills_when_asked_and_a_double_click_finishes() {
        let mut app = sketch_app();
        app.tool = Tool::Polygon;
        app.fill_shapes = true;
        let inp = input();
        for p in [(1, 1), (9, 1), (5, 9)] {
            app.canvas_press(0, p, (0, 0), &inp);
        }
        let mut double = input();
        double.double = true;
        app.canvas_press(0, (5, 9), (0, 0), &double);
        assert!(app.polygon.is_none());
        assert_eq!(app.doc.cel(0, 0).get(5, 4), app.primary, "inside is filled");
        assert_eq!(app.doc.cel(0, 0).get(0, 0), CLEAR, "outside is untouched");
    }

    #[test]
    fn cancelling_a_polygon_restores_the_picture_and_its_undo_step() {
        let mut app = sketch_app();
        app.tool = Tool::Polygon;
        let before = app.doc.cel(0, 0).to_pixels();
        let undo_steps = app.undo_steps();
        let inp = input();
        app.canvas_press(0, (2, 2), (0, 0), &inp);
        app.canvas_press(0, (8, 2), (0, 0), &inp);
        app.cancel_polygon();
        assert!(app.polygon.is_none());
        assert_eq!(app.doc.cel(0, 0).to_pixels(), before);
        assert_eq!(app.undo_steps(), undo_steps);
    }

    #[test]
    fn freehand_closes_back_to_its_start_and_fills_when_asked() {
        let mut app = sketch_app();
        app.tool = Tool::Freehand;
        app.fill_shapes = true;
        let inp = input();
        app.canvas_press(0, (2, 2), (0, 0), &inp);
        for p in [(8, 2), (8, 8), (2, 8)] {
            app.canvas_drag(p, (0, 0), false);
        }
        app.canvas_release();
        assert!(app.drag.is_none());
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(5, 5), app.primary, "filled");
        assert_eq!(cel.get(2, 5), app.primary, "the closing edge back to the start is drawn");
    }

    #[test]
    fn polygon_fill_covers_the_inside_only() {
        let mut inside = Vec::new();
        polygon_fill(&[(0, 0), (6, 0), (0, 6)], |x, y| inside.push((x, y)));
        assert!(inside.contains(&(1, 1)));
        assert!(!inside.contains(&(5, 5)));
        assert!(!inside.contains(&(-1, 0)));
    }

    #[test]
    fn pencil_stroke_is_continuous_and_undoable() {
        let mut app = App::new();
        app.canvas_press(0, (0, 0), (0, 0), &input());
        app.canvas_drag((5, 0), (0, 0), false);
        app.canvas_release();
        for x in 0..=5 {
            assert_eq!(app.cel().get(x, 0), app.primary);
        }
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(3, 0), CLEAR);
    }

    #[test]
    fn rectangle_preview_replaces_previous_drag() {
        let mut app = App::new();
        app.tool = Tool::Rectangle;
        app.canvas_press(0, (2, 2), (0, 0), &input());
        app.canvas_drag((10, 10), (0, 0), false);
        app.canvas_drag((5, 5), (0, 0), false);
        app.canvas_release();
        assert_eq!(app.cel().get(5, 5), app.primary);
        assert_eq!(app.cel().get(10, 10), CLEAR);
        assert_eq!(app.cel().get(3, 3), CLEAR);
    }

    #[test]
    fn pixel_perfect_removes_l_corners() {
        let mut app = App::new();
        app.pixel_perfect = true;
        // (0,0) -> (1,0) -> (1,1) makes an L; the corner (1,0) is dropped.
        app.canvas_press(0, (0, 0), (0, 0), &input());
        app.canvas_drag((1, 0), (0, 0), false);
        app.canvas_drag((1, 1), (0, 0), false);
        app.canvas_release();
        assert_eq!(app.cel().get(1, 0), CLEAR);
        assert_eq!(app.cel().get(1, 1), app.primary);
    }

    #[test]
    fn tiled_strokes_wrap_across_the_sprite() {
        use crate::app::Tiling;
        let mut app = App::new();
        let (w, h) = (app.doc.w as i32, app.doc.h as i32);
        assert_eq!(app.mirrored(-1, 2), vec![(-1, 2)], "without tiling, a stroke off the sprite stays off it");
        app.tiling = Tiling::Horizontal;
        assert_eq!(app.mirrored(-1, 2), vec![(w - 1, 2)]);
        assert_eq!(app.mirrored(w, 2), vec![(0, 2)]);
        assert_eq!(app.mirrored(-1, -1), vec![(w - 1, -1)], "only the width wraps");
        app.tiling = Tiling::Vertical;
        assert_eq!(app.mirrored(2, -1), vec![(2, h - 1)]);
        app.tiling = Tiling::Both;
        assert_eq!(app.mirrored(-1, -1), vec![(w - 1, h - 1)], "a corner wraps to the far corner");
        app.mirror_x = true;
        assert_eq!(app.mirrored(0, 0).len(), 2, "mirror copies still come with the wrapped stroke");
    }

    #[test]
    fn mirror_and_brush_size() {
        let mut app = App::new();
        app.mirror_x = true;
        app.brush = 2;
        app.canvas_press(0, (0, 0), (0, 0), &input());
        app.canvas_release();
        // 2px brush at (0,0) covers (0..=1, 0..=1); mirrored to x 62..=63.
        assert_eq!(app.cel().get(1, 1), app.primary);
        assert_eq!(app.cel().get(62, 0), app.primary);
        assert_eq!(app.cel().get(63, 1), app.primary);
    }

    #[test]
    fn filled_rectangle_and_line_tool() {
        let mut app = App::new();
        app.tool = Tool::Rectangle;
        app.fill_shapes = true;
        app.canvas_press(0, (2, 2), (0, 0), &input());
        app.canvas_drag((5, 5), (0, 0), false);
        app.canvas_release();
        assert_eq!(app.cel().get(3, 4), app.primary);
        app.tool = Tool::Line;
        app.canvas_press(0, (10, 10), (0, 0), &input());
        app.canvas_drag((20, 12), (0, 0), true);
        app.canvas_release();
        assert_eq!(app.cel().get(20, 10), app.primary, "shift snaps to horizontal");
        assert_eq!(app.cel().get(20, 12), CLEAR);
    }

    #[test]
    fn drawing_is_clipped_to_selection() {
        let mut app = App::new();
        app.selection = Some(IRect::new(0, 0, 3, 3));
        app.tool = Tool::Fill;
        app.canvas_press(0, (1, 1), (0, 0), &input());
        assert_eq!(app.cel().get(2, 2), app.primary);
        assert_eq!(app.cel().get(3, 3), CLEAR);
    }

    #[test]
    fn fill_is_not_mirrored() {
        let mut app = sketch_app();
        app.mirror_x = true;
        app.contiguous = true;
        app.tool = Tool::Fill;
        app.primary = [9, 9, 9, 255];
        // A wall down the middle splits the sprite into two regions.
        for y in 0..12 {
            app.cel_mut().set(5, y, [0, 0, 0, 255]);
        }
        app.canvas_press(0, (0, 0), (0, 0), &input());
        app.canvas_release();
        assert_eq!(app.cel().get(0, 0), app.primary, "the left side is filled");
        assert_eq!(app.cel().get(11, 0), CLEAR, "the mirrored side is left alone");
    }

    #[test]
    fn diagonal_fill_crosses_a_corner_only_when_asked() {
        // A wall of pixels on the diagonal: the two sides only touch at its corners.
        let fill_from_top_right = |diagonal: bool| {
            let mut app = sketch_app();
            app.tool = Tool::Fill;
            app.contiguous = true;
            app.fill_diagonal = diagonal;
            app.primary = [9, 9, 9, 255];
            for i in 0..12 {
                app.cel_mut().set(i, i, [0, 0, 0, 255]);
            }
            app.canvas_press(0, (1, 0), (0, 0), &input());
            app.canvas_release();
            app.cel().get(0, 1)
        };
        assert_eq!(fill_from_top_right(false), CLEAR, "four-way fill stops at the corner");
        assert_eq!(fill_from_top_right(true), [9, 9, 9, 255], "eight-way fill crosses it");
    }

    #[test]
    fn dither_density_sets_the_share_of_the_primary_colour() {
        let count_primary = |density: i32| {
            let mut app = sketch_app();
            app.tool = Tool::Dither;
            app.dither = density;
            app.primary = [9, 9, 9, 255];
            app.secondary = [1, 1, 1, 255];
            for y in 0..4 {
                for x in 0..4 {
                    app.canvas_press(0, (x, y), (0, 0), &input());
                    app.canvas_release();
                }
            }
            (0..4)
                .flat_map(|y| (0..4).map(move |x| (x, y)))
                .filter(|&(x, y)| app.cel().get(x, y) == [9, 9, 9, 255])
                .count()
        };
        assert_eq!(count_primary(50), 8, "half of a 4 × 4 Bayer block");
        assert_eq!(count_primary(100), 16);
        assert_eq!(count_primary(0), 0);
    }

    #[test]
    fn a_custom_mirror_axis_moves_the_mirrored_pixel() {
        let mut app = sketch_app();
        app.tool = Tool::Pencil;
        app.mirror_x = true;
        app.mirror_axis_x = Some(9); // the line sits at column 4.5
        app.primary = [9, 9, 9, 255];
        app.canvas_press(0, (2, 0), (0, 0), &input());
        app.canvas_release();
        assert_eq!(app.cel().get(7, 0), app.primary, "2 mirrors to 7 across the custom line");
        assert_eq!(app.cel().get(9, 0), CLEAR, "and not across the centre");
    }

    #[test]
    fn outline_is_drawn_outside_or_inside_a_shape() {
        let shape = [0, 0, 255, 255];
        let run = |inner: bool| {
            let mut app = sketch_app();
            app.tool = Tool::Outline;
            app.outline_inner = inner;
            app.primary = [9, 9, 9, 255];
            for y in 2..6 {
                for x in 2..6 {
                    app.cel_mut().set(x, y, shape);
                }
            }
            app.canvas_press(0, (0, 0), (0, 0), &input());
            app.canvas_release();
            app
        };
        let outer = run(false);
        assert_eq!(outer.cel().get(1, 1), [9, 9, 9, 255], "outer: the empty corner beside the shape");
        assert_eq!(outer.cel().get(3, 3), shape, "and the shape itself is left alone");
        let inner = run(true);
        assert_eq!(inner.cel().get(2, 2), [9, 9, 9, 255], "inner: the shape's own corner");
        assert_eq!(inner.cel().get(3, 3), shape, "the middle of the shape keeps its colour");
        assert_eq!(inner.cel().get(1, 1), CLEAR, "and nothing outside is drawn");
    }

    #[test]
    fn a_custom_dither_pattern_replaces_the_bayer_matrix() {
        let mut app = sketch_app();
        app.tool = Tool::Dither;
        app.dither = 50;
        app.dither_pattern = Some(crate::brushes::DitherPattern { w: 2, h: 1, levels: vec![0, 255] });
        app.primary = [9, 9, 9, 255];
        app.secondary = [1, 1, 1, 255];
        app.canvas_press(0, (0, 0), (0, 0), &input());
        app.canvas_release();
        app.canvas_press(0, (1, 0), (0, 0), &input());
        app.canvas_release();
        assert_eq!(app.cel().get(0, 0), app.primary, "the dark cell takes the primary colour");
        assert_eq!(app.cel().get(1, 0), app.secondary, "the light cell does not");
    }

    #[test]
    fn fill_respects_limit() {
        let mut img = Image::new(4, 4);
        flood_fill(&mut img, 0, 0, [9, 9, 9, 255], Some(IRect::new(0, 0, 2, 2)), false);
        assert_eq!(img.pixels().filter(|p| p[3] == 255).count(), 4);
    }

    #[test]
    fn global_replace_ignores_connectivity() {
        let mut img = Image::new(3, 1);
        img.set(1, 0, [1, 1, 1, 255]);
        replace_color(&mut img, 0, 0, [9, 9, 9, 255], None);
        assert_eq!(img.get(2, 0), [9, 9, 9, 255]);
        assert_eq!(img.get(1, 0), [1, 1, 1, 255]);
    }

    #[test]
    fn line_snapping() {
        assert_eq!(snap_45((0, 0), (10, 2)), (10, 0));
        assert_eq!(snap_45((0, 0), (1, 9)), (0, 9));
        assert_eq!(snap_45((0, 0), (6, -5)), (6, -6));
    }

    #[test]
    fn ellipse_is_symmetric() {
        let mut pts = Vec::new();
        ellipse_outline(IRect::new(0, 0, 9, 6), |x, y| pts.push((x, y)));
        for &(x, y) in &pts {
            assert!(pts.contains(&(8 - x, y)) && pts.contains(&(x, 5 - y)));
        }
    }

    #[test]
    fn ramp_shading_steps_along_the_manual_ramp() {
        let (a, b, c) = ([10, 0, 0, 255], [20, 0, 0, 255], [30, 0, 0, 255]);
        let mut app = App::new();
        app.doc = crate::doc::Sprite::new(4, 4);
        app.brush = 1;
        app.shade_ink = true;
        app.shade_ramp = vec![a, b, c];
        app.doc.cel_mut(0, 0).set(1, 1, b);
        app.shade_at((1, 1), true);
        assert_eq!(app.cel().get(1, 1), c);
        app.shade_at((1, 1), true);
        assert_eq!(app.cel().get(1, 1), c, "the end of the ramp stays put");
        app.shade_at((1, 1), false);
        app.shade_at((1, 1), false);
        assert_eq!(app.cel().get(1, 1), a);
    }

    #[test]
    fn without_a_manual_ramp_shading_follows_the_palette_order() {
        let (a, b) = ([10, 0, 0, 255], [20, 0, 0, 255]);
        let mut app = App::new();
        app.doc = crate::doc::Sprite::new(4, 4);
        app.brush = 1;
        app.shade_ink = true;
        app.palette = vec![a, b];
        app.doc.cel_mut(0, 0).set(2, 2, a);
        app.shade_at((2, 2), true);
        assert_eq!(app.cel().get(2, 2), b);
    }

    #[test]
    fn colours_off_the_ramp_still_shade_by_the_fixed_step() {
        let grey = [200, 200, 200, 255];
        let mut app = App::new();
        app.doc = crate::doc::Sprite::new(4, 4);
        app.brush = 1;
        app.shade_ink = true;
        app.shade_ramp = vec![[10, 0, 0, 255], [20, 0, 0, 255]];
        app.doc.cel_mut(0, 0).set(0, 0, grey);
        app.shade_at((0, 0), true);
        let lit = app.cel().get(0, 0);
        assert!(lit[0] > 200 && lit[0] < 255, "lightened a little, got {lit:?}");
    }

    #[test]
    fn the_ramp_dialog_takes_hex_colours_and_refuses_a_single_colour() {
        let mut app = App::new();
        app.run(crate::app::Cmd::EditShadeRamp);
        app.modal.as_mut().unwrap().fields = vec!["#FF0000, #00FF00 #0000FF".into()];
        app.modal_accept(0);
        assert_eq!(app.shade_ramp.len(), 3);
        app.run(crate::app::Cmd::EditShadeRamp);
        app.modal.as_mut().unwrap().fields = vec!["#FF0000".into()];
        app.modal_accept(0);
        assert!(app.modal.is_some(), "one colour is refused and the dialog stays open");
        assert_eq!(app.shade_ramp.len(), 3);
        app.modal.as_mut().unwrap().fields = vec!["#GGGGGG, #000000".into()];
        app.modal_accept(0);
        assert!(app.modal.is_some(), "a bad colour is refused");
    }

    #[test]
    fn the_eraser_end_of_a_pen_erases_with_the_left_button() {
        use crate::platform::{Input, PenInput};
        let mut app = App::new();
        app.doc = crate::doc::Sprite::new(4, 2);
        app.doc.cel_mut(0, 0).set(0, 0, [9, 9, 9, 255]);
        app.doc.cel_mut(0, 0).set(1, 0, [9, 9, 9, 255]);
        app.tool = Tool::Pencil;
        app.primary = [1, 2, 3, 255];
        let eraser = Input { pen: Some(PenInput { eraser: true, ..Default::default() }), ..Default::default() };
        app.canvas_press(0, (0, 0), (0, 0), &eraser);
        app.canvas_release();
        assert_eq!(app.doc.cel(0, 0).get(0, 0)[3], 0, "the eraser end clears the pixel");
        let tip = Input { pen: Some(PenInput::default()), ..Default::default() };
        app.canvas_press(0, (1, 0), (0, 0), &tip);
        app.canvas_release();
        assert_eq!(app.doc.cel(0, 0).get(1, 0), [1, 2, 3, 255], "the tip of the pen still paints");
    }
}
