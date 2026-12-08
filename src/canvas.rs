use super::*;

const SAMPLING: TextureOptions = TextureOptions {
    minification: TextureFilter::Linear,
    ..TextureOptions::NEAREST
};
fn texture(ctx: &Context, img: &RgbaImage) -> TextureHandle {
    ctx.load_texture("pixels", color_image(img), SAMPLING)
}
fn color_image(img: &RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}
pub struct MovePreview {
    base: Option<TextureHandle>,
    part: TextureHandle,
    origin: Vec2,
    size: Vec2,
}
impl App {
    pub fn update_active_texture(&mut self) {
        let i = self.doc.active;
        if let Some(texture) = self.textures.get_mut(i) {
            texture.set(color_image(&self.doc.layers[i].pixels), SAMPLING);
        }
    }
    pub fn sync_textures(&mut self, ctx: &Context) {
        if self.textures.len() != self.doc.layers.len() {
            self.textures = self
                .doc
                .layers
                .iter()
                .map(|l| texture(ctx, &l.pixels))
                .collect();
        }
    }
    fn begin(&mut self, ctx: &Context, p: Point, m: Modifiers) {
        self.last = None;
        self.origin = Some(p);
        self.end = Some(p);
        self.drawing = true;
        let free = matches!(self.tool, Tool::Marquee | Tool::Lasso | Tool::Picker);
        if !free && !self.doc.editable() {
            self.status = "Слой скрыт или заблокирован".into();
            self.cancel_gesture();
            return;
        }
        let (x, y) = (p.0 as u32, p.1 as u32);
        match self.tool {
            Tool::Retouch if m.alt => {
                self.stamp = Some(retouch::Stamp::Source((x as i32, y as i32)));
                self.cancel_gesture();
            }
            Tool::Brush | Tool::Eraser | Tool::Retouch => {
                if self.tool == Tool::Retouch && self.stamp.is_none() {
                    self.retouch_preview = Some(ctx.load_texture(
                        "retouch mask",
                        ColorImage::new(
                            [self.doc.w as usize, self.doc.h as usize],
                            Color32::TRANSPARENT,
                        ),
                        SAMPLING,
                    ));
                } else {
                    if self.tool == Tool::Retouch
                        && let Some(retouch::Stamp::Source((sx, sy))) = self.stamp
                    {
                        self.stamp = Some(retouch::Stamp::Offset((sx - x as i32, sy - y as i32)));
                    }
                    self.checkpoint();
                }
                self.coverage.clear();
                self.coverage.resize((self.doc.w * self.doc.h) as usize, 0);
            }
            Tool::Marquee | Tool::Lasso => {
                self.gesture_mode = if m.alt {
                    Combine::Subtract
                } else if m.shift {
                    Combine::Add
                } else {
                    self.combine
                };
                self.poly.clear();
            }
            Tool::Text => {
                self.text_entry = Some((p, String::new()));
                self.cancel_gesture();
            }
            Tool::Picker => {
                let mut pixel = paint::CLEAR;
                for l in self.doc.layers.iter().filter(|l| l.visible) {
                    paint::over(&mut pixel, l.pixel(x, y));
                }
                if pixel[3] > 0 {
                    self.ink = [pixel[0], pixel[1], pixel[2]];
                }
                self.cancel_gesture();
            }
            Tool::Bucket => {
                let color = Rgba([self.ink[0], self.ink[1], self.ink[2], 255]);
                if self.doc.includes(x, y)
                    && self.doc.layers[self.doc.active].pixels[(x, y)] != color
                {
                    self.checkpoint();
                    let region = self.doc.region.clone();
                    paint::bucket(
                        self.doc.pixels(),
                        x,
                        y,
                        color,
                        region.as_ref().map(|r| r.bits.as_slice()),
                    );
                    self.update_active_texture();
                }
                self.cancel_gesture();
            }
            Tool::Move => {
                self.sync_textures(ctx);
                let preview = if self.doc.region.is_some() {
                    let part = Fragment::extract(&self.doc);
                    let mut base = self.doc.clone();
                    base.clear_area();
                    MovePreview {
                        base: Some(texture(ctx, &base.layers[base.active].pixels)),
                        part: texture(ctx, &part.pixels),
                        origin: vec2(part.origin[0] as f32, part.origin[1] as f32),
                        size: vec2(part.pixels.width() as f32, part.pixels.height() as f32),
                    }
                } else {
                    MovePreview {
                        base: None,
                        part: self.textures[self.doc.active].clone(),
                        origin: Vec2::ZERO,
                        size: vec2(self.doc.w as f32, self.doc.h as f32),
                    }
                };
                self.move_preview = Some(preview);
            }
            _ => {}
        }
    }
    fn stroke(&mut self, p: Point) -> [u32; 4] {
        let from = self.last.unwrap_or(p);
        let s = self.settings[self.tool as usize];
        let region = self.doc.region.clone();
        let brush = paint::Brush {
            diameter: s.size,
            opacity: s.opacity,
            hardness: s.hardness,
        };
        let dimensions = (self.doc.w, self.doc.h);
        let selection = region.as_ref().map(|r| r.bits.as_slice());
        if self.retouch_preview.is_some() {
            return brush.line(
                dimensions,
                &mut self.coverage,
                selection,
                from,
                p,
                |_, _, _| {},
            );
        }
        let initial = &self.undo.last().expect("active stroke").layers[self.doc.active].pixels;
        let img = self.doc.pixels();
        brush.line(
            dimensions,
            &mut self.coverage,
            selection,
            from,
            p,
            |x, y, amount| {
                let mut pixel = initial[(x, y)];
                match self.tool {
                    Tool::Retouch => {
                        if let Some(sample) = self
                            .stamp
                            .and_then(|stamp| stamp.sample(initial, x, y, amount))
                        {
                            img[(x, y)] = sample;
                        }
                    }
                    Tool::Eraser => {
                        pixel[3] = (pixel[3] as f32 * (1. - amount as f32 / 255.)).round() as u8;
                        img[(x, y)] = pixel;
                    }
                    _ => {
                        paint::over(
                            &mut pixel,
                            Rgba([self.ink[0], self.ink[1], self.ink[2], amount]),
                        );
                        img[(x, y)] = pixel;
                    }
                }
            },
        )
    }
    fn finish(&mut self) {
        if let (Some(a), Some(b)) = (self.origin, self.end) {
            match self.tool {
                Tool::Lasso | Tool::Marquee => {
                    let mask = if self.tool == Tool::Lasso {
                        paint::polygon(self.doc.w, self.doc.h, &self.poly)
                    } else {
                        let mut bits = vec![0; (self.doc.w * self.doc.h) as usize];
                        let (l, r) = (
                            a.0.min(b.0).floor() as u32,
                            (a.0.max(b.0).floor() as u32 + 1).min(self.doc.w),
                        );
                        let (t, b) = (
                            a.1.min(b.1).floor() as u32,
                            (a.1.max(b.1).floor() as u32 + 1).min(self.doc.h),
                        );
                        for y in t..b {
                            bits[(y * self.doc.w + l) as usize..(y * self.doc.w + r) as usize]
                                .fill(1);
                        }
                        bits
                    };
                    self.snapshot();
                    self.doc.select(mask, self.gesture_mode);
                }
                Tool::Retouch if self.retouch_preview.is_some() => {
                    let doc = self.doc.clone();
                    let mask = std::mem::take(&mut self.coverage);
                    self.status = "Восстановление мазка…".into();
                    self.repair_job = Some(std::thread::spawn(move || retouch::stroke(doc, mask)));
                }
                Tool::Move => {
                    let delta = [(b.0 - a.0).round() as i32, (b.1 - a.1).round() as i32];
                    if delta != [0, 0] {
                        self.apply_transform(Transform::default(), delta);
                    }
                }
                Tool::Line | Tool::Rect | Tool::Ellipse => {
                    self.checkpoint();
                    shapes::draw(
                        &mut self.doc,
                        self.tool,
                        a,
                        b,
                        self.settings[self.tool as usize],
                        self.ink,
                        self.background,
                    );
                    self.update_active_texture();
                }
                _ => {}
            }
        }
        self.cancel_gesture();
    }
    pub fn canvas(&mut self, ui: &mut Ui, enabled: bool) {
        let (area, res) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let ctx = ui.ctx();
        let size = vec2(self.doc.w as f32, self.doc.h as f32);
        if self.fit {
            self.zoom = (((area.width() - 44.) / size.x).min((area.height() - 44.) / size.y))
                .clamp(0.02, 32.);
            self.pan = Vec2::ZERO;
            self.fit = false;
            ctx.request_repaint();
        }
        let hover = enabled && res.contains_pointer();
        let pos = ctx.input(|i| i.pointer.latest_pos());
        if hover
            && !self.drawing
            && let Some(pos) = pos
        {
            let factor = ctx.input(|i| i.zoom_delta());
            if factor != 1. {
                let old = self.zoom;
                self.zoom = (old * factor).clamp(0.02, 64.);
                self.pan += (pos - area.center() - self.pan) * (1. - self.zoom / old);
            }
        }
        let (space, middle, down) = ctx.input(|i| {
            (
                i.key_down(Key::Space),
                i.pointer.middle_down(),
                i.pointer.primary_down(),
            )
        });
        if enabled
            && hover
            && ctx.input(|i| {
                i.pointer.button_pressed(PointerButton::Middle)
                    || (i.pointer.primary_pressed() && (space || self.tool == Tool::Hand))
            })
        {
            self.scrolling = true;
            self.pan_anchor = ctx
                .input(|i| i.pointer.press_origin())
                .map(|p| (p, self.pan));
        }
        if self.scrolling
            && enabled
            && let (Some((anchor, pan)), Some(pos)) = (self.pan_anchor, pos)
        {
            self.pan = pan + (pos - anchor);
        }
        let ppp = ctx.pixels_per_point();
        let start = area.center() + self.pan - size * self.zoom / 2.;
        let page = Rect::from_min_size(
            pos2((start.x * ppp).round() / ppp, (start.y * ppp).round() / ppp),
            size * self.zoom,
        );
        let view_zoom = self.zoom;
        let to_point = |pos: Pos2| {
            let v = (pos - page.min) / view_zoom;
            (v.x, v.y)
        };
        self.sync_textures(ctx);
        let mut changed = None::<[u32; 4]>;
        if enabled && !self.scrolling {
            let events = ctx.input(|i| {
                i.events
                    .iter()
                    .filter(|e| {
                        matches!(
                            e,
                            Event::PointerMoved(_)
                                | Event::PointerButton {
                                    button: PointerButton::Primary,
                                    ..
                                }
                        )
                    })
                    .cloned()
                    .collect::<Vec<_>>()
            });
            for event in events {
                let (pos, press, release, mods) = match event {
                    Event::PointerMoved(p) => (p, false, false, Modifiers::NONE),
                    Event::PointerButton {
                        pos,
                        pressed,
                        modifiers,
                        ..
                    } => (pos, pressed, !pressed, modifiers),
                    _ => continue,
                };
                let p = to_point(pos);
                let inside = p.0 >= 0. && p.1 >= 0. && p.0 < size.x && p.1 < size.y;
                if press
                    && self.repair_job.is_none()
                    && inside
                    && area.contains(pos)
                    && enabled
                    && (hover || ctx.layer_id_at(pos) == Some(ui.layer_id()))
                    && !space
                    && self.tool != Tool::Hand
                {
                    self.begin(ctx, p, mods);
                }
                if !self.drawing {
                    continue;
                }
                let point = if self.tool == Tool::Move {
                    p
                } else {
                    (p.0.clamp(0., size.x - 0.001), p.1.clamp(0., size.y - 0.001))
                };
                self.end = Some(point);
                if matches!(self.tool, Tool::Brush | Tool::Eraser | Tool::Retouch)
                    && self.last != Some(point)
                    && (inside || self.last.is_some())
                {
                    let patch = self.stroke(point);
                    changed = Some(if let Some(b) = changed {
                        [
                            b[0].min(patch[0]),
                            b[1].min(patch[1]),
                            b[2].max(patch[2]),
                            b[3].max(patch[3]),
                        ]
                    } else {
                        patch
                    });
                } else if self.tool == Tool::Lasso
                    && self
                        .poly
                        .last()
                        .is_none_or(|&(x, y)| (x - point.0).hypot(y - point.1) * self.zoom >= 1.)
                {
                    self.poly.push(point);
                }
                self.last = inside.then_some(point);
                if release {
                    self.finish();
                }
            }
        }
        if self.drawing && !down {
            self.finish();
        }
        if !down && !middle {
            self.scrolling = false;
        }
        self.sync_textures(ctx);
        if let Some([x, y, r, b]) = changed
            && r > x
            && b > y
        {
            if let Some(preview) = &mut self.retouch_preview {
                let mut pixels = Vec::with_capacity(((r - x) * (b - y)) as usize);
                for row in y..b {
                    let start = (row * self.doc.w + x) as usize;
                    pixels.extend(
                        self.coverage[start..start + (r - x) as usize]
                            .iter()
                            .map(|&c| Color32::from_rgba_unmultiplied(128, 222, 201, c / 2)),
                    );
                }
                preview.set_partial(
                    [x as usize, y as usize],
                    ColorImage {
                        size: [(r - x) as usize, (b - y) as usize],
                        pixels,
                    },
                    SAMPLING,
                );
            } else if self.repair_job.is_none() {
                let img = &*self.doc.layers[self.doc.active].pixels;
                let patch = image::imageops::crop_imm(img, x, y, r - x, b - y).to_image();
                self.textures[self.doc.active].set_partial(
                    [x as usize, y as usize],
                    ColorImage::from_rgba_unmultiplied(
                        [(r - x) as usize, (b - y) as usize],
                        patch.as_raw(),
                    ),
                    SAMPLING,
                );
            }
        }
        let painter = ui.painter_at(area);
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
        painter.rect_stroke(
            page.expand(1.),
            0.,
            Stroke::new(1.0_f32, MUTED),
            StrokeKind::Inside,
        );
        let painter = painter.with_clip_rect(area.intersect(page));
        painter.image(
            self.checker.id(),
            page,
            Rect::from_min_size(Pos2::ZERO, page.size() / 20.),
            Color32::WHITE,
        );
        let screen = |p: Point| page.min + vec2(p.0, p.1) * self.zoom;
        let mut offset = Vec2::ZERO;
        for (i, (l, t)) in self.doc.layers.iter().zip(&self.textures).enumerate() {
            if !l.visible {
                continue;
            }
            let tint = Color32::from_white_alpha((l.opacity as f32 * 2.55).round() as u8);
            if i == self.doc.active
                && let (Some(m), Some(a), Some(b)) = (&self.move_preview, self.origin, self.end)
            {
                offset = vec2((b.0 - a.0).round(), (b.1 - a.1).round());
                if let Some(base) = &m.base {
                    painter.image(base.id(), page, uv, tint);
                }
                painter.image(
                    m.part.id(),
                    Rect::from_min_size(
                        page.min + (m.origin + offset) * self.zoom,
                        m.size * self.zoom,
                    ),
                    uv,
                    tint,
                );
            } else {
                painter.image(t.id(), page, uv, tint);
            }
        }
        if let Some(preview) = &self.retouch_preview {
            painter.image(preview.id(), page, uv, Color32::WHITE);
        }
        if let Some(r) = &self.doc.region {
            for &(a, b) in &r.edges {
                let seg = [
                    screen((a[0] as f32 + offset.x, a[1] as f32 + offset.y)),
                    screen((b[0] as f32 + offset.x, b[1] as f32 + offset.y)),
                ];
                painter.line_segment(seg, Stroke::new(2.5_f32, Color32::BLACK));
                painter.line_segment(seg, Stroke::new(1.2_f32, ACCENT));
            }
        }
        if let (Some(a), Some(b)) = (self.origin, self.end) {
            let r = Rect::from_two_pos(screen(a), screen(b));
            let s = self.settings[self.tool as usize];
            let ink = Color32::from_rgb(self.ink[0], self.ink[1], self.ink[2])
                .gamma_multiply(s.opacity as f32 / 100.);
            let outline = if s.stroke || self.tool == Tool::Line {
                Stroke::new((s.size * self.zoom).max(0.5), ink)
            } else {
                Stroke::NONE
            };
            let fill = if s.fill {
                Color32::from_rgb(self.background[0], self.background[1], self.background[2])
                    .gamma_multiply(s.opacity as f32 / 100.)
            } else {
                Color32::TRANSPARENT
            };
            match self.tool {
                Tool::Lasso => {
                    painter.add(Shape::line(
                        self.poly.iter().copied().map(screen).collect(),
                        Stroke::new(1.5_f32, ACCENT),
                    ));
                }
                Tool::Marquee => {
                    painter.rect_stroke(r, 0., Stroke::new(1.5_f32, ACCENT), StrokeKind::Middle);
                }
                Tool::Rect => {
                    painter.rect(r, 0., fill, outline, StrokeKind::Middle);
                }
                Tool::Line => {
                    painter.line_segment([screen(a), screen(b)], outline);
                }
                Tool::Ellipse => {
                    painter.add(epaint::EllipseShape {
                        center: r.center(),
                        radius: r.size() / 2.,
                        fill,
                        stroke: outline,
                    });
                }
                _ => {}
            }
        }
        if let Some(p) = pos.filter(|p| hover && page.contains(*p)) {
            res.on_hover_cursor(if self.scrolling {
                CursorIcon::Grabbing
            } else if self.tool == Tool::Hand || space {
                CursorIcon::Grab
            } else {
                CursorIcon::Crosshair
            });
            if !self.scrolling && matches!(self.tool, Tool::Brush | Tool::Eraser | Tool::Retouch) {
                if self.tool == Tool::Retouch
                    && let Some(stamp) = self.stamp
                {
                    let (x, y) = to_point(p);
                    let (sx, sy) = stamp.source_at((x as i32, y as i32));
                    let center = screen((sx as f32 + 0.5, sy as f32 + 0.5));
                    for v in [vec2(6., 0.), vec2(0., 6.)] {
                        for stroke in [
                            Stroke::new(3.0_f32, Color32::BLACK),
                            Stroke::new(1.0_f32, Color32::WHITE),
                        ] {
                            painter.line_segment([center - v, center + v], stroke);
                        }
                    }
                }
                let r = self.settings[self.tool as usize].size * self.zoom / 2.;
                painter.circle_stroke(p, r + 1., Stroke::new(1.0_f32, Color32::BLACK));
                painter.circle_stroke(p, r, Stroke::new(1.0_f32, Color32::WHITE));
            }
        }
    }
}
