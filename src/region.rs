//! Canvas-space selection and cropped RGBA fragments.
use crate::paint::{CLEAR, Document};
use image::RgbaImage;
use std::sync::Arc;

#[derive(Clone)]
pub struct Region {
    pub bits: Vec<u8>,
    pub bounds: [u32; 4],
    pub edges: Vec<([u32; 2], [u32; 2])>,
}
impl Region {
    pub fn new(bits: Vec<u8>, w: u32, h: u32) -> Option<Arc<Self>> {
        let mut bounds = [w, h, 0, 0];
        for (i, &bit) in bits.iter().enumerate() {
            if bit != 0 {
                let x = i as u32 % w;
                let y = i as u32 / w;
                bounds = [
                    bounds[0].min(x),
                    bounds[1].min(y),
                    bounds[2].max(x + 1),
                    bounds[3].max(y + 1),
                ];
            }
        }
        if bounds[2] == 0 {
            return None;
        }
        let filled = |x: i32, y: i32| {
            x >= 0
                && y >= 0
                && x < w as i32
                && y < h as i32
                && bits[y as usize * w as usize + x as usize] != 0
        };
        let [l, t, r, b] = bounds;
        let mut edges = Vec::new();
        for y in t..=b {
            let mut start = None;
            for x in l..=r {
                let border = x < r && filled(x as i32, y as i32) != filled(x as i32, y as i32 - 1);
                if border {
                    start.get_or_insert(x);
                } else if let Some(a) = start.take() {
                    edges.push(([a, y], [x, y]));
                }
            }
        }
        for x in l..=r {
            let mut start = None;
            for y in t..=b {
                let border = y < b && filled(x as i32, y as i32) != filled(x as i32 - 1, y as i32);
                if border {
                    start.get_or_insert(y);
                } else if let Some(a) = start.take() {
                    edges.push(([x, a], [x, y]));
                }
            }
        }
        Some(Arc::new(Self {
            bits,
            bounds,
            edges,
        }))
    }
}
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Combine {
    #[default]
    Replace,
    Add,
    Subtract,
}
#[derive(Clone)]
pub struct Fragment {
    pub pixels: RgbaImage,
    pub mask: Vec<u8>,
    pub origin: [i32; 2],
}
impl Fragment {
    pub fn center_on(&mut self, doc: &Document) {
        self.origin = [
            (doc.w as i32 - self.pixels.width() as i32) / 2,
            (doc.h as i32 - self.pixels.height() as i32) / 2,
        ];
    }
    pub fn extract(d: &Document) -> Self {
        let [l, t, r, b] = d.region.as_ref().map_or([0, 0, d.w, d.h], |s| s.bounds);
        let mut pixels = RgbaImage::new(r - l, b - t);
        let mut mask = Vec::with_capacity((r - l) as usize * (b - t) as usize);
        for (x, y, p) in pixels.enumerate_pixels_mut() {
            let inside = d.includes(l + x, t + y);
            if inside {
                *p = d.layers[d.active].pixels[(l + x, t + y)];
            }
            mask.push(inside as u8);
        }
        Self {
            pixels,
            mask,
            origin: [l as i32, t as i32],
        }
    }
    pub fn paste(&self, img: &mut RgbaImage, dx: i32, dy: i32) -> Vec<u8> {
        let w = img.width();
        let mut selected = vec![0; (w * img.height()) as usize];
        for (x, y, p) in self.pixels.enumerate_pixels() {
            let tx = self.origin[0] + x as i32 + dx;
            let ty = self.origin[1] + y as i32 + dy;
            if tx >= 0
                && ty >= 0
                && tx < w as i32
                && ty < img.height() as i32
                && self.mask[(y * self.pixels.width() + x) as usize] != 0
            {
                crate::paint::over(&mut img[(tx as u32, ty as u32)], *p);
                selected[ty as usize * w as usize + tx as usize] = 1;
            }
        }
        selected
    }
}
#[derive(Clone, Copy)]
pub struct Transform {
    pub scale: [f32; 2],
    pub angle: f32,
    pub mirror: [bool; 2],
}
impl Default for Transform {
    fn default() -> Self {
        Self {
            scale: [100., 100.],
            angle: 0.,
            mirror: [false; 2],
        }
    }
}
pub struct ProcessedEdit {
    pub document: Document,
    pub status: &'static str,
}

impl Document {
    pub fn includes(&self, x: u32, y: u32) -> bool {
        self.region
            .as_ref()
            .is_none_or(|r| r.bits[(y * self.w + x) as usize] != 0)
    }
    pub fn editable(&self) -> bool {
        let l = &self.layers[self.active];
        l.visible && !l.locked
    }
    pub fn clear_area(&mut self) {
        let region = self.region.clone();
        for (i, p) in self.pixels().pixels_mut().enumerate() {
            if region.as_ref().is_none_or(|r| r.bits[i] != 0) {
                *p = CLEAR;
            }
        }
    }
    pub fn select(&mut self, mut bits: Vec<u8>, mode: Combine) {
        if mode != Combine::Replace {
            for (i, b) in bits.iter_mut().enumerate() {
                let old = self.region.as_ref().map_or(0, |r| r.bits[i]);
                *b = if mode == Combine::Add {
                    old | *b
                } else {
                    old & (1 - *b)
                };
            }
        }
        self.region = Region::new(bits, self.w, self.h);
    }
    pub fn spine_part(mut self, grow: bool, heal: bool) -> anyhow::Result<ProcessedEdit> {
        anyhow::ensure!(self.editable(), "Слой скрыт или заблокирован");
        anyhow::ensure!(grow || self.can_add(), "Достигнут лимит памяти для слоёв");
        let region = self
            .region
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Выделите область на слое"))?;
        let mask = region.bits.clone();
        let mut background_unrestored = false;
        if grow {
            anyhow::ensure!(
                crate::paint::grow_edge(self.pixels(), mask),
                "Обведите прозрачную область вплотную к краю детали"
            );
        } else {
            let part = Fragment::extract(&self);
            anyhow::ensure!(
                part.pixels.pixels().any(|p| p[3] != 0),
                "В выделении нет пикселей активного слоя"
            );
            let mut pixels = RgbaImage::new(self.w, self.h);
            image::imageops::replace(
                &mut pixels,
                &part.pixels,
                part.origin[0].into(),
                part.origin[1].into(),
            );
            self.clear_area();
            if heal {
                background_unrestored = !crate::retouch::heal(self.pixels(), &mask);
            }
            let opacity = self.layers[self.active].opacity;
            self.insert(pixels, format!("Деталь {}", self.layers.len()));
            self.layers[self.active].opacity = opacity;
        }
        self.region = None;
        Ok(ProcessedEdit {
            document: self,
            status: if background_unrestored {
                "Деталь вырезана. Восстановить фон не удалось"
            } else {
                "Деталь обработана"
            },
        })
    }
    pub fn transform(&mut self, tr: Transform, offset: [i32; 2]) {
        let part = Fragment::extract(self);
        let selected = self.region.is_some();
        self.clear_area();
        let (pw, ph) = part.pixels.dimensions();
        let (w, h) = (self.w, self.h);
        let mut mask = vec![0; (w * h) as usize];
        let img = self.pixels();
        let (sin, cos) = tr.angle.to_radians().sin_cos();
        let sx = tr.scale[0] / 100. * if tr.mirror[0] { -1. } else { 1. };
        let sy = tr.scale[1] / 100. * if tr.mirror[1] { -1. } else { 1. };
        let center = [
            part.origin[0] as f32 + pw as f32 / 2. + offset[0] as f32,
            part.origin[1] as f32 + ph as f32 / 2. + offset[1] as f32,
        ];
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as f32 + 0.5 - center[0], y as f32 + 0.5 - center[1]);
                let u = ((dx * cos + dy * sin) / sx + pw as f32 / 2.).floor() as i32;
                let v = ((-dx * sin + dy * cos) / sy + ph as f32 / 2.).floor() as i32;
                if u >= 0
                    && v >= 0
                    && u < pw as i32
                    && v < ph as i32
                    && part.mask[v as usize * pw as usize + u as usize] != 0
                {
                    crate::paint::over(&mut img[(x, y)], part.pixels[(u as u32, v as u32)]);
                    mask[(y * w + x) as usize] = 1;
                }
            }
        }
        if selected {
            self.region = Region::new(mask, w, h);
        }
    }
}
