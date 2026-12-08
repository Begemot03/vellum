use crate::{
    Tool,
    paint::{Document, Point},
};
use image::Rgba;

#[derive(Clone, Copy)]
pub struct Settings {
    pub size: f32,
    pub opacity: u8,
    pub hardness: u8,
    pub stroke: bool,
    pub fill: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            size: 3.,
            opacity: 100,
            hardness: 100,
            stroke: true,
            fill: false,
        }
    }
}

pub fn draw(
    d: &mut Document,
    tool: Tool,
    a: Point,
    b: Point,
    s: Settings,
    ink: [u8; 3],
    paper: [u8; 3],
) {
    let half = s.size * 0.5;
    let center = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
    let radii = (
        (a.0 - b.0).abs().max(1.) * 0.5,
        (a.1 - b.1).abs().max(1.) * 0.5,
    );
    let delta = (b.0 - a.0, b.1 - a.1);
    let len = (delta.0 * delta.0 + delta.1 * delta.1).max(0.00001);
    let region = d.region.clone();
    let w = d.w;
    let bottom = (a.1.max(b.1) + half + 1.).ceil().min(d.h as f32) as u32;
    let right = (a.0.max(b.0) + half + 1.).ceil().min(w as f32) as u32;
    let img = d.pixels();
    for y in (a.1.min(b.1) - half - 1.).max(0.) as u32..bottom {
        for x in (a.0.min(b.0) - half - 1.).max(0.) as u32..right {
            if region
                .as_ref()
                .is_some_and(|r| r.bits[(y * w + x) as usize] == 0)
            {
                continue;
            }
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (dx, dy) = ((px - center.0).abs(), (py - center.1).abs());
            let dist = match tool {
                Tool::Line => {
                    let t = (((px - a.0) * delta.0 + (py - a.1) * delta.1) / len).clamp(0., 1.);
                    (px - a.0 - t * delta.0).hypot(py - a.1 - t * delta.1)
                }
                Tool::Ellipse => {
                    let u = dx / radii.0;
                    let v = dy / radii.1;
                    let k = u.hypot(v);
                    if k < 0.0001 {
                        -radii.0.min(radii.1)
                    } else {
                        k * (k - 1.) / (u / radii.0).hypot(v / radii.1)
                    }
                }
                _ => {
                    let q = (dx - radii.0, dy - radii.1);
                    q.0.max(0.).hypot(q.1.max(0.)) + q.0.max(q.1).min(0.)
                }
            };
            let stroke = if s.stroke || tool == Tool::Line {
                (half + 0.5 - dist.abs()).clamp(0., 1.)
            } else {
                0.
            };
            let fill = if s.fill && tool != Tool::Line {
                (0.5 - dist).clamp(0., 1.) * (1. - stroke)
            } else {
                0.
            };
            let coverage = stroke + fill;
            if coverage == 0. {
                continue;
            }
            let mut c = [0; 4];
            for i in 0..3 {
                c[i] = ((ink[i] as f32 * stroke + paper[i] as f32 * fill) / coverage).round() as u8;
            }
            c[3] = (coverage * s.opacity as f32 * 2.55).round() as u8;
            crate::paint::over(&mut img[(x, y)], Rgba(c));
        }
    }
}
