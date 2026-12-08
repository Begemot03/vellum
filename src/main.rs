#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod canvas;
mod editing;
mod files;
mod icons;
mod lettering;
mod paint;
mod panels;
mod region;
mod retouch;
mod shapes;
mod workspace;
use eframe::egui::*;
use image::{Rgba, RgbaImage};
use paint::{Document, Point};
use region::{Combine, Fragment, Transform};
use shapes::Settings;
use std::{path::PathBuf, sync::Arc};

const ACCENT: Color32 = Color32::from_rgb(142, 191, 174);
const PANEL: Color32 = Color32::from_rgb(43, 48, 55);
const MUTED: Color32 = Color32::from_rgb(186, 195, 203);
#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Brush,
    Eraser,
    Retouch,
    Bucket,
    Picker,
    Lasso,
    Marquee,
    Move,
    Hand,
    Line,
    Rect,
    Ellipse,
    Text,
}
const TOOLS: [(Tool, &str, &str, Key); 13] = [
    (Tool::Brush, "Кисть", "B", Key::B),
    (Tool::Eraser, "Ластик", "E", Key::E),
    (Tool::Retouch, "Ретушь", "J", Key::J),
    (Tool::Bucket, "Заливка", "G", Key::G),
    (Tool::Picker, "Пипетка", "I", Key::I),
    (Tool::Lasso, "Лассо", "L", Key::L),
    (Tool::Marquee, "Прямоугольное выделение", "M", Key::M),
    (Tool::Move, "Перемещение", "V", Key::V),
    (Tool::Hand, "Рука", "H", Key::H),
    (Tool::Line, "Линия", "U", Key::U),
    (Tool::Rect, "Прямоугольник", "R", Key::R),
    (Tool::Ellipse, "Эллипс", "O", Key::O),
    (Tool::Text, "Текст", "T", Key::T),
];
#[derive(Clone, Copy)]
enum Action {
    New,
    Open,
    Close,
}
struct App {
    doc: Document,
    undo: Vec<Document>,
    redo: Vec<Document>,
    path: Option<PathBuf>,
    saved_revision: u64,
    next_revision: u64,
    background: [u8; 3],
    settings: [Settings; TOOLS.len()],
    combine: Combine,
    gesture_mode: Combine,
    origin: Option<Point>,
    end: Option<Point>,
    move_preview: Option<canvas::MovePreview>,
    clipboard: Option<Fragment>,
    paste_seen: bool,
    os_clipboard: editing::ImageClipboard,
    text_entry: Option<(Point, String)>,
    hide_panels: bool,
    help: bool,
    transform: Option<Transform>,
    png_dialog: bool,
    png_size: [u32; 2],
    transparent: bool,
    rename_doc: Option<String>,
    repair_job: Option<std::thread::JoinHandle<anyhow::Result<region::ProcessedEdit>>>,
    export_job: Option<std::thread::JoinHandle<anyhow::Result<PathBuf>>>,
    hex: String,
    opacity_drag: bool,
    dirty: bool,
    tool: Tool,
    ink: [u8; 3],

    coverage: Vec<u8>,
    stamp: Option<retouch::Stamp>,
    retouch_preview: Option<TextureHandle>,
    zoom: f32,
    pan: Vec2,
    fit: bool,
    textures: Vec<TextureHandle>,
    checker: TextureHandle,
    last: Option<Point>,
    poly: Vec<Point>,
    drawing: bool,
    pan_anchor: Option<(Pos2, Vec2)>,
    scrolling: bool,
    status: String,
    new_dialog: bool,
    dimensions: [u32; 2],
    pending: Option<Action>,
    closing: bool,
    rename: Option<String>,
}
impl App {
    fn new(ctx: &Context) -> Self {
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let mut style = (*ctx.style()).clone();
        style.visuals = Visuals::dark();
        style.visuals.panel_fill = PANEL;
        style.visuals.window_fill = PANEL;
        style.visuals.selection.bg_fill = Color32::from_rgb(57, 82, 76);
        style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(44, 48, 54);
        style.spacing.item_spacing = vec2(7., 7.);
        style.spacing.button_padding = vec2(9., 5.);
        style.visuals.override_text_color = Some(Color32::from_rgb(227, 232, 235));
        style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(57, 64, 72);
        style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(57, 64, 72);
        style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(74, 85, 94);
        style.visuals.widgets.active.weak_bg_fill = Color32::from_rgb(69, 97, 89);
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        style.spacing.interact_size = vec2(32., 28.);
        style.spacing.item_spacing = vec2(6., 6.);
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(12.));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        ctx.set_style(style);
        let checker = ctx.load_texture(
            "transparency",
            ColorImage {
                size: [2, 2],
                pixels: vec![
                    Color32::from_gray(93),
                    Color32::from_gray(113),
                    Color32::from_gray(113),
                    Color32::from_gray(93),
                ],
            },
            TextureOptions::NEAREST_REPEAT,
        );
        Self {
            doc: Document::from_image(RgbaImage::new(1024, 1024), "Слой 1".into()),
            undo: vec![],
            redo: vec![],
            path: None,
            saved_revision: 0,
            next_revision: 1,
            background: [255; 3],
            settings: std::array::from_fn(|i| Settings {
                size: if i == Tool::Text as usize {
                    32.
                } else if i <= Tool::Retouch as usize {
                    12.
                } else {
                    3.
                },
                ..Default::default()
            }),
            combine: Combine::Replace,
            gesture_mode: Combine::Replace,
            origin: None,
            end: None,
            move_preview: None,
            clipboard: None,
            paste_seen: false,
            os_clipboard: editing::ImageClipboard::System(None),
            text_entry: None,
            hide_panels: false,
            help: false,
            transform: None,
            png_dialog: false,
            png_size: [1024; 2],
            transparent: true,
            rename_doc: None,
            export_job: None,
            repair_job: None,
            hex: String::new(),
            opacity_drag: false,
            dirty: false,
            tool: Tool::Brush,
            ink: [226, 224, 212],

            coverage: vec![],
            stamp: None,
            retouch_preview: None,
            zoom: 1.,
            pan: Vec2::ZERO,
            fit: true,
            textures: vec![],
            checker,
            last: None,
            poly: vec![],
            drawing: false,
            scrolling: false,
            pan_anchor: None,
            status: "Готово".into(),
            new_dialog: false,
            dimensions: [1024, 1024],
            pending: None,
            closing: false,
            rename: None,
        }
    }
    fn checkpoint(&mut self) {
        self.snapshot();
        self.doc.revision = self.next_revision;
        self.next_revision += 1;
        self.dirty = true;
    }
    fn snapshot(&mut self) {
        let budget = (48 * 1024 * 1024 / (self.doc.w * self.doc.h)).clamp(2, 40) as usize;
        if self.undo.len() >= budget {
            self.undo.remove(0);
        }
        self.undo.push(self.doc.clone());
        self.redo.clear();
    }
    fn history(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(doc) = from.pop() {
            self.stamp = None;
            to.push(std::mem::replace(&mut self.doc, doc));
            self.textures.clear();
            self.poly.clear();
            self.dirty = self.doc.revision != self.saved_revision;
            self.cancel_gesture();
            self.last = None;
            self.drawing = false;
        }
    }
    fn reset(&mut self, d: Document, title: String, path: Option<PathBuf>) {
        if let Some(fragment) = &mut self.clipboard {
            fragment.center_on(&d);
        }
        self.stamp = None;
        self.doc = d;
        self.path = path;
        self.doc.title = title;
        self.saved_revision = self.doc.revision;
        self.cancel_gesture();
        self.dirty = false;
        self.undo.clear();
        self.redo.clear();
        self.poly.clear();
        self.textures.clear();
        self.fit = true;
        self.drawing = false;
        self.last = None;
        self.status = "Готово".into();
    }
    fn save(&mut self, choose: bool) -> bool {
        let ext = "vellum";
        let path = if !choose && self.path.is_some() {
            self.path.clone()
        } else {
            rfd::FileDialog::new()
                .add_filter(ext, &[ext])
                .set_file_name(format!("{}.{ext}", self.doc.title))
                .save_file()
        };
        let Some(path) = path else { return false };
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
        {
            self.status = format!("Выберите имя файла с расширением .{ext}");
            return false;
        }
        match files::save(&path, &self.doc) {
            Ok(()) => {
                self.saved_revision = self.doc.revision;
                self.path = Some(path.clone());
                self.dirty = false;
                self.status = format!("Сохранено · {}", path.display());
                true
            }
            Err(e) => {
                self.status = format!("Ошибка сохранения · {e:#}");
                false
            }
        }
    }
    fn request(&mut self, a: Action, ctx: &Context) {
        if self.dirty {
            self.pending = Some(a)
        } else {
            self.perform(a, ctx)
        }
    }
    fn perform(&mut self, a: Action, ctx: &Context) {
        match a {
            Action::New => self.new_dialog = true,
            Action::Close => {
                self.closing = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Action::Open => {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("Изображения и проекты", &["png", "jpg", "jpeg", "vellum"])
                    .pick_file()
                {
                    match files::open(&p) {
                        Ok(d) => {
                            let title = if files::project(&p) {
                                d.title.clone()
                            } else {
                                p.file_stem().unwrap_or_default().to_string_lossy().into()
                            };
                            let path = files::project(&p).then_some(p);
                            self.reset(d, title, path);
                        }
                        Err(e) => self.status = format!("Ошибка открытия · {e:#}"),
                    }
                }
            }
        }
    }
    fn export(&mut self) {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title("Куда экспортировать детали Spine?")
            .pick_folder()
        {
            let d = self.doc.clone();
            self.export_job = Some(std::thread::spawn(move || files::spine(&dir, &d)));
        }
    }
    fn select_tool(&mut self, t: Tool) {
        if self.tool != t {
            self.cancel_gesture();
            self.tool = t;
        }
    }
    fn selection(&mut self, grow: bool, heal: bool) {
        if self.repair_job.is_some() {
            return;
        }
        let doc = self.doc.clone();
        self.status = if grow {
            "Дорисовка края…"
        } else {
            "Вырезание детали…"
        }
        .into();
        self.repair_job = Some(std::thread::spawn(move || doc.spine_part(grow, heal)));
    }
    fn finish_repair(&mut self) {
        let Some(job) = self.repair_job.take() else {
            return;
        };
        match job.join() {
            Ok(Ok(part)) => {
                let mut doc = part.document;
                self.checkpoint();
                doc.revision = self.doc.revision;
                if doc.active != self.doc.active {
                    self.stamp = None;
                }
                self.doc = doc;
                self.textures.clear();
                self.status = part.status.into();
            }
            Ok(Err(e)) => self.status = e.to_string(),
            Err(_) => self.status = "Не удалось завершить обработку".into(),
        }
    }
    fn dialogs(&mut self, ctx: &Context) {
        if let Some(a) = self.pending {
            Window::new("Сохранить изменения?")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(&self.doc.title);
                    ui.horizontal(|ui| {
                        if ui.button("Сохранить").clicked() && self.save(false) {
                            self.pending = None;
                            self.perform(a, ctx);
                        }
                        if ui.button("Продолжить без сохранения").clicked() {
                            self.pending = None;
                            self.perform(a, ctx);
                        }
                        if ui.button("Отмена").clicked() {
                            self.pending = None;
                        }
                    });
                });
        } else if self.new_dialog {
            Window::new("Новый холст")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        for (v, label) in self.dimensions.iter_mut().zip(["Ширина", "Высота"])
                        {
                            ui.label(label);
                            ui.add(DragValue::new(v).range(1..=files::MAX_SIDE).suffix(" px"));
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Создать").clicked() {
                            let [w, h] = self.dimensions;
                            self.reset(
                                Document::from_image(RgbaImage::new(w, h), "Слой 1".into()),
                                "Без названия".into(),
                                None,
                            );
                            self.new_dialog = false;
                        }
                        if ui.button("Отмена").clicked() {
                            self.new_dialog = false;
                        }
                    });
                });
        } else if let Some(mut name) = self.rename.take() {
            let mut done = false;
            Window::new("Название слоя")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.add(TextEdit::singleline(&mut name).char_limit(100))
                        .request_focus();
                    if ui.button("Применить").clicked() || ui.input(|i| i.key_pressed(Key::Enter))
                    {
                        if !name.trim().is_empty() {
                            self.checkpoint();
                            self.doc.layers[self.doc.active].name = name.trim().into();
                            done = true;
                        }
                    }
                    if ui.button("Отмена").clicked() || ui.input(|i| i.key_pressed(Key::Escape))
                    {
                        done = true;
                    }
                });
            if !done {
                self.rename = Some(name);
            }
        }
    }
}

fn main() -> eframe::Result<()> {
    eframe::run_native(
        "Vellum",
        eframe::NativeOptions {
            viewport: ViewportBuilder::default()
                .with_icon(
                    eframe::icon_data::from_png_bytes(include_bytes!("../assets/vellum.png"))
                        .expect("embedded Vellum icon"),
                )
                .with_inner_size([1220., 820.])
                .with_min_inner_size([850., 530.]),
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}

#[cfg(test)]
mod scenarios;
