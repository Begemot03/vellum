use super::*;

fn mark(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(24., 24.), Sense::hover());
    let p = |x, y| r.min + vec2(x, y);
    ui.painter().add(Shape::convex_polygon(
        vec![p(0., 4.), p(7., 4.), p(12., 14.), p(9., 21.)],
        ACCENT,
        Stroke::NONE,
    ));
    ui.painter().add(Shape::convex_polygon(
        vec![p(14., 4.), p(23., 4.), p(13., 21.), p(10., 21.)],
        Color32::from_rgb(198, 223, 208),
        Stroke::NONE,
    ));
}
use crate::icons::{Glyph, icon};

impl App {
    pub(crate) fn shortcuts(&mut self, ctx: &Context) {
        let m = ctx.input(|i| i.modifiers);
        let key = |k| ctx.input(|i| i.key_pressed(k));
        if self.drawing {
            if key(Key::Escape) {
                self.cancel_gesture();
            }
            return;
        }
        let (copy, cut, paste, release) = ctx.input(|i| {
            (
                i.events.contains(&Event::Copy),
                i.events.contains(&Event::Cut),
                i.events.iter().any(|e| matches!(e, Event::Paste(_))),
                i.key_released(Key::V),
            )
        });
        if copy || m.command && key(Key::C) {
            self.copy(ctx, false);
        }
        if cut || m.command && key(Key::X) {
            self.copy(ctx, true);
        }
        // egui-winit forwards Paste only for a text clipboard. The key-up still arrives for images.
        if paste || m.command && key(Key::V) {
            self.paste(false);
            self.paste_seen = true;
        }
        if release {
            if m.command && !self.paste_seen {
                self.paste(false);
            }
            self.paste_seen = false;
        }
        if m.command {
            if key(Key::Z) {
                self.history(m.shift);
            }
            if key(Key::Y) {
                self.history(true);
            }
            if key(Key::N) {
                self.request(Action::New, ctx);
            }
            if key(Key::O) {
                self.request(Action::Open, ctx);
            }
            if key(Key::S) {
                self.save(m.shift);
            }
            if key(Key::A) {
                self.toggle_selection(true);
            }
            if key(Key::D) {
                self.toggle_selection(false);
            }
            if key(Key::J) {
                self.paste(true);
            }
            if key(Key::T) && self.doc.editable() {
                self.transform = Some(Transform::default());
            }
        } else {
            for (t, _, _, k) in TOOLS {
                if key(k) {
                    self.select_tool(t);
                }
            }
            if key(Key::D) {
                self.ink = [0; 3];
                self.background = [255; 3];
            }
            if key(Key::X) {
                std::mem::swap(&mut self.ink, &mut self.background);
            }
            if key(Key::Delete) {
                self.clear_selected();
            }
            if key(Key::Escape) {
                self.toggle_selection(false);
            }
            if key(Key::F) {
                self.fit = true;
            }
            if key(Key::Tab) {
                self.hide_panels = !self.hide_panels;
                ctx.input_mut(|i| {
                    i.consume_key(Modifiers::NONE, Key::Tab);
                });
            }
            if key(Key::Num1) {
                self.zoom = 1. / ctx.pixels_per_point();
            }
            if key(Key::F1) {
                self.help = true;
            }
            let s = &mut self.settings[self.tool as usize];
            if key(Key::OpenBracket) {
                s.size = (s.size / 1.25).max(1.);
            }
            if key(Key::CloseBracket) {
                s.size = (s.size * 1.25).min(200.);
            }
        }
        if key(Key::Plus) || key(Key::Equals) {
            self.zoom = (self.zoom * 1.25).min(64.);
        }
        if key(Key::Minus) {
            self.zoom = (self.zoom / 1.25).max(0.02);
        }
    }
    fn edit_menu(&mut self, ui: &mut Ui, ctx: &Context) {
        let selected = self.doc.region.is_some();
        let editable = self.doc.editable();
        for (cmd, text, ok) in [
            (0, "Копировать     Ctrl+C", selected),
            (1, "Вырезать     Ctrl+X", selected && editable),
            (2, "Вставить     Ctrl+V", self.doc.can_add()),
            (
                3,
                "Дублировать фрагмент     Ctrl+J",
                selected && self.doc.can_add(),
            ),
            (4, "Удалить выделенное     Delete", selected && editable),
            (5, "Выделить всё     Ctrl+A", true),
            (6, "Снять выделение     Ctrl+D", selected),
            (7, "Трансформация…     Ctrl+T", editable),
        ] {
            if ui.add_enabled(ok, Button::new(text)).clicked() {
                ui.close_menu();
                match cmd {
                    0 => self.copy(ctx, false),
                    1 => self.copy(ctx, true),
                    2 => self.paste(false),
                    3 => self.paste(true),
                    4 => self.clear_selected(),
                    5 => self.toggle_selection(true),
                    6 => self.toggle_selection(false),
                    _ => self.transform = Some(Transform::default()),
                }
            }
        }
    }
    fn extra_dialogs(&mut self, ctx: &Context) {
        if self.pending.is_some() {
            return;
        }
        if let Some(mut title) = self.rename_doc.take() {
            let mut done = false;
            Window::new("Название документа")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    let r = ui.add(TextEdit::singleline(&mut title).char_limit(100));
                    r.request_focus();
                    if ui.button("Применить").clicked() || ui.input(|i| i.key_pressed(Key::Enter))
                    {
                        if !title.trim().is_empty() {
                            if title.trim() != self.doc.title {
                                self.checkpoint();
                                self.doc.title = title.trim().into();
                            }
                            done = true;
                        }
                    }
                    if ui.button("Отмена").clicked() || ui.input(|i| i.key_pressed(Key::Escape))
                    {
                        done = true;
                    }
                });
            if !done {
                self.rename_doc = Some(title);
            }
        } else if let Some((pos, mut text)) = self.text_entry.take() {
            let mut done = false;
            Window::new("Текст на слое")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        TextEdit::multiline(&mut text)
                            .desired_rows(3)
                            .char_limit(2048),
                    )
                    .request_focus();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!text.trim().is_empty(), Button::new("Нанести текст"))
                            .clicked()
                        {
                            self.checkpoint();
                            lettering::write(
                                &mut self.doc,
                                &text,
                                pos,
                                self.settings[Tool::Text as usize],
                                self.ink,
                            );
                            self.update_active_texture();
                            done = true;
                        }
                        if ui.button("Отмена").clicked() || ui.input(|i| i.key_pressed(Key::Escape))
                        {
                            done = true;
                        }
                    });
                });
            if !done {
                self.text_entry = Some((pos, text));
            }
        } else if self.png_dialog {
            Window::new("Экспорт PNG")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        for (v, t) in self.png_size.iter_mut().zip(["Ширина", "Высота"])
                        {
                            ui.label(t);
                            ui.add(DragValue::new(v).range(1..=files::MAX_SIDE).suffix(" px"));
                        }
                    });
                    ui.checkbox(&mut self.transparent, "Сохранить прозрачность");
                    if !self.transparent {
                        ui.horizontal(|ui| {
                            ui.label("Фон");
                            ui.color_edit_button_srgb(&mut self.background);
                        });
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Экспортировать…").clicked()
                            && let Some(path) = rfd::FileDialog::new()
                                .add_filter("PNG", &["png"])
                                .set_file_name(format!("{}.png", self.doc.title))
                                .save_file()
                        {
                            if !path
                                .extension()
                                .is_some_and(|e| e.eq_ignore_ascii_case("png"))
                            {
                                self.status = "Укажите расширение .png".into();
                                return;
                            }
                            let doc = self.doc.clone();
                            let size = self.png_size;
                            let bg = (!self.transparent).then_some(self.background);
                            self.export_job = Some(std::thread::spawn(move || {
                                files::png(&path, &doc, size, bg)?;
                                Ok(path)
                            }));
                            self.png_dialog = false;
                        }
                        if ui.button("Отмена").clicked() {
                            self.png_dialog = false;
                        }
                    });
                });
        } else if let Some(mut tr) = self.transform.take() {
            let mut done = false;
            Window::new("Трансформация")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(if self.doc.region.is_some() {
                        "Выделенный фрагмент"
                    } else {
                        "Весь активный слой"
                    });
                    for (v, t) in tr.scale.iter_mut().zip(["Ширина", "Высота"]) {
                        ui.horizontal(|ui| {
                            ui.label(t);
                            ui.add(DragValue::new(v).range(1.0..=800.).suffix("%"));
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.label("Поворот");
                        ui.add(
                            DragValue::new(&mut tr.angle)
                                .range(-360.0..=360.)
                                .suffix("°"),
                        );
                    });
                    ui.checkbox(&mut tr.mirror[0], "Отразить по горизонтали");
                    ui.checkbox(&mut tr.mirror[1], "Отразить по вертикали");
                    ui.horizontal(|ui| {
                        if ui.button("Применить").clicked() {
                            self.apply_transform(tr, [0, 0]);
                            done = true;
                        }
                        if ui.button("Отмена").clicked() {
                            done = true;
                        }
                    });
                });
            if !done {
                self.transform = Some(tr);
            }
        } else if self.help {
            Window::new("Горячие клавиши")
                .open(&mut self.help)
                .resizable(false)
                .show(ctx, |ui| {
                    Grid::new("keys").spacing(vec2(22., 6.)).show(ui, |ui| {
                        for (k, t) in [
                            ("J · Alt+клик", "Ретушь · выбрать образец штампа"),
                            ("B / E / G / I", "Кисть, ластик, заливка, пипетка"),
                            ("L / M / V / H", "Лассо, выделение, перемещение, рука"),
                            ("U / R / O / T", "Линия, прямоугольник, эллипс, текст"),
                            ("[ / ]", "Диаметр"),
                            ("X / D", "Поменять / сбросить цвета"),
                            ("Shift / Alt + выделение", "Добавить / вычесть область"),
                            ("Ctrl+A / Ctrl+D", "Выделить всё / снять выделение"),
                            ("Ctrl+C / X / V", "Копирование, вырезание, вставка"),
                            ("Ctrl+J / Delete", "Дублировать / очистить выделение"),
                            ("Ctrl+T", "Трансформация"),
                            ("Ctrl+Z / Ctrl+Shift+Z", "Отменить / повторить"),
                            ("Ctrl+N / O / S", "Создать / открыть / сохранить"),
                            ("Ctrl+колесо / + / −", "Масштаб"),
                            ("Space + перетаскивание", "Панорама"),
                            ("F / 1 / Tab", "Вписать / 100% / скрыть панели"),
                        ] {
                            ui.monospace(k);
                            ui.label(t);
                            ui.end_row();
                        }
                    });
                });
        }
    }
    pub fn frame(&mut self, ctx: &Context) {
        if self.export_job.as_ref().is_some_and(|j| j.is_finished()) {
            self.status = match self.export_job.take().unwrap().join() {
                Ok(Ok(p)) => format!("Экспортировано · {}", p.display()),
                Ok(Err(e)) => format!("Ошибка экспорта · {e:#}"),
                Err(_) => "Не удалось завершить экспорт".into(),
            };
        }
        if self.repair_job.as_ref().is_some_and(|j| j.is_finished()) {
            self.finish_repair();
        }
        let busy = self.repair_job.is_some() || self.export_job.is_some();
        if busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing {
            if busy {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            } else if self.dirty {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.pending = Some(Action::Close);
            }
        }
        let enabled = self.repair_job.is_none()
            && self.pending.is_none()
            && !self.new_dialog
            && self.rename.is_none()
            && self.rename_doc.is_none()
            && self.text_entry.is_none()
            && self.transform.is_none()
            && !self.png_dialog
            && !self.help;
        let typing = ctx
            .memory(|m| m.focused())
            .is_some_and(|id| text_edit::TextEditState::load(ctx, id).is_some());
        if enabled && !typing && !ctx.memory(|m| m.any_popup_open()) {
            self.shortcuts(ctx);
        }
        self.sync_textures(ctx);
        TopBottomPanel::top("bar")
            .exact_height(44.)
            .show(ctx, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    ui.horizontal_centered(|ui| {
                        mark(ui);
                        ui.strong("Vellum");
                        ui.separator();
                        ui.menu_button("Файл", |ui| {
                            for (name, a) in [
                                ("Новый холст     Ctrl+N", Action::New),
                                ("Открыть…     Ctrl+O", Action::Open),
                            ] {
                                if ui.button(name).clicked() {
                                    ui.close_menu();
                                    self.request(a, ctx);
                                }
                            }
                            if ui.button("Импорт PNG на слой…").clicked() {
                                ui.close_menu();
                                self.import_png();
                            }
                            ui.separator();
                            if ui.button("Сохранить проект     Ctrl+S").clicked() {
                                ui.close_menu();
                                self.save(false);
                            }
                            if ui.button("Сохранить как…").clicked() {
                                ui.close_menu();
                                self.save(true);
                            }
                        });
                        ui.menu_button("Правка", |ui| self.edit_menu(ui, ctx));
                        ui.menu_button("Вид", |ui| {
                            if ui.button("Показать / скрыть панели     Tab").clicked()
                            {
                                self.hide_panels = !self.hide_panels;
                                ui.close_menu();
                            }
                            if ui.button("Горячие клавиши     F1").clicked() {
                                self.help = true;
                                ui.close_menu();
                            }
                        });
                        ui.separator();
                        if ui
                            .add_sized(
                                [ui.available_width().min(165.), 28.],
                                Button::new(format!(
                                    "{}{}",
                                    if self.dirty { "•  " } else { "" },
                                    self.doc.title
                                ))
                                .frame(false)
                                .truncate(),
                            )
                            .on_hover_text("Изменить название документа")
                            .clicked()
                        {
                            self.rename_doc = Some(self.doc.title.clone());
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_enabled_ui(self.export_job.is_none(), |ui| {
                                ui.menu_button(
                                    RichText::new("Экспорт").strong().color(ACCENT),
                                    |ui| {
                                        if ui.button("Изображение PNG…").clicked() {
                                            self.png_size = [self.doc.w, self.doc.h];
                                            self.png_dialog = true;
                                            ui.close_menu();
                                        }
                                        if ui.button("Детали для Spine…").clicked() {
                                            self.export();
                                            ui.close_menu();
                                        }
                                    },
                                );
                            });
                            ui.add_enabled_ui(!self.redo.is_empty(), |ui| {
                                if icon(ui, Glyph::Redo, false, "Повторить · Ctrl+Shift+Z")
                                    .clicked()
                                {
                                    self.history(true);
                                }
                            });
                            ui.add_enabled_ui(!self.undo.is_empty(), |ui| {
                                if icon(ui, Glyph::Undo, false, "Отменить · Ctrl+Z").clicked()
                                {
                                    self.history(false);
                                }
                            });
                        });
                    });
                });
            });
        TopBottomPanel::bottom("status")
            .exact_height(36.)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.monospace(format!("{} × {}", self.doc.w, self.doc.h));
                    if let Some(s) = &self.doc.region {
                        let [l, t, r, b] = s.bounds;
                        ui.separator();
                        ui.label(format!("Выделено {} × {}", r - l, b - t));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .button("Вписать")
                            .on_hover_text("Вписать в окно · F")
                            .clicked()
                        {
                            self.fit = true;
                        }
                        if ui.button("+").on_hover_text("Увеличить · +").clicked() {
                            self.zoom = (self.zoom * 1.25).min(64.);
                        }
                        if ui
                            .button(format!("{:.0}%", self.zoom * ctx.pixels_per_point() * 100.))
                            .on_hover_text("Масштаб 100% · 1")
                            .clicked()
                        {
                            self.zoom = 1. / ctx.pixels_per_point();
                        }
                        if ui.button("−").on_hover_text("Уменьшить · −").clicked() {
                            self.zoom = (self.zoom / 1.25).max(0.02);
                        }
                        if busy {
                            ui.spinner();
                            ui.label(if self.repair_job.is_some() {
                                self.status.as_str()
                            } else {
                                "Экспорт…"
                            });
                        } else {
                            ui.add(
                                Label::new(RichText::new(&self.status).size(13.).color(MUTED))
                                    .truncate(),
                            )
                            .on_hover_text(&self.status);
                        }
                    });
                });
            });
        if !self.hide_panels {
            SidePanel::left("tools")
                .exact_width(174.)
                .resizable(false)
                .show(ctx, |ui| {
                    ScrollArea::vertical()
                        .id_salt("tool_scroll")
                        .show(ui, |ui| {
                            ui.add_enabled_ui(enabled, |ui| self.left(ui));
                        });
                });
            SidePanel::right("layers")
                .exact_width(244.)
                .resizable(false)
                .show(ctx, |ui| {
                    ScrollArea::vertical().id_salt("inspector").show(ui, |ui| {
                        ui.add_enabled_ui(enabled, |ui| self.right(ui));
                    });
                });
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::from_rgb(54, 60, 67)))
            .show(ctx, |ui| self.canvas(ui, enabled));
        self.dialogs(ctx);
        self.extra_dialogs(ctx);
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.frame(ctx);
    }
}
