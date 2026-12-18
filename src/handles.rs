//! Interactive Free Transform and Perspective. Handles sit on the corners of the selection; dragging
//! one reshapes the outline, which shows where the pixels will land. Enter applies the change and
//! Esc cancels it, so nothing changes until then. Free Transform keeps its outline a rectangle
//! (scaled and turned); Perspective moves each corner on its own.

use crate::core::IRect;

/// How far the turning handle sits above the top edge, in canvas pixels.
pub const TURN_GAP: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Free,
    Perspective,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grab {
    /// One of the four corners: 0 top-left, 1 top-right, 2 bottom-right, 3 bottom-left.
    Corner(usize),
    /// The turning handle above the top edge (Free Transform only).
    Turn,
}

#[derive(Clone, Debug)]
pub struct Draft {
    pub kind: Kind,
    /// The corners, top-left, top-right, bottom-right and bottom-left, in canvas pixels.
    pub quad: [(f64, f64); 4],
    pub grab: Option<Grab>,
}

fn rotate(v: (f64, f64), degrees: f64) -> (f64, f64) {
    let (s, c) = degrees.to_radians().sin_cos();
    (v.0 * c - v.1 * s, v.0 * s + v.1 * c)
}

fn add(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0 + b.0, a.1 + b.1)
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// The corners of a rectangle with the given centre, half sizes and turn in degrees (clockwise on screen).
fn rect_quad(centre: (f64, f64), half: (f64, f64), degrees: f64) -> [(f64, f64); 4] {
    let (hw, hh) = half;
    [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)].map(|v| add(centre, rotate(v, degrees)))
}

impl Draft {
    /// Handles for Free Transform on `r`, not yet turned.
    pub fn free(r: IRect) -> Self {
        let (x0, y0) = (r.x as f64, r.y as f64);
        let (x1, y1) = ((r.x + r.w) as f64, (r.y + r.h) as f64);
        Self { kind: Kind::Free, quad: [(x0, y0), (x1, y0), (x1, y1), (x0, y1)], grab: None }
    }

    /// Handles for Perspective on `r`, on its corners.
    pub fn perspective(r: IRect) -> Self {
        Self { kind: Kind::Perspective, ..Self::free(r) }
    }

    pub fn centre(&self) -> (f64, f64) {
        let q = self.quad;
        ((q[0].0 + q[1].0 + q[2].0 + q[3].0) / 4.0, (q[0].1 + q[1].1 + q[2].1 + q[3].1) / 4.0)
    }

    /// Half the width and half the height of the outline (Free Transform's rectangle).
    pub fn half_sizes(&self) -> (f64, f64) {
        (dist(self.quad[0], self.quad[1]) / 2.0, dist(self.quad[0], self.quad[3]) / 2.0)
    }

    /// The turn in degrees, clockwise on screen, of the top edge.
    pub fn angle(&self) -> f64 {
        let (a, b) = (self.quad[0], self.quad[1]);
        (b.1 - a.1).atan2(b.0 - a.0).to_degrees()
    }

    /// Where the turning handle is: beyond the middle of the top edge.
    pub fn turn_handle(&self) -> (f64, f64) {
        let mid = ((self.quad[0].0 + self.quad[1].0) / 2.0, (self.quad[0].1 + self.quad[1].1) / 2.0);
        add(mid, rotate((0.0, -TURN_GAP), self.angle()))
    }

    /// The handle under `p`, if any, within `tol` canvas pixels. Corners win over the turning handle.
    pub fn hit(&self, p: (f64, f64), tol: f64) -> Option<Grab> {
        if let Some(i) = (0..4).find(|&i| dist(self.quad[i], p) <= tol) {
            return Some(Grab::Corner(i));
        }
        if self.kind == Kind::Free && dist(self.turn_handle(), p) <= tol {
            return Some(Grab::Turn);
        }
        None
    }

    /// Moves the handle being dragged to `p`. Free Transform scales about the centre, and the turning
    /// handle turns the rectangle to point at `p`.
    pub fn drag(&mut self, p: (f64, f64)) {
        let Some(grab) = self.grab else { return };
        match (self.kind, grab) {
            (Kind::Perspective, Grab::Corner(i)) => self.quad[i] = p,
            (Kind::Free, Grab::Corner(_)) => {
                let (c, a) = (self.centre(), self.angle());
                let local = rotate((p.0 - c.0, p.1 - c.1), -a);
                let half = (local.0.abs().max(1.0), local.1.abs().max(1.0));
                self.quad = rect_quad(c, half, a);
            }
            (Kind::Free, Grab::Turn) => {
                let c = self.centre();
                let (hw, hh) = self.half_sizes();
                let a = (p.1 - c.1).atan2(p.0 - c.0).to_degrees() + 90.0;
                self.quad = rect_quad(c, (hw, hh), a);
            }
            (Kind::Perspective, Grab::Turn) => {}
        }
    }

    /// The Free Transform parameters for the current outline: the width and height it is scaled
    /// to (rounded to whole pixels, at least 1), the turn in degrees (0 to 359), and the centre.
    pub fn free_parameters(&self) -> ((usize, usize), f64, (f64, f64)) {
        let (hw, hh) = self.half_sizes();
        let w = ((hw * 2.0).round() as usize).max(1);
        let h = ((hh * 2.0).round() as usize).max(1);
        ((w, h), self.angle().rem_euclid(360.0), self.centre())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn a_free_draft_starts_on_the_rectangle() {
        let d = Draft::free(IRect::new(2, 3, 4, 2));
        assert_eq!(d.quad, [(2.0, 3.0), (6.0, 3.0), (6.0, 5.0), (2.0, 5.0)]);
        assert_eq!(d.centre(), (4.0, 4.0));
        assert_eq!(d.half_sizes(), (2.0, 1.0));
        assert!(close(d.angle(), 0.0));
    }

    #[test]
    fn corners_are_hit_before_the_turning_handle() {
        let d = Draft::free(IRect::new(0, 0, 10, 10));
        assert_eq!(d.hit((10.2, 0.1), 1.0), Some(Grab::Corner(1)));
        let t = d.turn_handle();
        assert_eq!(d.hit(t, 1.0), Some(Grab::Turn));
        assert_eq!(d.hit((5.0, 5.0), 1.0), None);
    }

    #[test]
    fn perspective_has_no_turning_handle() {
        let d = Draft::perspective(IRect::new(0, 0, 10, 10));
        let t = d.turn_handle();
        assert_eq!(d.hit(t, 1.0), None);
    }

    #[test]
    fn dragging_a_free_corner_scales_about_the_centre() {
        let mut d = Draft::free(IRect::new(0, 0, 4, 4));
        d.grab = Some(Grab::Corner(2));
        d.drag((8.0, 8.0));
        assert_eq!(d.centre(), (2.0, 2.0));
        // The dragged corner lands on the mouse, six pixels from the centre each way.
        assert_eq!(d.half_sizes(), (6.0, 6.0));
        assert_eq!(d.free_parameters().0, (12, 12));
    }

    #[test]
    fn dragging_the_turning_handle_to_the_right_turns_a_quarter_clockwise() {
        let mut d = Draft::free(IRect::new(0, 0, 4, 2));
        d.grab = Some(Grab::Turn);
        d.drag((20.0, 1.0));
        assert!(close(d.angle(), 90.0), "angle was {}", d.angle());
        assert_eq!(d.free_parameters().0, (4, 2));
        assert_eq!(d.free_parameters().1, 90.0);
    }

    #[test]
    fn perspective_corners_move_on_their_own() {
        let mut d = Draft::perspective(IRect::new(0, 0, 4, 4));
        d.grab = Some(Grab::Corner(0));
        d.drag((1.0, 2.0));
        assert_eq!(d.quad[0], (1.0, 2.0));
        assert_eq!(d.quad[2], (4.0, 4.0));
    }
}
