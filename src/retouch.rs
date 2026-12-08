use image::{Rgba, RgbaImage};

type Pos = (i32, i32);
type Color = [f32; 4];

struct Hole<'a> {
    mask: &'a [u8],
    width: i32,
    height: i32,
    // Inclusive bounds of the missing pixels.
    lo: Pos,
    hi: Pos,
}

impl Hole<'_> {
    fn valid(&self, (x, y): Pos) -> bool {
        x >= 0 && y >= 0 && x < self.width && y < self.height
    }

    fn missing(&self, (x, y): Pos) -> bool {
        self.mask[(y * self.width + x) as usize] != 0
    }

    fn rim(&self) -> Vec<Pos> {
        let mut rim = Vec::new();
        for y in (self.lo.1 - 1).max(0)..=(self.hi.1 + 1).min(self.height - 1) {
            for x in (self.lo.0 - 1).max(0)..=(self.hi.0 + 1).min(self.width - 1) {
                if !self.missing((x, y))
                    && [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                        .into_iter()
                        .any(|p| self.valid(p) && self.missing(p))
                {
                    rim.push((x, y));
                }
            }
        }
        rim
    }

    // A single translation keeps recurring patterns in phase across the entire hole.
    // Require the complete rim to agree before allowing a copy.
    fn texture_offset(&self, img: &RgbaImage, rim: &[Pos]) -> Option<Pos> {
        let w = self.hi.0 - self.lo.0 + 1;
        let h = self.hi.1 - self.lo.1 + 1;
        const RANGE: i32 = 64;
        if w.min(h) > RANGE {
            return None;
        }
        let first = img[(rim[0].0 as u32, rim[0].1 as u32)];
        let same = |a: Rgba<u8>, b: Rgba<u8>| a == b || (a[3] == 0 && b[3] == 0);
        if rim
            .iter()
            .all(|&(x, y)| same(img[(x as u32, y as u32)], first))
        {
            return None;
        }

        let mut candidates = Vec::new();
        for dy in (-RANGE).max(-self.lo.1)..=RANGE.min(self.height - 1 - self.hi.1) {
            for dx in (-RANGE).max(-self.lo.0)..=RANGE.min(self.width - 1 - self.hi.0) {
                if dx.abs() >= w || dy.abs() >= h {
                    candidates.push((dx, dy));
                }
            }
        }
        candidates.sort_unstable_by_key(|&(dx, dy)| dx * dx + dy * dy);
        candidates.into_iter().find(|&(dx, dy)| {
            let matches = |&(x, y): &Pos| {
                let q = (x + dx, y + dy);
                self.valid(q)
                    && !self.missing(q)
                    && same(img[(x as u32, y as u32)], img[(q.0 as u32, q.1 as u32)])
            };
            rim.iter().step_by((rim.len() / 16).max(1)).all(matches) && rim.iter().all(matches)
        })
    }

    // Sample the material behind a narrow remnant of the cut object's outline.
    // Keep the opacity of the actual rim, including anti-aliased sprite edges.
    fn material(&self, img: &RgbaImage, (x, y): Pos, step: i32) -> Color {
        let center = img[(x as u32, y as u32)];
        let alpha = center[3] as f32 / 255.;
        if alpha == 0. {
            return [0.; 4];
        }
        let mut colors = [center; 49];
        let mut n = 0;
        for j in -3..=3 {
            for i in -3..=3 {
                if i * i + j * j > 10 {
                    continue;
                }
                let (dx, dy) = (i * step, j * step);
                let q = (x + dx, y + dy);
                let mid = (x + dx / 2, y + dy / 2);
                if !self.valid(q) || self.missing(q) || self.missing(mid) {
                    continue;
                }
                let color = img[(q.0 as u32, q.1 as u32)];
                if color[3].abs_diff(center[3]) > 48
                    || img[(mid.0 as u32, mid.1 as u32)][3].abs_diff(center[3]) > 48
                {
                    continue;
                }
                colors[n] = color;
                n += 1;
            }
        }
        let (_, median, _) = colors[..n].select_nth_unstable_by_key(n / 2, |p| {
            3 * u32::from(p[0]) + 6 * u32::from(p[1]) + u32::from(p[2])
        });
        [
            median[0] as f32 * alpha,
            median[1] as f32 * alpha,
            median[2] as f32 * alpha,
            center[3] as f32,
        ]
    }
}

// Accumulate the original rim on successively coarser grids. Interpolate back down
// so the interior gets a continuous color field even when it has no nearby donor.
struct Field {
    width: usize,
    height: usize,
    colors: Vec<Color>,
    counts: Vec<u32>,
}

impl Field {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            colors: vec![[0.; 4]; width * height],
            counts: vec![0; width * height],
        }
    }

    fn add(&mut self, x: usize, y: usize, sum: Color, count: u32) {
        let i = y * self.width + x;
        for (out, v) in self.colors[i].iter_mut().zip(sum) {
            *out += v;
        }
        self.counts[i] += count;
    }

    fn complete(&mut self) {
        let mut coarse = Self::new(self.width.div_ceil(2), self.height.div_ceil(2));
        for (i, color) in self.colors.iter_mut().enumerate() {
            let count = self.counts[i];
            if count > 0 {
                coarse.add(i % self.width / 2, i / self.width / 2, *color, count);
                for v in color {
                    *v /= count as f32;
                }
            }
        }
        if self.counts.contains(&0) {
            coarse.complete();
            for (i, color) in self.colors.iter_mut().enumerate() {
                if self.counts[i] == 0 {
                    *color = coarse.interpolate(i % self.width, i / self.width);
                }
            }
            // Relax the interpolated cells to remove seams between scales.
            for _ in 0..3 {
                for parity in 0..2 {
                    for y in 0..self.height {
                        for x in ((y + parity) % 2..self.width).step_by(2) {
                            let i = y * self.width + x;
                            if self.counts[i] != 0 {
                                continue;
                            }
                            let neighbors = [
                                y * self.width + x.saturating_sub(1),
                                y * self.width + (x + 1).min(self.width - 1),
                                y.saturating_sub(1) * self.width + x,
                                (y + 1).min(self.height - 1) * self.width + x,
                            ];
                            self.colors[i] = std::array::from_fn(|c| {
                                neighbors.iter().map(|&n| self.colors[n][c]).sum::<f32>() * 0.25
                            });
                        }
                    }
                }
            }
        }
    }

    // Map a fine pixel center to the surrounding coarse pixel centers.
    fn interpolate(&self, x: usize, y: usize) -> Color {
        let axis = |v: usize, limit: usize| {
            let base = v / 2;
            let other = if v % 2 == 0 {
                base.saturating_sub(1)
            } else {
                (base + 1).min(limit - 1)
            };
            (base, other)
        };
        let (x0, x1) = axis(x, self.width);
        let (y0, y1) = axis(y, self.height);
        let a = self.colors[y0 * self.width + x0];
        let b = self.colors[y0 * self.width + x1];
        let c = self.colors[y1 * self.width + x0];
        let d = self.colors[y1 * self.width + x1];
        std::array::from_fn(|k| (9. * a[k] + 3. * b[k] + 3. * c[k] + d[k]) / 16.)
    }
}

pub fn heal(img: &mut RgbaImage, mask: &[u8]) -> bool {
    let width = img.width() as i32;
    let height = img.height() as i32;
    let mut hole = Hole {
        mask,
        width,
        height,
        lo: (width, height),
        hi: (-1, -1),
    };
    for (y, row) in mask.chunks_exact(width as usize).enumerate() {
        if let Some(l) = row.iter().position(|&m| m != 0) {
            let r = row.iter().rposition(|&m| m != 0).unwrap();
            hole.lo = (hole.lo.0.min(l as i32), hole.lo.1.min(y as i32));
            hole.hi = (hole.hi.0.max(r as i32), y as i32);
        }
    }
    if hole.hi.0 < 0 {
        return false;
    }
    let rim = hole.rim();
    if rim.is_empty() {
        return false;
    }
    if let Some((dx, dy)) = hole.texture_offset(img, &rim) {
        for y in hole.lo.1..=hole.hi.1 {
            for x in hole.lo.0..=hole.hi.0 {
                if hole.missing((x, y)) {
                    img[(x as u32, y as u32)] = img[((x + dx) as u32, (y + dy) as u32)];
                }
            }
        }
        return true;
    }
    let origin = (hole.lo.0 - 1, hole.lo.1 - 1);
    let w = (hole.hi.0 - origin.0 + 2) as usize;
    let h = (hole.hi.1 - origin.1 + 2) as usize;
    let step = (w.min(h) as i32 / 16).clamp(1, 4);
    let mut field = Field::new(w.div_ceil(2), h.div_ceil(2));
    for (x, y) in rim {
        field.add(
            (x - origin.0) as usize / 2,
            (y - origin.1) as usize / 2,
            hole.material(img, (x, y), step),
            1,
        );
    }
    field.complete();
    for y in hole.lo.1..=hole.hi.1 {
        for x in hole.lo.0..=hole.hi.0 {
            if hole.missing((x, y)) {
                let color = field.interpolate((x - origin.0) as usize, (y - origin.1) as usize);
                let a = color[3].round() as u8;
                img[(x as u32, y as u32)] = if a == 0 {
                    crate::paint::CLEAR
                } else {
                    Rgba([
                        (color[0] * 255. / color[3]).round() as u8,
                        (color[1] * 255. / color[3]).round() as u8,
                        (color[2] * 255. / color[3]).round() as u8,
                        a,
                    ])
                };
            }
        }
    }
    true
}

pub fn blend(base: Rgba<u8>, sample: Rgba<u8>, amount: u8) -> Rgba<u8> {
    if amount == 255 {
        return sample;
    }
    let a = u32::from(base[3]) * (255 - u32::from(amount));
    let b = u32::from(sample[3]) * u32::from(amount);
    let total = a + b;
    if total == 0 {
        return crate::paint::CLEAR;
    }
    let mut out = base;
    for c in 0..3 {
        out[c] = ((a * u32::from(base[c]) + b * u32::from(sample[c]) + total / 2) / total) as u8;
    }
    out[3] = ((total + 127) / 255) as u8;
    out
}

#[derive(Clone, Copy)]
pub enum Stamp {
    Source(Pos),
    Offset(Pos),
}

impl Stamp {
    pub fn source_at(self, target: Pos) -> Pos {
        match self {
            Self::Source(p) => p,
            Self::Offset((dx, dy)) => (target.0 + dx, target.1 + dy),
        }
    }

    pub fn sample(self, initial: &RgbaImage, x: u32, y: u32, amount: u8) -> Option<Rgba<u8>> {
        let (sx, sy) = self.source_at((x as i32, y as i32));
        let pixel = initial.get_pixel_checked(sx as u32, sy as u32)?;
        Some(blend(initial[(x, y)], *pixel, amount))
    }
}

pub fn stroke(
    mut doc: crate::Document,
    mask: Vec<u8>,
) -> anyhow::Result<crate::region::ProcessedEdit> {
    let initial = doc.layers[doc.active].pixels.clone();
    let image = doc.pixels();
    anyhow::ensure!(
        heal(image, &mask),
        "Нет области или образца для восстановления"
    );
    for ((out, base), amount) in image.pixels_mut().zip(initial.pixels()).zip(mask) {
        if amount > 0 && amount < 255 {
            *out = blend(*base, *out, amount);
        }
    }
    Ok(crate::region::ProcessedEdit {
        document: doc,
        status: "Ретушь применена",
    })
}
