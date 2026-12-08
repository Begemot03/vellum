use image::{Rgba, RgbaImage};
use std::{collections::VecDeque, sync::Arc};

pub type Point = (f32, f32);
pub const CLEAR: Rgba<u8> = Rgba([0; 4]);

// Straight-alpha source-over with a single rounding step per channel.
pub fn over(dst: &mut Rgba<u8>, src: Rgba<u8>) {
    let a = src[3] as u32;
    if a == 0 {
        return;
    }
    if a == 255 || dst[3] == 0 {
        *dst = src;
        return;
    }
    let back = dst[3] as u32 * (255 - a);
    let alpha = a * 255 + back;
    for c in 0..3 {
        dst[c] = ((src[c] as u32 * a * 255 + dst[c] as u32 * back + alpha / 2) / alpha) as u8;
    }
    dst[3] = ((alpha + 127) / 255) as u8;
}
#[derive(Clone)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub opacity: u8,
    pub pixels: Arc<RgbaImage>,
}

impl Layer {
    pub fn pixel(&self, x: u32, y: u32) -> Rgba<u8> {
        let mut p = self.pixels[(x, y)];
        p[3] = ((p[3] as u32 * self.opacity as u32 + 50) / 100) as u8;
        p
    }
    pub fn composite(&self, out: &mut RgbaImage) {
        for (x, y, p) in out.enumerate_pixels_mut() {
            over(p, self.pixel(x, y));
        }
    }
}
#[derive(Clone)]
pub struct Document {
    pub region: Option<Arc<crate::region::Region>>,
    pub title: String,
    pub revision: u64,
    pub layers: Vec<Layer>,
    pub active: usize,
    pub w: u32,
    pub h: u32,
}

impl Document {
    pub fn from_image(img: RgbaImage, name: String) -> Self {
        Self {
            region: None,
            title: "Без названия".into(),
            revision: 0,
            w: img.width(),
            h: img.height(),
            active: 0,
            layers: vec![Layer {
                name,
                visible: true,
                locked: false,
                opacity: 100,
                pixels: Arc::new(img),
            }],
        }
    }
    pub fn pixels(&mut self) -> &mut RgbaImage {
        Arc::make_mut(&mut self.layers[self.active].pixels)
    }
    pub fn can_add(&self) -> bool {
        self.layers.len() < 128
            && (self.layers.len() + 1) as u64 * self.w as u64 * self.h as u64 <= 96 * 1024 * 1024
    }
    pub fn insert(&mut self, img: RgbaImage, name: String) {
        self.active += 1;
        self.layers.insert(
            self.active,
            Layer {
                name,
                visible: true,
                locked: false,
                opacity: 100,
                pixels: Arc::new(img),
            },
        );
    }
    pub fn flatten(&self) -> RgbaImage {
        let mut result = RgbaImage::new(self.w, self.h);
        for layer in self.layers.iter().filter(|l| l.visible) {
            layer.composite(&mut result);
        }
        result
    }
}

pub struct Brush {
    pub diameter: f32,
    pub hardness: u8,
    pub opacity: u8,
}
impl Brush {
    pub fn line(
        &self,
        dimensions: (u32, u32),
        mask: &mut [u8],
        selection: Option<&[u8]>,
        a: Point,
        b: Point,
        mut apply: impl FnMut(u32, u32, u8),
    ) -> [u32; 4] {
        let r = self.diameter / 2.;
        let bounds = |p: f32, limit: u32| p.clamp(0., limit as f32) as u32;
        let left = bounds((a.0.min(b.0) - r - 1.).floor(), dimensions.0);
        let top = bounds((a.1.min(b.1) - r - 1.).floor(), dimensions.1);
        let right = bounds((a.0.max(b.0) + r + 1.).ceil(), dimensions.0);
        let bottom = bounds((a.1.max(b.1) + r + 1.).ceil(), dimensions.1);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = (dx * dx + dy * dy).max(0.00001);
        let feather = (r * (1. - self.hardness as f32 / 100.)).max(1.);
        for y in top..bottom {
            // Only scan the span covered by the segment on this row.
            let span = if dy.abs() < 1. {
                left..right
            } else {
                let at = |sy: f32| a.0 + dx * ((sy - a.1) / dy).clamp(0., 1.);
                let x0 = at(y as f32 - r - 1.);
                let x1 = at(y as f32 + r + 2.);
                bounds((x0.min(x1) - r - 1.).floor(), dimensions.0)
                    ..bounds((x0.max(x1) + r + 1.).ceil(), dimensions.0)
            };
            for x in span {
                let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
                let t = ((px * dx + py * dy) / length).clamp(0., 1.);
                let coverage =
                    ((r + 0.5 - (px - dx * t).hypot(py - dy * t)) / feather).clamp(0., 1.);
                let amount = (coverage * self.opacity as f32 * 2.55).round() as u8;
                let index = (y * dimensions.0 + x) as usize;
                if amount <= mask[index] || selection.is_some_and(|s| s[index] == 0) {
                    continue;
                }
                mask[index] = amount;
                apply(x, y, amount);
            }
        }
        [left, top, right, bottom]
    }
}

fn neighbors(i: usize, w: usize, n: usize) -> impl Iterator<Item = usize> {
    [
        i.checked_sub(w),
        (i + w < n).then_some(i + w),
        (i % w > 0).then(|| i - 1),
        (i % w + 1 < w).then_some(i + 1),
    ]
    .into_iter()
    .flatten()
}

pub fn bucket(img: &mut RgbaImage, x: u32, y: u32, color: Rgba<u8>, selection: Option<&[u8]>) {
    let w = img.width() as usize;
    let n = w * img.height() as usize;
    let target = *img.get_pixel(x, y);
    if target == color || selection.is_some_and(|s| s[y as usize * w + x as usize] == 0) {
        return;
    }
    let mut q = VecDeque::from([y as usize * w + x as usize]);
    img.put_pixel(x, y, color);
    while let Some(i) = q.pop_front() {
        for j in neighbors(i, w, n) {
            if selection.is_some_and(|s| s[j] == 0) {
                continue;
            }
            let p = img.get_pixel_mut((j % w) as u32, (j / w) as u32);
            if *p == target || (p[3] == 0 && target[3] == 0 && color[3] > 0) {
                *p = color;
                q.push_back(j);
            }
        }
    }
}

pub fn polygon(w: u32, h: u32, points: &[Point]) -> Vec<u8> {
    let mut mask = vec![0; (w * h) as usize];
    let mut hits = Vec::new();
    if points.len() < 3 {
        return mask;
    }
    for y in 0..h {
        hits.clear();
        let scan = y as f32 + 0.5;
        for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
            if (a.1 > scan) != (b.1 > scan) {
                hits.push(a.0 + (scan - a.1) * (b.0 - a.0) / (b.1 - a.1));
            }
        }
        hits.sort_by(f32::total_cmp);
        for pair in hits.chunks_exact(2) {
            let bound = |v: f32| (v - 0.5).ceil().clamp(0., w as f32) as usize;
            let row = (y * w) as usize;
            mask[row + bound(pair[0])..row + bound(pair[1])].fill(1);
        }
    }
    mask
}

// March inward one ring at a time. Alpha-weighted sampling avoids dark fringes.
pub fn grow_edge(img: &mut RgbaImage, mut mask: Vec<u8>) -> bool {
    let w = img.width() as usize;
    let n = mask.len();
    for (m, p) in mask.iter_mut().zip(img.pixels()) {
        if p[3] > 0 {
            *m = 0;
        }
    }
    let source =
        |j: usize, mask: &[u8], img: &RgbaImage| mask[j] == 0 && img.as_raw()[j * 4 + 3] > 0;
    let mut front = Vec::new();
    for i in 0..n {
        if mask[i] == 1 && neighbors(i, w, n).any(|j| source(j, &mask, img)) {
            front.push(i);
            mask[i] = 2;
        }
    }
    let changed = !front.is_empty();
    let mut next = Vec::new();
    while !front.is_empty() {
        for &i in &front {
            let mut sum = [0u32; 4];
            let mut count = 0;
            for j in neighbors(i, w, n).filter(|&j| source(j, &mask, img)) {
                let p = &img.as_raw()[j * 4..j * 4 + 4];
                for c in 0..3 {
                    sum[c] += p[c] as u32 * p[3] as u32
                }
                sum[3] += p[3] as u32;
                count += 1;
            }
            let mut rgba = [0; 4];
            if sum[3] > 0 {
                for c in 0..3 {
                    rgba[c] = (sum[c] / sum[3]) as u8;
                }
                rgba[3] = (sum[3] / count) as u8;
            }
            img.put_pixel((i % w) as u32, (i / w) as u32, Rgba(rgba));
        }
        for &i in &front {
            mask[i] = 0;
        }
        next.clear();
        for &i in &front {
            for j in neighbors(i, w, n) {
                if mask[j] == 1 {
                    mask[j] = 2;
                    next.push(j);
                }
            }
        }
        std::mem::swap(&mut front, &mut next);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn growth_only_paints_inside_selection() {
        let mut img = RgbaImage::new(4, 1);
        let ink = Rgba([40, 120, 250, 255]);
        img.put_pixel(0, 0, ink);
        assert!(grow_edge(&mut img, vec![0, 1, 1, 0]));
        assert_eq!(*img.get_pixel(2, 0), ink);
        assert_eq!(*img.get_pixel(3, 0), CLEAR);
    }
}
