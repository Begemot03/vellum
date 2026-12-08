use super::*;
#[derive(Clone, Copy)]
pub enum Glyph {
    Tool(Tool),
    Eye(bool),
    Lock(bool),
    New,
    Copy,
    Trash,
    Merge,
    Undo,
    Redo,
    Swap,
    Reset,
}
pub fn icon(ui: &mut Ui, g: Glyph, selected: bool, hint: &str) -> Response {
    let r = ui.add(Button::new("").min_size(vec2(32., 30.)).selected(selected));
    let color = if !ui.is_enabled() {
        Color32::from_gray(138)
    } else if selected {
        ACCENT
    } else {
        ui.visuals().text_color()
    };
    let p = ui.painter();
    let point = |x: f32, y: f32| r.rect.center() + vec2(x - 8., y - 8.);
    let st = Stroke::new(1.55_f32, color);
    let path = |coords: &[(f32, f32)]| {
        p.add(Shape::line(
            coords.iter().map(|&(x, y)| point(x, y)).collect(),
            st,
        ));
    };
    let rect = |a, b, c, d| {
        p.rect_stroke(
            Rect::from_two_pos(point(a, b), point(c, d)),
            1.,
            st,
            StrokeKind::Middle,
        );
    };
    let circle = |x, y, rad| {
        p.circle_stroke(point(x, y), rad, st);
    };
    match g {
        Glyph::Tool(Tool::Brush) => {
            path(&[
                (2., 14.),
                (3., 10.),
                (11., 2.),
                (14., 5.),
                (6., 13.),
                (2., 14.),
            ]);
            path(&[(4., 9.), (7., 12.)]);
        }
        Glyph::Tool(Tool::Eraser) => {
            path(&[
                (2., 10.),
                (10., 2.),
                (15., 7.),
                (8., 14.),
                (6., 14.),
                (2., 10.),
            ]);
            path(&[(6., 6.), (11., 11.)]);
        }
        Glyph::Tool(Tool::Retouch) => {
            circle(8., 4., 2.5);
            path(&[
                (7., 6.5),
                (7., 9.),
                (3., 10.),
                (2., 13.),
                (14., 13.),
                (13., 10.),
                (9., 9.),
                (9., 6.5),
            ]);
        }
        Glyph::Tool(Tool::Bucket) => {
            path(&[
                (2., 8.),
                (8., 2.),
                (14., 8.),
                (8., 14.),
                (2., 8.),
                (14., 8.),
            ]);
            path(&[(5., 1.), (9., 5.)]);
        }
        Glyph::Tool(Tool::Picker) => {
            path(&[
                (2., 14.),
                (3., 10.),
                (10., 3.),
                (13., 6.),
                (6., 13.),
                (2., 14.),
            ]);
            path(&[(8., 2.), (14., 8.)]);
        }
        Glyph::Tool(Tool::Lasso) => {
            circle(8., 6., 5.);
            path(&[(6., 10.), (4., 12.), (5., 14.), (9., 14.)]);
        }
        Glyph::Tool(Tool::Marquee) => {
            for (x, y, s, t) in [
                (1., 1., 1., 1.),
                (15., 1., -1., 1.),
                (15., 15., -1., -1.),
                (1., 15., 1., -1.),
            ] {
                path(&[(x + s * 4., y), (x, y), (x, y + t * 4.)]);
            }
        }
        Glyph::Tool(Tool::Move) => {
            path(&[(1., 8.), (15., 8.)]);
            path(&[(8., 1.), (8., 15.)]);
            for (x, y, a, b) in [
                (1., 8., 1., 0.),
                (15., 8., -1., 0.),
                (8., 1., 0., 1.),
                (8., 15., 0., -1.),
            ] {
                path(&[
                    (x + 3. * (a - b), y + 3. * (a + b)),
                    (x, y),
                    (x + 3. * (a + b), y + 3. * (b - a)),
                ]);
            }
        }
        Glyph::Tool(Tool::Hand) => {
            path(&[
                (4., 13.),
                (1., 7.),
                (3., 6.),
                (5., 9.),
                (5., 3.),
                (7., 3.),
                (7., 7.),
                (7., 1.),
                (9., 1.),
                (9., 7.),
                (10., 2.),
                (12., 3.),
                (12., 8.),
                (14., 5.),
                (15., 7.),
                (13., 13.),
                (11., 15.),
                (6., 15.),
                (4., 13.),
            ]);
        }
        Glyph::Tool(Tool::Text) => {
            path(&[(2., 5.), (2., 2.), (14., 2.), (14., 5.)]);
            path(&[(8., 2.), (8., 14.)]);
            path(&[(5., 14.), (11., 14.)]);
        }
        Glyph::Tool(Tool::Line) => path(&[(2., 14.), (14., 2.)]),
        Glyph::Tool(Tool::Rect) => rect(1., 3., 15., 13.),
        Glyph::Tool(Tool::Ellipse) => {
            p.add(epaint::EllipseShape::stroke(
                point(8., 8.),
                vec2(7., 5.),
                st,
            ));
        }
        Glyph::Eye(on) => {
            path(&[
                (1., 8.),
                (5., 4.),
                (11., 4.),
                (15., 8.),
                (11., 12.),
                (5., 12.),
                (1., 8.),
            ]);
            circle(8., 8., 2.);
            if !on {
                path(&[(1., 15.), (15., 1.)]);
            }
        }
        Glyph::Lock(on) => {
            rect(3., 7., 13., 15.);
            if on {
                path(&[
                    (5., 7.),
                    (5., 4.),
                    (6., 2.),
                    (10., 2.),
                    (11., 4.),
                    (11., 7.),
                ]);
            } else {
                path(&[(7., 7.), (7., 4.), (8., 2.), (12., 2.), (14., 4.)]);
            }
        }
        Glyph::New => {
            path(&[(2., 8.), (14., 8.)]);
            path(&[(8., 2.), (8., 14.)]);
        }
        Glyph::Copy => {
            rect(5., 5., 14., 14.);
            path(&[(2., 11.), (2., 2.), (11., 2.)]);
        }
        Glyph::Trash => {
            path(&[(2., 4.), (14., 4.)]);
            rect(4., 5., 12., 14.);
            path(&[(6., 2.), (10., 2.)]);
        }
        Glyph::Merge => {
            path(&[(8., 1.), (8., 10.), (4., 6.)]);
            path(&[(8., 10.), (12., 6.)]);
            path(&[(2., 12.), (2., 15.), (14., 15.), (14., 12.)]);
        }
        Glyph::Undo | Glyph::Redo => {
            let x = |v| if matches!(g, Glyph::Redo) { 16. - v } else { v };
            path(&[(x(6.), 2.), (x(2.), 6.), (x(6.), 10.)]);
            path(&[(x(3.), 6.), (x(10.), 6.), (x(14.), 9.), (x(14.), 13.)]);
        }
        Glyph::Swap => {
            path(&[(1., 5.), (14., 5.), (11., 2.)]);
            path(&[(15., 11.), (2., 11.), (5., 14.)]);
        }
        Glyph::Reset => {
            p.rect_filled(
                Rect::from_two_pos(point(6., 6.), point(15., 15.)),
                1.,
                Color32::WHITE,
            );
            p.rect_filled(
                Rect::from_two_pos(point(1., 1.), point(10., 10.)),
                1.,
                Color32::BLACK,
            );
            rect(1., 1., 10., 10.);
        }
    }
    if r.has_focus() {
        p.rect_stroke(r.rect, 4., Stroke::new(1.2_f32, ACCENT), StrokeKind::Inside);
    }
    r.on_hover_text(hint).on_disabled_hover_text(hint)
}
