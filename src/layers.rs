//! Layers: the `Layer` type and layer operations on a sprite (add, remove,
//! reorder, merge, opacity).

use crate::doc::{with_opacity, Image, Layer, Sprite};

impl Sprite {
    pub fn unique_layer_name(&self) -> String {
        let mut n = self.layers.len() + 1;
        loop {
            let name = format!("Layer {n}");
            if !self.layers.iter().any(|l| l.name == name) {
                return name;
            }
            n += 1;
        }
    }

    pub fn insert_layer(&mut self, at: usize, layer: Layer, cels: Option<Vec<Image>>) {
        self.layers.insert(at, layer);
        for (fi, f) in self.frames.iter_mut().enumerate() {
            let cel = match &cels {
                Some(c) => c[fi].clone(),
                None => Image::new(self.w, self.h),
            };
            f.cels.insert(at, cel);
            if !f.hidden.is_empty() {
                f.hidden.insert(at, false);
            }
            if !f.links.is_empty() {
                f.links.insert(at, None);
            }
        }
    }

    pub fn remove_layer(&mut self, at: usize) {
        self.layers.remove(at);
        for f in &mut self.frames {
            f.cels.remove(at);
            if !f.hidden.is_empty() {
                f.hidden.remove(at);
            }
            if !f.links.is_empty() {
                f.links.remove(at);
            }
        }
    }

    pub fn swap_layers(&mut self, a: usize, b: usize) {
        self.layers.swap(a, b);
        for f in &mut self.frames {
            f.cels.swap(a, b);
            if !f.hidden.is_empty() {
                f.hidden.swap(a, b);
            }
            if !f.links.is_empty() {
                f.links.swap(a, b);
            }
        }
    }

    /// Composites layer `at` onto the layer below it and removes it.
    pub fn merge_down(&mut self, at: usize) {
        if at == 0 {
            return;
        }
        let opacity = self.layers[at].opacity;
        for f in &mut self.frames {
            let mut top = f.cels[at].clone();
            for p in &mut top.px {
                *p = with_opacity(*p, opacity);
            }
            f.cels[at - 1].stamp(&top, 0, 0);
        }
        self.remove_layer(at);
    }

    /// Moves layer `from` to index `to`, shifting the layers in between.
    pub fn move_layer(&mut self, from: usize, to: usize) {
        let l = self.layers.remove(from);
        self.layers.insert(to, l);
        for f in &mut self.frames {
            let c = f.cels.remove(from);
            f.cels.insert(to, c);
            if !f.hidden.is_empty() {
                let h = f.hidden.remove(from);
                f.hidden.insert(to, h);
            }
            if !f.links.is_empty() {
                let l = f.links.remove(from);
                f.links.insert(to, l);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Frame;

    #[test]
    fn merge_down_composites() {
        let mut s = Sprite::new(1, 1);
        s.insert_layer(1, Layer::new("Top"), None);
        s.cel_mut(0, 1).set(0, 0, [255, 0, 0, 255]);
        s.merge_down(1);
        assert_eq!(s.layers.len(), 1);
        assert_eq!(s.cel(0, 0).get(0, 0), [255, 0, 0, 255]);
    }

    #[test]
    fn opacity_scales_compositing() {
        let mut s = Sprite::new(1, 1);
        s.cel_mut(0, 0).set(0, 0, [200, 100, 50, 255]);
        s.layers[0].opacity = 128;
        assert_eq!(s.composite(0).get(0, 0)[3], 128);
        assert_eq!(s.sample(0, 0, 0)[3], 128);
    }

    #[test]
    fn move_layer_and_frame() {
        let mut s = Sprite::new(1, 1);
        s.insert_layer(1, Layer::new("B"), None);
        s.insert_layer(2, Layer::new("C"), None);
        s.move_layer(0, 2);
        let names: Vec<_> = s.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["B", "C", "Layer 1"]);
        s.frames.push(Frame { duration: 7, cels: vec![Image::new(1, 1); 3], hidden: Vec::new(), links: Vec::new() });
        s.move_frame(1, 0);
        assert_eq!(s.frames[0].duration, 7);
    }
}
