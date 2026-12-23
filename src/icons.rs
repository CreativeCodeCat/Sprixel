//! UI icons described as tiny vector drawings on a 16×16 grid and
//! rasterised (4×4 supersampled) into alpha masks at any pixel size.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum Icon {
    EllipseSelect,
    Lasso,
    PolygonLasso,
    MagicWand,
    New,
    Open,
    Save,
    Undo,
    Redo,
    Chevron,
    ArrowRight,
    Check,
    Select,
    Pencil,
    Brush,
    Eraser,
    Fill,
    Picker,
    Rectangle,
    Ellipse,
    Freehand,
    Polygon,
    Spray,
    Airbrush,
    Gradient,
    Outline,
    Zoom,
    Blur,
    Jumble,
    Curve,
    Bezier,
    Smudge,
    Shading,
    ColourReplace,
    Dither,
    Presets,
    Sliders,
    FilledRectangle,
    FilledEllipse,
    Text,
    /// A two by two grid: the Tile tool.
    Tile,
    /// A rectangle with a handle at its corner: the Slice tool.
    Slice,
    Move,
    Hand,
    Layers,
    Plus,
    Minus,
    Up,
    Down,
    Eye,
    EyeOff,
    Lock,
    Free,
    Copy,
    Link,
    Unlock,
    Play,
    Pause,
    Stop,
    First,
    Back,
    Forward,
    Last,
    Palette,
    Line,
    Close,
    WinMinimize,
    WinMaximize,
    WinRestore,
}

/// Every icon, in the order they are declared.
pub const ALL: &[Icon] = &[
    Icon::EllipseSelect,
    Icon::Lasso,
    Icon::PolygonLasso,
    Icon::MagicWand,
    Icon::New,
    Icon::Open,
    Icon::Save,
    Icon::Undo,
    Icon::Redo,
    Icon::Chevron,
    Icon::ArrowRight,
    Icon::Check,
    Icon::Select,
    Icon::Pencil,
    Icon::Brush,
    Icon::Eraser,
    Icon::Fill,
    Icon::Picker,
    Icon::Rectangle,
    Icon::Ellipse,
    Icon::Freehand,
    Icon::Polygon,
    Icon::Spray,
    Icon::Airbrush,
    Icon::Gradient,
    Icon::Outline,
    Icon::Zoom,
    Icon::Blur,
    Icon::Jumble,
    Icon::Curve,
    Icon::Bezier,
    Icon::Smudge,
    Icon::Shading,
    Icon::ColourReplace,
    Icon::Dither,
    Icon::Presets,
    Icon::Sliders,
    Icon::FilledRectangle,
    Icon::FilledEllipse,
    Icon::Text,
    Icon::Tile,
    Icon::Slice,
    Icon::Move,
    Icon::Hand,
    Icon::Layers,
    Icon::Plus,
    Icon::Minus,
    Icon::Up,
    Icon::Down,
    Icon::Eye,
    Icon::EyeOff,
    Icon::Lock,
    Icon::Free,
    Icon::Copy,
    Icon::Link,
    Icon::Unlock,
    Icon::Play,
    Icon::Pause,
    Icon::Stop,
    Icon::First,
    Icon::Back,
    Icon::Forward,
    Icon::Last,
    Icon::Palette,
    Icon::Line,
    Icon::Close,
    Icon::WinMinimize,
    Icon::WinMaximize,
    Icon::WinRestore,
];

type P = (f32, f32);

enum Shape {
    Seg(P, P, f32),
    Poly(Vec<P>),
    Circle(P, f32),
    Ring(P, f32, f32),
    /// Centre, radius, start/end angle (degrees, y down), width.
    Arc(P, f32, f32, f32, f32),
    /// Centre, radii, stroke width.
    EllipseRing(P, f32, f32, f32),
    Ellipse(P, f32, f32),
}

impl Shape {
    fn hit(&self, p: P) -> bool {
        match self {
            Shape::Seg(a, b, w) => seg_dist(p, *a, *b) <= w * 0.5,
            Shape::Poly(pts) => {
                let mut inside = false;
                let n = pts.len();
                let mut j = n - 1;
                for i in 0..n {
                    let (xi, yi) = pts[i];
                    let (xj, yj) = pts[j];
                    if (yi > p.1) != (yj > p.1) && p.0 < (xj - xi) * (p.1 - yi) / (yj - yi) + xi {
                        inside = !inside;
                    }
                    j = i;
                }
                inside
            }
            Shape::Circle(c, r) => dist(p, *c) <= *r,
            Shape::Ring(c, r, w) => (dist(p, *c) - r).abs() <= w * 0.5,
            Shape::Arc(c, r, a0, a1, w) => {
                let d = dist(p, *c);
                let mut ang = (p.1 - c.1).atan2(p.0 - c.0).to_degrees();
                while ang < *a0 {
                    ang += 360.0;
                }
                let on_band = (d - r).abs() <= w * 0.5 && ang <= *a1;
                let cap = |deg: f32| {
                    let t = deg.to_radians();
                    dist(p, (c.0 + r * t.cos(), c.1 + r * t.sin())) <= w * 0.5
                };
                on_band || cap(*a0) || cap(*a1)
            }
            Shape::EllipseRing(c, rx, ry, w) => {
                let outer = ((p.0 - c.0) / (rx + w * 0.5)).powi(2) + ((p.1 - c.1) / (ry + w * 0.5)).powi(2);
                let inner = ((p.0 - c.0) / (rx - w * 0.5)).powi(2) + ((p.1 - c.1) / (ry - w * 0.5)).powi(2);
                outer <= 1.0 && inner >= 1.0
            }
            Shape::Ellipse(c, rx, ry) => ((p.0 - c.0) / rx).powi(2) + ((p.1 - c.1) / ry).powi(2) <= 1.0,
        }
    }
}

fn dist(a: P, b: P) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn seg_dist(p: P, a: P, b: P) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0) };
    dist(p, (a.0 + t * dx, a.1 + t * dy))
}

/// One drawing operation: paint a shape at an intensity, or erase it.
enum Op {
    Paint(Shape, f32),
    Clear(Shape),
}

fn paint(s: Shape) -> Op {
    Op::Paint(s, 1.0)
}

fn polyline(pts: &[P], w: f32) -> Vec<Op> {
    pts.windows(2).map(|p| paint(Shape::Seg(p[0], p[1], w))).collect()
}

fn rect_stroke(x: f32, y: f32, w: f32, h: f32, sw: f32) -> Vec<Op> {
    polyline(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)], sw)
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Shape {
    Shape::Poly(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)])
}

/// A triangular arrowhead whose tip is at `tip`, pointing along `dir`.
fn arrowhead(tip: P, dir: P, len: f32, half: f32) -> Shape {
    let l = (dir.0 * dir.0 + dir.1 * dir.1).sqrt();
    let (dx, dy) = (dir.0 / l, dir.1 / l);
    let base = (tip.0 - dx * len, tip.1 - dy * len);
    Shape::Poly(vec![tip, (base.0 - dy * half, base.1 + dx * half), (base.0 + dy * half, base.1 - dx * half)])
}

/// A diagonal tool body running from `a` (tip end) to `b`, `hw` half-width.
fn diag_band(a: P, b: P, hw: f32) -> Vec<P> {
    let l = dist(a, b);
    let (nx, ny) = (-(b.1 - a.1) / l * hw, (b.0 - a.0) / l * hw);
    vec![(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)]
}

fn ops(icon: Icon) -> (Vec<Op>, bool, bool) {
    use Shape::*;
    let (mut mirror_x, mut mirror_y) = (false, false);
    let v: Vec<Op> = match icon {
        Icon::New => {
            let mut v = polyline(&[(3.5, 1.5), (9.5, 1.5), (12.5, 4.5), (12.5, 14.5), (3.5, 14.5), (3.5, 1.5)], 1.5);
            v.extend(polyline(&[(9.2, 1.8), (9.2, 4.8), (12.2, 4.8)], 1.3));
            for y in [7.5, 10.0, 12.3] {
                v.push(paint(Seg((5.8, y), (10.2, y), 1.3)));
            }
            v
        }
        Icon::Open => vec![
            Op::Paint(Poly(vec![(1.0, 2.5), (6.0, 2.5), (7.5, 4.0), (13.5, 4.0), (13.5, 13.5), (1.0, 13.5)]), 0.6),
            Op::Clear(Poly(vec![(2.4, 6.2), (16.0, 6.2), (13.6, 14.6), (0.0, 14.6)])),
            paint(Poly(vec![(3.3, 7.2), (15.2, 7.2), (12.9, 13.5), (1.0, 13.5)])),
        ],
        Icon::Save => vec![
            paint(Poly(vec![(2.0, 2.0), (11.5, 2.0), (14.0, 4.5), (14.0, 14.0), (2.0, 14.0)])),
            Op::Clear(rect(4.5, 2.0, 6.5, 4.2)),
            paint(rect(8.3, 2.8, 1.6, 2.6)),
            Op::Clear(rect(4.3, 8.6, 7.4, 4.0)),
        ],
        Icon::Undo | Icon::Redo => {
            mirror_x = icon == Icon::Redo;
            let mut v = polyline(&[(4.6, 5.0), (9.5, 5.0)], 1.7);
            v.push(paint(Arc((9.5, 9.0), 4.0, -90.0, 90.0, 1.7)));
            v.extend(polyline(&[(9.5, 13.0), (5.0, 13.0)], 1.7));
            v.extend(polyline(&[(6.8, 2.2), (3.8, 5.0), (6.8, 7.8)], 1.7));
            v
        }
        Icon::Chevron => polyline(&[(4.5, 6.5), (8.0, 10.0), (11.5, 6.5)], 1.6),
        Icon::ArrowRight => polyline(&[(6.5, 4.5), (10.0, 8.0), (6.5, 11.5)], 1.6),
        Icon::Check => polyline(&[(3.5, 8.3), (6.6, 11.4), (12.6, 4.6)], 2.0),
        Icon::EllipseSelect => {
            // A dashed ring: every other arc segment.
            let ring = |k: f32| {
                let t = k / 12.0 * std::f32::consts::TAU;
                (8.0 + 6.0 * t.cos(), 8.0 + 6.0 * t.sin())
            };
            (0..12).step_by(2).map(|k| paint(Shape::Seg(ring(k as f32), ring(k as f32 + 1.0), 1.4))).collect()
        }
        Icon::Lasso => polyline(
            &[
                (3.0, 6.0),
                (4.5, 3.2),
                (8.0, 2.4),
                (11.5, 3.2),
                (13.0, 6.2),
                (11.4, 9.2),
                (8.0, 9.8),
                (5.4, 8.8),
                (4.2, 11.2),
                (2.8, 13.6),
            ],
            1.4,
        ),
        Icon::PolygonLasso => {
            polyline(&[(2.5, 4.0), (13.5, 2.5), (12.5, 8.5), (7.5, 13.5), (2.5, 9.0), (2.5, 4.0)], 1.4)
        }
        Icon::MagicWand => {
            let mut v = vec![paint(Shape::Seg((2.8, 13.2), (10.2, 5.8), 1.8))];
            v.push(paint(Shape::Seg((11.0, 1.8), (11.0, 5.2), 1.1)));
            v.push(paint(Shape::Seg((9.3, 3.5), (12.7, 3.5), 1.1)));
            v.push(paint(Shape::Seg((13.2, 7.0), (13.2, 9.4), 1.1)));
            v.push(paint(Shape::Seg((12.0, 8.2), (14.4, 8.2), 1.1)));
            v
        }
        Icon::Select => {
            let mut v = Vec::new();
            for (a, b) in [(2.0, 4.5), (6.8, 9.2), (11.5, 14.0)] {
                v.push(paint(Seg((a, 2.5), (b, 2.5), 1.4)));
                v.push(paint(Seg((a, 13.5), (b, 13.5), 1.4)));
                v.push(paint(Seg((2.5, a), (2.5, b), 1.4)));
                v.push(paint(Seg((13.5, a), (13.5, b), 1.4)));
            }
            v
        }
        Icon::Pencil => {
            let (a, b) = ((5.0, 11.0), (12.4, 3.6));
            let body = diag_band(a, b, 2.1);
            let tip = (1.8, 14.2);
            vec![
                paint(Poly(body.clone())),
                paint(Poly(vec![body[0], tip, body[3]])),
                Op::Clear(Seg((a.0 - 2.6, a.1 - 2.6), (a.0 + 2.6, a.1 + 2.6), 0.9)),
                Op::Clear(Seg((10.6 - 2.6, 5.4 - 2.6), (10.6 + 2.6, 5.4 + 2.6), 0.9)),
            ]
        }
        Icon::Eraser => {
            let band = diag_band((4.0, 12.0), (12.0, 4.0), 3.4);
            vec![
                paint(Poly(band)),
                Op::Clear(Seg((5.0, 5.0), (11.0, 11.0), 1.0)),
                Op::Paint(Seg((8.5, 14.3), (14.5, 14.3), 1.2), 0.6),
            ]
        }
        Icon::Fill => {
            let mut v = polyline(&[(1.8, 7.5), (7.5, 1.8), (13.2, 7.5), (7.5, 13.2), (1.8, 7.5)], 1.5);
            v.push(paint(Poly(vec![(1.8, 7.5), (13.2, 7.5), (7.5, 13.2)])));
            v.push(paint(Circle((14.0, 12.6), 1.7)));
            v.push(paint(Poly(vec![(14.0, 8.8), (12.4, 12.2), (15.6, 12.2)])));
            v
        }
        Icon::Picker => vec![
            paint(Circle((11.9, 4.1), 2.7)),
            paint(Seg((7.9, 5.1), (10.9, 8.1), 1.9)),
            paint(Seg((9.4, 6.6), (3.3, 12.7), 2.1)),
            paint(Seg((3.3, 12.7), (1.8, 14.2), 1.3)),
            Op::Clear(Seg((8.6, 7.4), (4.2, 11.8), 0.7)),
        ],
        Icon::WinMinimize => vec![paint(Seg((3.5, 8.5), (12.5, 8.5), 1.3))],
        Icon::WinMaximize => rect_stroke(3.5, 3.5, 9.0, 9.0, 1.3),
        Icon::WinRestore => {
            let mut v = rect_stroke(3.0, 5.5, 7.5, 7.5, 1.3);
            v.extend(polyline(&[(5.5, 3.0), (13.0, 3.0), (13.0, 10.5)], 1.3));
            v
        }
        Icon::Close => vec![paint(Seg((4.0, 4.0), (12.0, 12.0), 1.7)), paint(Seg((12.0, 4.0), (4.0, 12.0), 1.7))],
        Icon::Line => vec![
            paint(Seg((3.5, 12.5), (12.5, 3.5), 1.6)),
            paint(rect(1.6, 11.0, 3.4, 3.4)),
            paint(rect(11.0, 1.6, 3.4, 3.4)),
        ],
        Icon::Rectangle => rect_stroke(2.5, 2.5, 11.0, 11.0, 1.6),
        Icon::Ellipse => vec![paint(Ring((8.0, 8.0), 5.6, 1.6))],
        Icon::Freehand => {
            let pts =
                [(3.0, 11.5), (1.8, 7.0), (4.6, 2.6), (10.0, 2.4), (13.6, 5.4), (12.0, 10.6), (7.8, 13.6), (4.2, 13.2)];
            (0..pts.len()).map(|i| paint(Seg(pts[i], pts[(i + 1) % pts.len()], 1.4))).collect()
        }
        Icon::Polygon => {
            let pts = [(8.0, 2.0), (14.0, 6.4), (11.8, 13.5), (4.2, 13.5), (2.0, 6.4)];
            (0..pts.len()).map(|i| paint(Seg(pts[i], pts[(i + 1) % pts.len()], 1.4))).collect()
        }
        Icon::Spray => [(8.0, 8.0), (5.0, 6.0), (11.0, 6.5), (6.0, 11.0), (10.5, 11.0), (3.0, 9.0), (13.0, 9.5)]
            .iter()
            .map(|&(x, y)| paint(Circle((x, y), 0.9)))
            .collect(),
        Icon::Airbrush => {
            vec![paint(Circle((8.0, 8.0), 2.6)), paint(Ring((8.0, 8.0), 4.6, 0.9)), paint(Ring((8.0, 8.0), 6.4, 0.7))]
        }
        Icon::Zoom => vec![paint(Ring((7.0, 7.0), 4.4, 1.5)), paint(Seg((10.6, 10.6), (14.0, 14.0), 1.9))],
        Icon::Blur => {
            vec![paint(Circle((8.0, 8.0), 3.0)), paint(Ring((8.0, 8.0), 5.6, 0.8)), paint(Circle((8.0, 8.0), 1.0))]
        }
        Icon::Jumble => vec![
            paint(Seg((2.0, 4.5), (14.0, 11.5), 1.4)),
            paint(Seg((2.0, 11.5), (14.0, 4.5), 1.4)),
            paint(rect(1.0, 1.0, 3.0, 3.0)),
            paint(rect(12.0, 12.0, 3.0, 3.0)),
        ],
        Icon::Curve => {
            let pts = [(2.0, 13.0), (5.0, 6.5), (8.0, 5.5), (11.0, 6.5), (14.0, 3.0)];
            (0..pts.len() - 1).map(|i| paint(Seg(pts[i], pts[i + 1], 1.4))).collect()
        }
        Icon::Brush => vec![paint(Seg((3.0, 13.0), (10.5, 5.5), 2.6)), paint(Seg((10.5, 5.5), (13.5, 2.5), 1.0))],
        Icon::Bezier => {
            // A cubic curve from the bottom left to the top right, pulled by two control points.
            let at = |t: f32| {
                let u = 1.0 - t;
                let x = u * u * u * 2.0 + 3.0 * u * u * t * 4.0 + 3.0 * u * t * t * 12.0 + t * t * t * 14.0;
                let y = u * u * u * 13.0 + 3.0 * u * u * t * 3.0 + 3.0 * u * t * t * 13.0 + t * t * t * 3.0;
                (x, y)
            };
            (0..12).map(|i| paint(Seg(at(i as f32 / 12.0), at((i + 1) as f32 / 12.0), 1.2))).collect()
        }
        Icon::Smudge => vec![
            paint(Seg((2.5, 11.0), (7.0, 6.5), 1.4)),
            paint(Seg((5.5, 13.5), (10.5, 9.0), 1.4)),
            paint(Seg((9.0, 14.5), (13.5, 10.0), 1.4)),
        ],
        Icon::Shading => vec![
            paint(Seg((2.0, 8.0), (8.0, 2.0), 1.2)),
            paint(Seg((2.0, 12.0), (12.0, 2.0), 1.2)),
            paint(Seg((6.0, 14.0), (14.0, 6.0), 1.2)),
        ],
        Icon::Tile => vec![
            paint(Seg((2.0, 2.0), (14.0, 2.0), 1.2)),
            paint(Seg((2.0, 14.0), (14.0, 14.0), 1.2)),
            paint(Seg((2.0, 2.0), (2.0, 14.0), 1.2)),
            paint(Seg((14.0, 2.0), (14.0, 14.0), 1.2)),
            paint(Seg((8.0, 2.0), (8.0, 14.0), 1.2)),
            paint(Seg((2.0, 8.0), (14.0, 8.0), 1.2)),
        ],
        Icon::Slice => vec![
            paint(Seg((2.0, 3.0), (14.0, 3.0), 1.2)),
            paint(Seg((2.0, 12.0), (14.0, 12.0), 1.2)),
            paint(Seg((2.0, 3.0), (2.0, 12.0), 1.2)),
            paint(Seg((14.0, 3.0), (14.0, 12.0), 1.2)),
            paint(Circle((14.0, 12.0), 1.8)),
        ],
        Icon::Presets => vec![
            paint(Circle((3.0, 4.0), 1.3)),
            paint(Seg((6.0, 4.0), (13.0, 4.0), 1.2)),
            paint(Circle((3.0, 8.0), 1.3)),
            paint(Seg((6.0, 8.0), (13.0, 8.0), 1.2)),
            paint(Circle((3.0, 12.0), 1.3)),
            paint(Seg((6.0, 12.0), (13.0, 12.0), 1.2)),
        ],
        Icon::Sliders => vec![
            paint(Seg((2.0, 4.0), (14.0, 4.0), 1.0)),
            paint(Circle((10.0, 4.0), 2.0)),
            paint(Seg((2.0, 8.0), (14.0, 8.0), 1.0)),
            paint(Circle((5.0, 8.0), 2.0)),
            paint(Seg((2.0, 12.0), (14.0, 12.0), 1.0)),
            paint(Circle((8.0, 12.0), 2.0)),
        ],
        Icon::Dither => vec![
            paint(rect(2.0, 2.0, 4.0, 4.0)),
            paint(rect(10.0, 10.0, 4.0, 4.0)),
            paint(rect(10.0, 2.0, 2.0, 2.0)),
            paint(rect(2.0, 10.0, 2.0, 2.0)),
        ],
        Icon::ColourReplace => vec![paint(Circle((5.0, 11.0), 2.6)), paint(Seg((7.5, 8.5), (13.0, 3.0), 1.4))],
        Icon::FilledRectangle => vec![paint(rect(2.5, 2.5, 11.0, 11.0))],
        Icon::FilledEllipse => vec![paint(Circle((8.0, 8.0), 5.6))],
        Icon::Text => vec![paint(Seg((2.5, 3.0), (13.5, 3.0), 1.7)), paint(Seg((8.0, 3.0), (8.0, 13.5), 1.7))],
        Icon::Gradient => {
            let mut v = rect_stroke(2.5, 2.5, 11.0, 11.0, 1.6);
            v.push(paint(Seg((5.0, 11.0), (11.0, 5.0), 0.9)));
            v.push(paint(Seg((7.5, 12.0), (12.0, 7.5), 0.9)));
            v
        }
        Icon::Outline => [
            (2.0, 2.0, 4.0, 1.5),
            (10.0, 2.0, 4.0, 1.5),
            (2.0, 12.5, 4.0, 1.5),
            (10.0, 12.5, 4.0, 1.5),
            (2.0, 2.0, 1.5, 4.0),
            (2.0, 10.0, 1.5, 4.0),
            (12.5, 2.0, 1.5, 4.0),
            (12.5, 10.0, 1.5, 4.0),
        ]
        .iter()
        .map(|&(x, y, w, h)| paint(rect(x, y, w, h)))
        .collect(),
        Icon::Move => vec![
            paint(Seg((8.0, 2.5), (8.0, 13.5), 1.5)),
            paint(Seg((2.5, 8.0), (13.5, 8.0), 1.5)),
            paint(arrowhead((8.0, 0.6), (0.0, -1.0), 3.4, 2.7)),
            paint(arrowhead((8.0, 15.4), (0.0, 1.0), 3.4, 2.7)),
            paint(arrowhead((0.6, 8.0), (-1.0, 0.0), 3.4, 2.7)),
            paint(arrowhead((15.4, 8.0), (1.0, 0.0), 3.4, 2.7)),
        ],
        Icon::Hand => vec![
            paint(Seg((4.6, 5.6), (4.6, 9.5), 1.9)),
            paint(Seg((7.1, 3.0), (7.1, 8.5), 1.9)),
            paint(Seg((9.6, 3.4), (9.6, 8.5), 1.9)),
            paint(Seg((12.1, 5.0), (12.1, 9.5), 1.9)),
            paint(Poly(vec![(3.65, 8.0), (13.05, 8.0), (13.05, 11.0), (11.0, 14.6), (5.6, 14.6), (2.0, 10.5)])),
            paint(Seg((1.8, 8.6), (4.0, 11.6), 1.9)),
        ],
        Icon::Layers => {
            let mut v = vec![paint(Poly(vec![(8.0, 1.6), (14.6, 5.2), (8.0, 8.8), (1.4, 5.2)]))];
            v.extend(polyline(&[(1.8, 8.4), (8.0, 11.8), (14.2, 8.4)], 1.5));
            v.extend(polyline(&[(1.8, 11.4), (8.0, 14.8), (14.2, 11.4)], 1.5));
            v
        }
        Icon::Plus => vec![paint(Seg((8.0, 2.5), (8.0, 13.5), 1.8)), paint(Seg((2.5, 8.0), (13.5, 8.0), 1.8))],
        Icon::Minus => vec![paint(Seg((2.5, 8.0), (13.5, 8.0), 1.8))],
        Icon::Up | Icon::Down => {
            mirror_y = icon == Icon::Down;
            let mut v = vec![paint(Seg((8.0, 13.5), (8.0, 3.0), 1.7))];
            v.extend(polyline(&[(3.6, 7.4), (8.0, 3.0), (12.4, 7.4)], 1.7));
            v
        }
        Icon::Eye | Icon::EyeOff => {
            let mut v = vec![paint(EllipseRing((8.0, 8.0), 6.4, 4.0, 1.4)), paint(Circle((8.0, 8.0), 2.3))];
            if icon == Icon::EyeOff {
                v.push(Op::Clear(Seg((2.0, 14.0), (14.0, 2.0), 3.2)));
                v.push(paint(Seg((2.6, 13.4), (13.4, 2.6), 1.4)));
            }
            v
        }
        Icon::Play => vec![paint(Poly(vec![(4.0, 2.2), (13.8, 8.0), (4.0, 13.8)]))],
        // Frame modes: one frame, a copy of it, and two linked frames.
        Icon::Free => rect_stroke(3.5, 3.5, 9.0, 9.0, 1.4),
        Icon::Copy => {
            let mut v = rect_stroke(2.5, 5.0, 7.0, 7.0, 1.3);
            v.extend(polyline(&[(5.5, 2.5), (13.5, 2.5), (13.5, 10.5)], 1.3));
            v
        }
        Icon::Link => {
            let mut v = rect_stroke(1.5, 5.5, 7.0, 5.0, 1.4);
            v.extend(rect_stroke(7.5, 5.5, 7.0, 5.0, 1.4));
            v
        }
        Icon::Lock => vec![paint(rect(3.0, 7.0, 10.0, 7.0)), paint(Arc((8.0, 6.5), 3.0, -180.0, 0.0, 1.6))],
        Icon::Unlock => vec![paint(rect(3.0, 7.0, 10.0, 7.0)), paint(Arc((8.0, 6.5), 3.0, -180.0, -40.0, 1.6))],
        Icon::Pause => vec![paint(rect(3.8, 2.8, 3.1, 10.4)), paint(rect(9.1, 2.8, 3.1, 10.4))],
        Icon::Stop => vec![paint(rect(3.6, 3.6, 8.8, 8.8))],
        Icon::First => vec![
            paint(rect(2.2, 3.0, 1.9, 10.0)),
            paint(Poly(vec![(9.0, 3.0), (9.0, 13.0), (4.2, 8.0)])),
            paint(Poly(vec![(14.0, 3.0), (14.0, 13.0), (9.2, 8.0)])),
        ],
        Icon::Back => vec![
            paint(Poly(vec![(14.0, 3.0), (14.0, 13.0), (8.4, 8.0)])),
            paint(Poly(vec![(8.0, 3.0), (8.0, 13.0), (2.4, 8.0)])),
        ],
        Icon::Forward => vec![
            paint(Poly(vec![(2.0, 3.0), (2.0, 13.0), (7.6, 8.0)])),
            paint(Poly(vec![(8.0, 3.0), (8.0, 13.0), (13.6, 8.0)])),
        ],
        Icon::Last => vec![
            paint(rect(11.9, 3.0, 1.9, 10.0)),
            paint(Poly(vec![(7.0, 3.0), (7.0, 13.0), (11.8, 8.0)])),
            paint(Poly(vec![(2.0, 3.0), (2.0, 13.0), (6.8, 8.0)])),
        ],
        Icon::Palette => vec![
            paint(Ellipse((8.0, 8.3), 6.8, 6.0)),
            Op::Clear(Circle((4.8, 6.6), 1.25)),
            Op::Clear(Circle((8.2, 4.6), 1.25)),
            Op::Clear(Circle((11.5, 6.4), 1.25)),
            Op::Clear(Circle((10.6, 11.0), 1.8)),
            Op::Clear(Circle((14.6, 12.4), 2.3)),
        ],
    };
    (v, mirror_x, mirror_y)
}

/// Renders `icon` to a `size`×`size` alpha mask (row-major, 0..=255).
pub fn render(icon: Icon, size: usize) -> Vec<u8> {
    let (ops, mx, my) = ops(icon);
    const SS: usize = 4;
    let scale = 16.0 / size as f32;
    let mut out = vec![0u8; size * size];
    for py in 0..size {
        for px in 0..size {
            let mut cov = 0.0;
            for sy in 0..SS {
                for sx in 0..SS {
                    let mut x = (px as f32 + (sx as f32 + 0.5) / SS as f32) * scale;
                    let mut y = (py as f32 + (sy as f32 + 0.5) / SS as f32) * scale;
                    if mx {
                        x = 16.0 - x;
                    }
                    if my {
                        y = 16.0 - y;
                    }
                    let mut v: f32 = 0.0;
                    for op in &ops {
                        match op {
                            Op::Paint(s, i) if s.hit((x, y)) => v = v.max(*i),
                            Op::Clear(s) if s.hit((x, y)) => v = 0.0,
                            _ => {}
                        }
                    }
                    cov += v;
                }
            }
            out[py * size + px] = (cov / (SS * SS) as f32 * 255.0).round() as u8;
        }
    }
    out
}
