use super::*;
use ab_glyph::{Font, FontRef, ScaleFont, point};
pub fn write(d: &mut Document, text: &str, origin: Point, s: Settings, ink: [u8; 3]) {
    let font =
        FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT).expect("bundled editor font");
    let font = font.as_scaled(s.size);
    let (w, h) = (d.w, d.h);
    let region = d.region.clone();
    let pixels = d.pixels();
    for (line, content) in text.lines().enumerate() {
        let mut pen = point(
            origin.0,
            origin.1 + font.ascent() + line as f32 * (font.height() + font.line_gap()),
        );
        if pen.y - font.ascent() >= h as f32 {
            break;
        }
        let mut previous = None;
        for ch in content.chars() {
            let id = font.glyph_id(ch);
            if let Some(prev) = previous {
                pen.x += font.kern(prev, id);
            }
            if pen.x >= w as f32 {
                break;
            }
            if let Some(shape) = font.outline_glyph(id.with_scale_and_position(s.size, pen)) {
                let top = shape.px_bounds().min;
                shape.draw(|x, y, a| {
                    let x = top.x as i32 + x as i32;
                    let y = top.y as i32 + y as i32;
                    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
                        return;
                    }
                    if region
                        .as_ref()
                        .is_some_and(|r| r.bits[y as usize * w as usize + x as usize] == 0)
                    {
                        return;
                    }
                    paint::over(
                        &mut pixels[(x as u32, y as u32)],
                        Rgba([
                            ink[0],
                            ink[1],
                            ink[2],
                            (a * s.opacity as f32 * 2.55).round() as u8,
                        ]),
                    );
                });
            }
            pen.x += font.h_advance(id);
            previous = Some(id);
        }
    }
}
