use super::*;
use crate::editing::LayerAction;
use image::Rgba;

struct Editor {
    app: App,
    ctx: Context,
    time: f64,
}
impl Editor {
    fn new() -> Self {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        app.os_clipboard = editing::ImageClipboard::Memory(None);
        app.reset(
            Document::from_image(RgbaImage::new(32, 32), "Base".into()),
            "Scene".into(),
            None,
        );
        app.fit = false;
        app.zoom = 2.;
        let mut e = Self { app, ctx, time: 0. };
        e.frame(vec![], Modifiers::NONE);
        e
    }
    fn frame(&mut self, events: Vec<Event>, modifiers: Modifiers) {
        let _ = self.frame_with_textures(events, modifiers);
    }
    fn frame_with_textures(&mut self, events: Vec<Event>, modifiers: Modifiers) -> TexturesDelta {
        self.time += 0.02;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(128., 128.))),
            time: Some(self.time),
            events,
            modifiers,
            ..Default::default()
        };
        self.ctx
            .run(input, |ctx| {
                self.app.shortcuts(ctx);
                CentralPanel::default()
                    .frame(Frame::NONE)
                    .show(ctx, |ui| self.app.canvas(ui, true));
            })
            .textures_delta
    }
    fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.frame(
                vec![Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
            );
        }
    }
    fn drag(&mut self, a: [u32; 2], b: [u32; 2], mods: Modifiers) {
        let point = |p: [u32; 2]| pos2(33. + 2. * p[0] as f32, 33. + 2. * p[1] as f32);
        let start = point(a);
        let end = point(b);
        for (pos, pressed) in [(start, true), (end, false)] {
            self.frame(
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: mods,
                    },
                ],
                mods,
            );
        }
    }
}

#[test]
fn stroke_selection_move_undo_and_redo_through_input() {
    let mut e = Editor::new();
    e.app.settings[Tool::Brush as usize].size = 1.;
    e.drag([2, 5], [24, 5], Modifiers::NONE);
    for x in 2..=24 {
        assert_eq!(e.app.doc.layers[0].pixels[(x, 5)][3], 255);
    }
    let original = e.app.doc.flatten();
    e.key(Key::M, Modifiers::NONE);
    e.drag([2, 4], [8, 6], Modifiers::NONE);
    assert_eq!(e.app.doc.region.as_ref().unwrap().bounds, [2, 4, 9, 7]);
    e.drag([8, 4], [12, 6], Modifiers::SHIFT);
    assert!(e.app.doc.includes(12, 5));
    e.drag([2, 4], [4, 6], Modifiers::ALT);
    assert!(!e.app.doc.includes(3, 5));
    e.key(Key::V, Modifiers::NONE);
    e.drag([7, 5], [7, 15], Modifiers::NONE);
    assert_eq!(e.app.doc.layers[0].pixels[(7, 5)][3], 0);
    assert_eq!(e.app.doc.layers[0].pixels[(7, 15)][3], 255);
    assert!(e.app.doc.includes(7, 15));
    e.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(e.app.doc.flatten(), original);
    assert!(e.app.doc.includes(7, 5));
    e.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(e.app.doc.includes(7, 15));
    e.key(Key::J, Modifiers::COMMAND);
    assert_eq!(e.app.doc.layers.len(), 2);
    e.key(Key::Delete, Modifiers::NONE);
    assert_eq!(e.app.doc.layers[1].pixels[(7, 15)][3], 0);
}
#[test]
fn lock_masks_and_tool_settings() {
    let mut e = Editor::new();
    e.key(Key::CloseBracket, Modifiers::NONE);
    let diameter = e.app.settings[Tool::Brush as usize].size;
    e.key(Key::E, Modifiers::NONE);
    e.key(Key::OpenBracket, Modifiers::NONE);
    e.key(Key::B, Modifiers::NONE);
    assert_eq!(e.app.settings[Tool::Brush as usize].size, diameter);
    e.app.doc.layers[0].locked = true;
    e.drag([1, 1], [20, 20], Modifiers::NONE);
    assert!(!e.app.dirty);
    assert!(e.app.undo.is_empty());
    e.app.doc.layers[0].locked = false;
    e.key(Key::M, Modifiers::NONE);
    e.drag([10, 10], [15, 15], Modifiers::NONE);
    e.key(Key::G, Modifiers::NONE);
    e.drag([11, 11], [11, 11], Modifiers::NONE);
    assert_eq!(
        e.app.doc.flatten().pixels().filter(|p| p[3] > 0).count(),
        36
    );
    e.key(Key::E, Modifiers::NONE);
    e.drag([10, 10], [15, 15], Modifiers::NONE);
    assert_eq!(e.app.doc.flatten()[(12, 12)][3], 0);
}
#[test]
fn shapes_transform_merge_order_and_opacity() {
    let mut e = Editor::new();
    e.key(Key::R, Modifiers::NONE);
    e.app.settings[Tool::Rect as usize].fill = true;
    e.drag([5, 5], [12, 12], Modifiers::NONE);
    assert_eq!(e.app.doc.flatten()[(8, 8)], Rgba([255; 4]));
    e.app.layer_action(LayerAction::New);
    e.key(Key::O, Modifiers::NONE);
    e.app.settings[Tool::Ellipse as usize].fill = true;
    e.app.background = [200, 80, 10];
    e.drag([4, 4], [18, 22], Modifiers::NONE);
    e.app.doc.layers[1].opacity = 50;
    let composed = e.app.doc.flatten();
    e.app.layer_action(LayerAction::Merge);
    assert_eq!(e.app.doc.flatten(), composed);
    e.app.history(false);
    assert_eq!(e.app.doc.layers.len(), 2);
    e.app.reorder(1, 0);
    assert_eq!(e.app.doc.active, 0);
    e.app.history(false);
    e.key(Key::U, Modifiers::NONE);
    e.drag([0, 0], [30, 30], Modifiers::NONE);
    assert!(e.app.doc.layers[1].pixels[(10, 10)][3] > 0);
    let mut d = Document::from_image(RgbaImage::new(5, 5), "part".into());
    d.pixels()[(1, 2)] = Rgba([2, 4, 6, 255]);
    d.select(vec![1; 25], Combine::Replace);
    d.transform(
        Transform {
            angle: 90.,
            ..Default::default()
        },
        [0, 0],
    );
    assert_eq!(d.pixels()[(2, 1)][3], 255);
    d.transform(
        Transform {
            mirror: [false, true],
            ..Default::default()
        },
        [0, 0],
    );
    assert_eq!(d.pixels()[(2, 3)][3], 255);
    d.transform(
        Transform {
            scale: [100., 200.],
            ..Default::default()
        },
        [0, 0],
    );
    assert_eq!(d.pixels()[(2, 4)][3], 255);
}
#[test]
fn project_png_spine_and_legacy_roundtrip() -> anyhow::Result<()> {
    use std::{fs, io::Cursor};
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let mut e = Editor::new();
    let a = Rgba([25, 100, 40, 255]);
    e.app.doc.pixels()[(7, 8)] = a;
    e.key(Key::M, Modifiers::NONE);
    e.drag([6, 7], [8, 9], Modifiers::NONE);
    e.app.selection(false, false);
    e.app.finish_repair();
    assert_eq!(e.app.doc.layers.len(), 2);
    let layer = &mut e.app.doc.layers[1];
    layer.opacity = 50;
    layer.locked = true;
    let path = dir.join("other.vellum");
    files::save(&path, &e.app.doc)?;
    let d = files::open(&path)?;
    assert_eq!(d.title, "Scene");
    assert!(d.layers[1].locked);
    assert_eq!(d.layers[1].opacity, 50);
    assert_eq!(d.flatten(), e.app.doc.flatten());
    let png = dir.join("image.png");
    files::png(&png, &d, [64, 64], None)?;
    let imported = files::open(&png)?;
    assert_eq!(imported.layers[0].pixels[(14, 16)][3], 128);
    assert_eq!(imported.layers[0].pixels[(0, 0)][3], 0);
    files::png(&png, &d, [32, 32], Some([250; 3]))?;
    assert_eq!(
        files::open(&png)?.layers[0].pixels[(0, 0)],
        Rgba([250, 250, 250, 255])
    );
    let spine = files::spine(dir, &d)?;
    let json: serde_json::Value = serde_json::from_slice(&fs::read(spine.join("skeleton.json"))?)?;
    let name = json["slots"][0]["name"].as_str().unwrap();
    let image = files::open(&spine.join("images").join(format!("{name}.png")))?;
    assert_eq!(image.layers[0].pixels.dimensions(), (1, 1));
    assert_eq!(image.layers[0].pixels[(0, 0)][3], 128);
    let mut old = b"VELLUM01".to_vec();
    for n in [1u32, 1, 1, 0, 1] {
        old.extend(n.to_le_bytes());
    }
    old.push(b'A');
    old.extend(1u32.to_le_bytes());
    let mut encoded = Cursor::new(Vec::new());
    RgbaImage::from_pixel(1, 1, a).write_to(&mut encoded, image::ImageFormat::Png)?;
    old.extend((encoded.position() as u32).to_le_bytes());
    old.extend(encoded.into_inner());
    fs::write(&path, old)?;
    let legacy = files::open(&path)?;
    assert_eq!(legacy.layers[0].opacity, 100);
    assert!(!legacy.layers[0].locked);
    assert_eq!(legacy.flatten()[(0, 0)], a);
    Ok(())
}
#[test]
fn zoom_tracks_cursor_and_pan_preserves_pixels() {
    let mut e = Editor::new();
    e.drag([1, 1], [5, 6], Modifiers::NONE);
    let pixels = e.app.doc.flatten();
    let rev = e.app.doc.revision;
    let p = pos2(70., 80.);
    let before = (p - pos2(64., 64.) - e.app.pan) / e.app.zoom;
    e.frame(
        vec![Event::PointerMoved(p), Event::Zoom(1.5)],
        Modifiers::CTRL,
    );
    let after = (p - pos2(64., 64.) - e.app.pan) / e.app.zoom;
    assert!((after - before).length() < 0.0001);
    assert_eq!(e.app.zoom, 3.);
    e.key(Key::H, Modifiers::NONE);
    let pan = e.app.pan;
    e.drag([10, 10], [16, 12], Modifiers::NONE);
    assert_ne!(e.app.pan, pan);
    assert_eq!(e.app.doc.flatten(), pixels);
    assert_eq!(rev, e.app.doc.revision);
}

#[test]
fn text_uses_active_selection_and_alpha() {
    let mut e = Editor::new();
    e.key(Key::T, Modifiers::NONE);
    e.drag([1, 1], [1, 1], Modifiers::NONE);
    let (origin, _) = e.app.text_entry.take().expect("text input at cursor");
    let mut mask = vec![0; 1024];
    for y in 0..32 {
        mask[y * 32..y * 32 + 14].fill(1);
    }
    e.app.doc.select(mask, Combine::Replace);
    e.app.checkpoint();
    lettering::write(
        &mut e.app.doc,
        "ЯA",
        origin,
        Settings {
            size: 25.,
            opacity: 60,
            ..Default::default()
        },
        [77, 111, 222],
    );
    let layer = &e.app.doc.layers[0].pixels;
    assert!(layer.pixels().any(|p| p[3] > 0));
    assert!(
        layer
            .enumerate_pixels()
            .all(|(x, _, p)| p[3] <= 153 && (x < 14 || p[3] == 0))
    );
    e.app.history(false);
    assert!(e.app.doc.layers[0].pixels.pixels().all(|p| p[3] == 0));
}
#[test]
fn cut_and_paste_with_native_key_events() {
    let mut e = Editor::new();
    e.app.doc.layers[0].opacity = 60;
    e.drag([6, 10], [11, 10], Modifiers::NONE);
    e.key(Key::M, Modifiers::NONE);
    e.drag([4, 7], [15, 14], Modifiers::NONE);
    let old = e.app.doc.flatten();
    e.frame(vec![Event::Cut], Modifiers::COMMAND);
    assert_eq!(e.app.doc.flatten()[(8, 10)][3], 0);
    e.frame(
        vec![Event::Key {
            key: Key::V,
            physical_key: Some(Key::V),
            pressed: false,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
        Modifiers::COMMAND,
    );
    assert_eq!(e.app.doc.layers.len(), 2);
    assert_eq!(e.app.doc.flatten(), old);
}

#[test]
fn unchanged_bucket_preserves_saved_state_and_redo() {
    let mut e = Editor::new();
    e.app.ink = [30, 40, 50];
    e.app.doc.pixels()[(4, 6)] = Rgba([30, 40, 50, 255]);
    e.app.layer_action(LayerAction::New);
    e.key(Key::Z, Modifiers::COMMAND);
    e.key(Key::G, Modifiers::NONE);
    e.drag([4, 6], [4, 6], Modifiers::NONE);
    assert!(!e.app.dirty);
    assert!(e.app.undo.is_empty());
    e.key(Key::Y, Modifiers::COMMAND);
    assert_eq!(e.app.doc.layers.len(), 2);
}

#[test]
fn paste_after_copying_text_leaves_document_untouched() {
    let mut e = Editor::new();
    e.key(Key::A, Modifiers::COMMAND);
    e.frame(vec![Event::Copy], Modifiers::COMMAND);
    assert!(e.app.clipboard.is_some());
    e.app.os_clipboard = editing::ImageClipboard::Memory(None);
    e.frame(vec![Event::Paste("текст".into())], Modifiers::COMMAND);
    assert_eq!(e.app.doc.layers.len(), 1);
    assert!(!e.app.dirty);
    assert_eq!(e.app.status, "В буфере нет изображения");
}

#[test]
fn paste_into_another_document_centers_the_original_mask() {
    let mut e = Editor::new();
    let color = Rgba([10, 20, 30, 255]);
    e.app.doc.pixels()[(28, 28)] = color;
    let mut mask = vec![0; 32 * 32];
    mask[28 * 32 + 28] = 1;
    mask[29 * 32 + 29] = 1;
    e.app.doc.select(mask, Combine::Replace);
    e.frame(vec![Event::Copy], Modifiers::COMMAND);
    e.app.reset(
        Document::from_image(RgbaImage::new(8, 8), "Base".into()),
        "Small".into(),
        None,
    );
    e.app.paste(false);
    assert_eq!(e.app.doc.layers.len(), 2);
    assert_eq!(e.app.doc.layers[1].pixels[(3, 3)], color);
    assert_eq!(e.app.doc.region.as_ref().unwrap().bounds, [3, 3, 5, 5]);
    assert!(e.app.doc.includes(4, 4));
    assert!(!e.app.doc.includes(4, 3));
}

#[test]
fn cut_without_background_keeps_part_and_undoes_in_one_step() {
    let mut e = Editor::new();
    let color = Rgba([10, 20, 30, 255]);
    e.app.doc.pixels()[(3, 4)] = color;
    e.app.toggle_selection(true);
    e.app.selection(false, true);
    e.app.finish_repair();
    assert_eq!(e.app.doc.layers[0].pixels[(3, 4)][3], 0);
    assert_eq!(e.app.doc.layers[1].pixels[(3, 4)], color);
    assert_eq!(e.app.status, "Деталь вырезана. Восстановить фон не удалось");
    e.app.history(false);
    assert_eq!(e.app.doc.layers.len(), 1);
    assert_eq!(e.app.doc.layers[0].pixels[(3, 4)], color);
}

#[test]
fn bucket_uploads_only_the_active_layer() {
    let mut e = Editor::new();
    e.app.layer_action(LayerAction::New);
    e.key(Key::G, Modifiers::NONE);
    let lower = e.app.textures[0].id();
    let upper = e.app.textures[1].id();
    let pos = pos2(43., 45.);
    let delta = e.frame_with_textures(
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                pressed: true,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            },
        ],
        Modifiers::NONE,
    );
    assert!(delta.set.iter().any(|(id, _)| *id == upper));
    assert!(!delta.set.iter().any(|(id, _)| *id == lower));
    assert_eq!(e.app.textures[0].id(), lower);
}
#[test]
fn full_ui_handles_dpi_panel_toggle_and_text_focus() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    let run = |app: &mut App, events: Vec<Event>, size: Vec2, scale: f32| {
        let mut raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        raw.viewports
            .get_mut(&ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(scale);
        ctx.run(raw, |ctx| app.frame(ctx))
    };
    let key = |k| Event::Key {
        key: k,
        physical_key: Some(k),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    for (size, scale) in [(vec2(850., 530.), 1.), (vec2(1000., 650.), 2.)] {
        let out = run(&mut app, vec![], size, scale);
        assert!(!out.shapes.is_empty());
        assert!(app.zoom.is_finite());
    }
    run(&mut app, vec![key(Key::Tab)], vec2(1000., 650.), 2.);
    assert!(app.hide_panels);
    app.rename_doc = Some("Vellum".into());
    run(&mut app, vec![], vec2(1000., 650.), 2.);
    run(
        &mut app,
        vec![key(Key::E), Event::Text("e".into())],
        vec2(1000., 650.),
        2.,
    );
    assert!(app.tool == Tool::Brush);
    assert!(app.rename_doc.as_ref().unwrap().contains('e'));
}
#[test]
fn layer_list_drag_drop_and_rename_through_ui() {
    fn label(shape: &Shape, name: &str) -> Option<Pos2> {
        match shape {
            Shape::Text(t) if t.galley.job.text == name => Some(t.visual_bounding_rect().center()),
            Shape::Vec(shapes) => shapes.iter().find_map(|s| label(s, name)),
            _ => None,
        }
    }
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.layer_action(LayerAction::New);
    let mut time = 0.;
    let mut run = |app: &mut App, events: Vec<Event>| {
        time += 0.05;
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1220., 820.))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| app.frame(ctx),
        )
    };
    run(&mut app, vec![]);
    let layout = run(&mut app, vec![]);
    let name_pos = |name| {
        layout
            .shapes
            .iter()
            .find_map(|s| label(&s.shape, name))
            .unwrap()
    };
    let a = name_pos("Слой 1");
    let b = name_pos("Слой 2");
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    run(&mut app, vec![Event::PointerMoved(a), button(a, true)]);
    run(&mut app, vec![Event::PointerMoved(a + vec2(0., -8.))]);
    run(&mut app, vec![Event::PointerMoved(b)]);
    run(&mut app, vec![button(b, false)]);
    assert_eq!(app.doc.layers[1].name, "Слой 1");
    assert_eq!(app.doc.active, 1);
    for _ in 0..2 {
        run(&mut app, vec![Event::PointerMoved(b), button(b, true)]);
        run(&mut app, vec![button(b, false)]);
    }
    assert_eq!(app.rename.as_deref(), Some("Слой 1"));
}

#[test]
fn retouch_stamp_uses_snapshot_for_overlapping_stroke() {
    let mut e = Editor::new();
    for x in 0..32 {
        e.app.doc.pixels()[(x, 9)] = Rgba([x as u8, 80, 60, 255]);
    }
    let original = e.app.doc.layers[0].pixels.clone();
    e.key(Key::J, Modifiers::NONE);
    e.app.settings[Tool::Retouch as usize].size = 1.;
    e.drag([4, 9], [4, 9], Modifiers::ALT);
    assert!(e.app.undo.is_empty());
    e.drag([6, 9], [18, 9], Modifiers::NONE);
    for x in 6..=18 {
        assert_eq!(e.app.doc.layers[0].pixels[(x, 9)], original[(x - 2, 9)]);
    }
    e.app.history(false);
    assert_eq!(e.app.doc.layers[0].pixels, original);
}

#[test]
fn automatic_retouch_continues_texture_and_undoes_in_one_step() {
    let mut e = Editor::new();
    let cloth = RgbaImage::from_fn(32, 32, |x, _| {
        if x % 4 < 2 {
            Rgba([170, 130, 90, 255])
        } else {
            Rgba([130, 80, 60, 255])
        }
    });
    *e.app.doc.pixels() = cloth.clone();
    for x in 12..=20 {
        e.app.doc.pixels()[(x, 15)] = Rgba([15, 10, 10, 255]);
    }
    let original = e.app.doc.layers[0].pixels.clone();
    e.key(Key::J, Modifiers::NONE);
    e.app.settings[Tool::Retouch as usize].size = 1.;
    e.drag([12, 15], [20, 15], Modifiers::NONE);
    e.app.finish_repair();
    assert_eq!(*e.app.doc.layers[0].pixels, cloth);
    assert_eq!(e.app.undo.len(), 1);
    e.app.history(false);
    assert_eq!(e.app.doc.layers[0].pixels, original);
}

#[test]
fn cut_and_heal_preserves_detail_and_continues_texture_at_sprite_edge() {
    let fabric = RgbaImage::from_fn(96, 35, |x, y| {
        let alpha = match y {
            0..=9 => 0,
            10 => 120,
            _ => 255,
        };
        if alpha == 0 {
            paint::CLEAR
        } else {
            Rgba([120 + (x % 4) as u8 * 10, 70 + y as u8, 90, alpha])
        }
    });
    let mut doc = Document::from_image(fabric.clone(), "Рубашка".into());
    let mut mask = vec![0; (doc.w * doc.h) as usize];
    let sleeve = Rgba([30, 25, 22, 255]);
    for y in 7..22 {
        for x in 38..54 - y % 3 {
            mask[(y * doc.w + x) as usize] = 1;
            doc.pixels()[(x, y)] = sleeve;
        }
    }
    doc.select(mask.clone(), Combine::Replace);
    let result = doc.spine_part(false, true).unwrap().document;
    assert_eq!(*result.layers[0].pixels, fabric);
    for (part, selected) in result.layers[1].pixels.pixels().zip(mask) {
        assert_eq!(*part, if selected != 0 { sleeve } else { paint::CLEAR });
    }
}

#[test]
fn large_cut_uses_cloth_beyond_the_ink_rim() {
    let cloth = |x: u32| Rgba([140 + (x / 4) as u8, 120, 108, 255]);
    let mut img = RgbaImage::from_fn(140, 120, |x, _| cloth(x));
    let mut mask = vec![0; 140 * 120];
    for y in 18..103 {
        for x in 18..123 {
            if (20..121).contains(&x) && (20..101).contains(&y) {
                mask[(y * 140 + x) as usize] = 1;
                img[(x, y)] = paint::CLEAR;
            } else {
                img[(x, y)] = Rgba([24, 16, 13, 255]);
            }
        }
    }
    let original = img.clone();
    assert!(retouch::heal(&mut img, &mask));
    for (x, y, p) in img.enumerate_pixels() {
        if mask[(y * 140 + x) as usize] == 0 {
            assert_eq!(*p, original[(x, y)]);
        } else {
            assert_eq!([p[1], p[2], p[3]], [120, 108, 255]);
            assert!((140..=175).contains(&p[0]));
        }
    }
    for y in 30..90 {
        for x in 30..110 {
            assert!(img[(x, y)][0].abs_diff(img[(x + 1, y)][0]) <= 2);
        }
    }
    assert!(img[(110, 60)][0] > img[(30, 60)][0] + 8);
}
