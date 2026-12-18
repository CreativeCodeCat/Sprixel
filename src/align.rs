//! Pixel alignment: moving a block so its top-left corner sits on the grid, and moving a
//! layer's contents so an edge or centre lines up with the layer below. Only whole pixels
//! move, and nothing is cropped: a move that would push pixels off the canvas is refused.

use crate::core::IRect;
use crate::doc::Image;

/// An edge or centre line of a rectangle.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    Left,
    CentreX,
    Right,
    Top,
    CentreY,
    Bottom,
}

impl Edge {
    /// The menu label, without the "to layer below" part.
    pub fn label(self) -> &'static str {
        match self {
            Edge::Left => "Left",
            Edge::CentreX => "Horizontal Centres",
            Edge::Right => "Right",
            Edge::Top => "Top",
            Edge::CentreY => "Vertical Centres",
            Edge::Bottom => "Bottom",
        }
    }
}

/// The whole-pixel offset that lines `content` up with `reference` along `edge`.
/// Centres round down, so an odd and an even size may end a pixel apart.
pub fn offset_for(content: IRect, reference: IRect, edge: Edge) -> (i32, i32) {
    let (cx, cy) = (content.x + content.w / 2, content.y + content.h / 2);
    let (rx, ry) = (reference.x + reference.w / 2, reference.y + reference.h / 2);
    match edge {
        Edge::Left => (reference.x - content.x, 0),
        Edge::Right => (reference.x + reference.w - (content.x + content.w), 0),
        Edge::CentreX => (rx - cx, 0),
        Edge::Top => (0, reference.y - content.y),
        Edge::Bottom => (0, reference.y + reference.h - (content.y + content.h)),
        Edge::CentreY => (0, ry - cy),
    }
}

/// The pixel offset that moves a block's top-left corner to the nearest grid line.
pub fn to_grid(origin: (i32, i32), grid: i32) -> (i32, i32) {
    let g = grid.max(1);
    let snap = |v: i32| (v as f64 / g as f64).round() as i32 * g;
    (snap(origin.0) - origin.0, snap(origin.1) - origin.1)
}

/// Moves every pixel of `img` by (dx, dy). Returns None when a pixel that has colour would
/// land outside the image, so nothing is ever lost.
pub fn shifted(img: &Image, dx: i32, dy: i32) -> Option<Image> {
    let mut out = Image::new(img.w, img.h);
    for y in 0..img.h as i32 {
        for x in 0..img.w as i32 {
            let p = img.get(x, y);
            if p[3] == 0 {
                continue;
            }
            if !out.in_bounds(x + dx, y + dy) {
                return None;
            }
            out.set(x + dx, y + dy, p);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::CLEAR;

    #[test]
    fn edges_line_up_with_the_reference() {
        let content = IRect::new(2, 3, 4, 2);
        let reference = IRect::new(0, 0, 10, 10);
        assert_eq!(offset_for(content, reference, Edge::Left), (-2, 0));
        assert_eq!(offset_for(content, reference, Edge::Right), (4, 0));
        assert_eq!(offset_for(content, reference, Edge::Top), (0, -3));
        assert_eq!(offset_for(content, reference, Edge::Bottom), (0, 5));
    }

    #[test]
    fn centres_line_up_with_the_reference() {
        let content = IRect::new(0, 0, 3, 3);
        let reference = IRect::new(4, 4, 10, 10);
        // Centres: content (1, 1), reference (9, 9).
        assert_eq!(offset_for(content, reference, Edge::CentreX), (8, 0));
        assert_eq!(offset_for(content, reference, Edge::CentreY), (0, 8));
    }

    #[test]
    fn a_block_snaps_to_the_nearest_grid_line() {
        assert_eq!(to_grid((5, 9), 8), (3, -1));
        assert_eq!(to_grid((16, 0), 8), (0, 0));
        assert_eq!(to_grid((-3, 2), 4), (-1, 2));
    }

    #[test]
    fn shifting_keeps_pixels_and_refuses_to_crop() {
        let mut img = Image::new(3, 3);
        img.set(0, 0, [9, 9, 9, 255]);
        let moved = shifted(&img, 1, 1).expect("fits");
        assert_eq!(moved.get(1, 1), [9, 9, 9, 255]);
        assert_eq!(moved.get(0, 0), CLEAR);
        assert!(shifted(&img, -1, 0).is_none(), "the pixel would leave the canvas");
    }
}
