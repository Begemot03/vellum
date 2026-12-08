use super::*;
use crate::{
    editing::LayerAction,
    icons::{Glyph, icon},
};

impl App {
    pub fn left(&mut self, ui: &mut Ui) {
        ui.add_space(4.);
        ui.strong("Инструменты");
        for row in TOOLS.chunks(4) {
            ui.horizontal(|ui| {
                for &(t, name, k, _) in row {
                    if icon(
                        ui,
                        Glyph::Tool(t),
                        self.tool == t,
                        &format!("{name}  ·  {k}"),
                    )
                    .clicked()
                    {
                        self.select_tool(t);
                    }
                }
            });
        }
        ui.separator();
        let name = TOOLS.iter().find(|e| e.0 == self.tool).unwrap().1;
        ui.strong(name);
        let s = &mut self.settings[self.tool as usize];
        ui.spacing_mut().slider_width = 91.;
        let shape = matches!(self.tool, Tool::Line | Tool::Rect | Tool::Ellipse);
        if matches!(self.tool, Tool::Rect | Tool::Ellipse) {
            if ui.checkbox(&mut s.stroke, "Обводка").changed() && !s.stroke {
                s.fill = true;
            }
            if ui.checkbox(&mut s.fill, "Заливка фоном").changed() && !s.fill {
                s.stroke = true;
            }
        }
        if matches!(self.tool, Tool::Brush | Tool::Eraser | Tool::Retouch) || shape {
            if s.stroke || !shape {
                ui.label(if shape {
                    "Толщина"
                } else {
                    "Диаметр"
                });
                ui.add(
                    Slider::new(&mut s.size, 1.0..=200.)
                        .integer()
                        .logarithmic(true)
                        .suffix(" px"),
                );
            }
            ui.label("Непрозрачность");
            ui.add(Slider::new(&mut s.opacity, 1..=100).suffix("%"));
            if !shape {
                ui.label("Жёсткость");
                ui.add(Slider::new(&mut s.hardness, 0..=100).suffix("%"));
            }
        }
        if self.tool == Tool::Retouch {
            if ui
                .selectable_label(self.stamp.is_none(), "Автоподбор")
                .clicked()
            {
                self.stamp = None;
            }
            ui.weak(if self.stamp.is_some() {
                "Штамп · Alt+клик меняет образец."
            } else {
                "Клик или мазок для ретуши. Alt+клик выбирает образец для штампа."
            });
        }
        if self.tool == Tool::Text {
            ui.label("Размер букв");
            ui.add(Slider::new(&mut s.size, 6.0..=300.).integer().suffix(" px"));
            ui.weak("Щёлкните на холсте для ввода.");
        }
        if matches!(self.tool, Tool::Lasso | Tool::Marquee) {
            ui.horizontal(|ui| {
                for (mode, label, hint) in [
                    (Combine::Replace, "Новое", "Заменить выделение"),
                    (Combine::Add, "+", "Добавить · Shift"),
                    (Combine::Subtract, "−", "Вычесть · Alt"),
                ] {
                    ui.selectable_value(&mut self.combine, mode, label)
                        .on_hover_text(hint);
                }
            });
        }
        if self.tool == Tool::Move || self.doc.region.is_some() {
            if ui
                .add_enabled(self.doc.editable(), Button::new("Трансформация…"))
                .on_hover_text("Масштаб, угол и отражение")
                .clicked()
            {
                self.transform = Some(Transform::default());
            }
        }
        ui.separator();
        ui.strong("Цвет");
        ui.horizontal(|ui| {
            ui.color_edit_button_srgb(&mut self.ink)
                .on_hover_text("Основной цвет · RGB");
            ui.color_edit_button_srgb(&mut self.background)
                .on_hover_text("Фоновый цвет · RGB");
            if icon(ui, Glyph::Swap, false, "Поменять цвета · X").clicked() {
                std::mem::swap(&mut self.ink, &mut self.background);
            }
            if icon(ui, Glyph::Reset, false, "Чёрный и белый · D").clicked() {
                self.ink = [0; 3];
                self.background = [255; 3];
            }
        });
        ui.horizontal(|ui| {
            ui.label("HEX");
            let id = ui.make_persistent_id("ink_hex");
            if !ui.memory(|m| m.has_focus(id)) {
                self.hex = format!("#{:02X}{:02X}{:02X}", self.ink[0], self.ink[1], self.ink[2]);
            }
            let r = ui.add(
                TextEdit::singleline(&mut self.hex)
                    .id(id)
                    .desired_width(90.)
                    .char_limit(7),
            );
            let hex = self.hex.trim_start_matches('#');
            if r.changed()
                && hex.len() == 6
                && let Ok(n) = u32::from_str_radix(hex, 16)
            {
                self.ink = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
            }
        });
        let palette = [
            [29, 32, 37],
            [99, 113, 123],
            [190, 202, 194],
            [246, 235, 212],
            [170, 89, 81],
            [219, 160, 110],
            [228, 195, 118],
            [137, 176, 146],
            [85, 131, 153],
            [135, 110, 157],
        ];
        for row in palette.chunks(5) {
            ui.horizontal(|ui| {
                for &rgb in row {
                    let color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                    if ui
                        .add(Button::new("").fill(color).min_size(vec2(25., 23.)).stroke(
                            Stroke::new(
                                1.0_f32,
                                if self.ink == rgb {
                                    Color32::WHITE
                                } else {
                                    PANEL
                                },
                            ),
                        ))
                        .on_hover_text(format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]))
                        .clicked()
                    {
                        self.ink = rgb;
                    }
                }
            });
        }
    }
    pub fn right(&mut self, ui: &mut Ui) {
        ui.add_space(4.);
        ui.horizontal(|ui| {
            ui.strong("Слои");
            ui.weak(self.doc.layers.len().to_string());
        });
        ui.horizontal(|ui| {
            for (a, g, t) in [
                (LayerAction::New, Glyph::New, "Новый слой"),
                (LayerAction::Duplicate, Glyph::Copy, "Дублировать слой"),
                (
                    LayerAction::Merge,
                    Glyph::Merge,
                    "Объединить с видимым слоем ниже",
                ),
                (LayerAction::Delete, Glyph::Trash, "Удалить слой"),
            ] {
                let allowed = self.layer_allowed(a);
                ui.add_enabled_ui(allowed, |ui| {
                    if icon(ui, g, false, t).clicked() {
                        self.layer_action(a);
                    }
                });
            }
        });
        ui.separator();
        let mut reorder = None;
        ScrollArea::vertical()
            .id_salt("layer_scroll")
            .max_height((ui.available_height() - 190.).max(100.))
            .show(ui, |ui| {
                for i in (0..self.doc.layers.len()).rev() {
                    let active = i == self.doc.active;
                    let l = &self.doc.layers[i];
                    let (visible, locked, name) = (l.visible, l.locked, l.name.clone());
                    Frame::new()
                        .fill(if active {
                            Color32::from_rgb(59, 83, 77)
                        } else {
                            Color32::TRANSPARENT
                        })
                        .corner_radius(4.)
                        .inner_margin(2)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.;
                                if icon(
                                    ui,
                                    Glyph::Eye(visible),
                                    false,
                                    if visible {
                                        "Скрыть слой"
                                    } else {
                                        "Показать слой"
                                    },
                                )
                                .clicked()
                                {
                                    self.checkpoint();
                                    self.doc.layers[i].visible = !visible;
                                }
                                let (r, _) = ui.allocate_exact_size(vec2(26., 26.), Sense::hover());
                                ui.painter().image(
                                    self.checker.id(),
                                    r,
                                    Rect::from_min_max(Pos2::ZERO, pos2(3., 3.)),
                                    Color32::WHITE,
                                );
                                if let Some(t) = self.textures.get(i) {
                                    let sz = vec2(self.doc.w as f32, self.doc.h as f32);
                                    let fit = 26. / sz.max_elem();
                                    ui.painter().image(
                                        t.id(),
                                        Rect::from_center_size(r.center(), sz * fit),
                                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                        Color32::WHITE,
                                    );
                                }
                                let name_button =
                                    Button::new(RichText::new(&name).color(if active {
                                        Color32::WHITE
                                    } else {
                                        MUTED
                                    }))
                                    .frame(false)
                                    .truncate()
                                    .sense(Sense::click_and_drag());
                                let row = ui.add_sized(
                                    vec2((ui.available_width() - 38.).max(25.), 31.),
                                    name_button,
                                );
                                if row.clicked() || row.secondary_clicked() || row.drag_started() {
                                    if self.doc.active != i {
                                        self.stamp = None;
                                        self.cancel_gesture();
                                    }
                                    self.doc.active = i;
                                }
                                if row.double_clicked() && !locked {
                                    self.rename = Some(name.clone());
                                }
                                if !locked {
                                    row.dnd_set_drag_payload(i);
                                }
                                if row.dnd_hover_payload::<usize>().is_some() {
                                    ui.painter().hline(
                                        row.rect.x_range(),
                                        row.rect.center().y,
                                        Stroke::new(2.0_f32, ACCENT),
                                    );
                                }
                                if let Some(from) = row.dnd_release_payload::<usize>() {
                                    reorder = Some((*from, i));
                                }
                                row.context_menu(|ui| {
                                    for (a, t) in [
                                        (LayerAction::Rename, "Переименовать"),
                                        (LayerAction::Duplicate, "Дублировать"),
                                        (LayerAction::Merge, "Объединить вниз"),
                                        (LayerAction::Delete, "Удалить"),
                                    ] {
                                        if ui
                                            .add_enabled(self.layer_allowed(a), Button::new(t))
                                            .clicked()
                                        {
                                            ui.close_menu();
                                            self.layer_action(a);
                                        }
                                    }
                                    if ui
                                        .button(if locked {
                                            "Разблокировать"
                                        } else {
                                            "Заблокировать"
                                        })
                                        .clicked()
                                    {
                                        ui.close_menu();
                                        self.checkpoint();
                                        self.doc.layers[i].locked = !locked;
                                    }
                                });
                                if icon(
                                    ui,
                                    Glyph::Lock(locked),
                                    locked,
                                    if locked {
                                        "Разблокировать слой"
                                    } else {
                                        "Заблокировать слой"
                                    },
                                )
                                .clicked()
                                {
                                    self.checkpoint();
                                    self.doc.layers[i].locked = !locked;
                                }
                            });
                        });
                }
            });
        if let Some((from, to)) = reorder {
            self.reorder(from, to);
        }
        ui.separator();
        let i = self.doc.active;
        let mut opacity = self.doc.layers[i].opacity;
        ui.label("Непрозрачность слоя");
        let r = ui.add_enabled(
            !self.doc.layers[i].locked,
            Slider::new(&mut opacity, 0..=100).suffix("%"),
        );
        if r.changed() {
            if !self.opacity_drag {
                self.checkpoint();
            }
            self.doc.layers[i].opacity = opacity;
            self.opacity_drag = r.is_pointer_button_down_on();
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.opacity_drag = false;
        }
        ui.separator();
        CollapsingHeader::new("Детали для Spine").show(ui, |ui| {
            if self.doc.region.is_none() {
                if ui
                    .button("Выделить деталь")
                    .on_hover_text("Обвести деталь лассо · L")
                    .clicked()
                {
                    self.select_tool(Tool::Lasso);
                }
                ui.weak("Выделите область на слое.");
                return;
            }
            for (t, g, h) in [
                ("Вырезать на слой", false, false),
                ("Вырезать и восстановить", false, true),
                ("Дорисовать край", true, false),
            ] {
                if ui
                    .add_enabled(
                        self.doc.editable() && (g || self.doc.can_add()),
                        Button::new(t),
                    )
                    .on_disabled_hover_text(
                        "Нужен видимый разблокированный слой и место для детали",
                    )
                    .clicked()
                {
                    self.selection(g, h);
                }
            }
        });
    }
}
