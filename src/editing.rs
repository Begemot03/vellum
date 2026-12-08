use super::*;
use arboard::{Clipboard, Error as ClipboardError, ImageData};

pub enum ImageClipboard {
    System(Option<Clipboard>),
    #[cfg(test)]
    Memory(Option<ImageData<'static>>),
}

impl ImageClipboard {
    fn system(slot: &mut Option<Clipboard>) -> Result<&mut Clipboard, ClipboardError> {
        match slot {
            Some(clipboard) => Ok(clipboard),
            None => Ok(slot.insert(Clipboard::new()?)),
        }
    }

    fn read(&mut self) -> Result<ImageData<'static>, ClipboardError> {
        match self {
            Self::System(slot) => Self::system(slot)?.get_image(),
            #[cfg(test)]
            Self::Memory(image) => image.clone().ok_or(ClipboardError::ContentNotAvailable),
        }
    }

    fn write(&mut self, image: ImageData<'_>) -> Result<(), ClipboardError> {
        match self {
            Self::System(slot) => Self::system(slot)?.set_image(image),
            #[cfg(test)]
            Self::Memory(slot) => {
                *slot = Some(image.to_owned_img());
                Ok(())
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum LayerAction {
    New,
    Duplicate,
    Delete,
    Merge,
    Rename,
}
impl App {
    pub fn cancel_gesture(&mut self) {
        self.drawing = false;
        self.last = None;
        self.origin = None;
        self.end = None;
        self.poly.clear();
        self.move_preview = None;
        self.retouch_preview = None;
        self.scrolling = false;
    }
    pub fn layer_allowed(&self, a: LayerAction) -> bool {
        let i = self.doc.active;
        let l = &self.doc.layers[i];
        match a {
            LayerAction::New | LayerAction::Duplicate => self.doc.can_add(),
            LayerAction::Delete => !l.locked && self.doc.layers.len() > 1,
            LayerAction::Merge => {
                i > 0
                    && self.doc.editable()
                    && self.doc.layers[i - 1].visible
                    && !self.doc.layers[i - 1].locked
            }
            LayerAction::Rename => !l.locked,
        }
    }
    pub fn layer_action(&mut self, a: LayerAction) {
        if !self.layer_allowed(a) {
            return;
        }
        self.cancel_gesture();
        let i = self.doc.active;
        if a == LayerAction::Rename {
            self.rename = Some(self.doc.layers[i].name.clone());
            return;
        }
        self.stamp = None;
        self.checkpoint();
        match a {
            LayerAction::New => self.doc.insert(
                RgbaImage::new(self.doc.w, self.doc.h),
                format!("Слой {}", self.doc.layers.len() + 1),
            ),
            LayerAction::Duplicate => {
                let mut l = self.doc.layers[i].clone();
                l.name = format!("{} — копия", l.name);
                l.locked = false;
                self.doc.layers.insert(i + 1, l);
                self.doc.active += 1;
            }
            LayerAction::Delete => {
                self.doc.layers.remove(i);
                self.doc.active = i.min(self.doc.layers.len() - 1);
            }
            LayerAction::Merge => {
                let upper = self.doc.layers.remove(i);
                let lower = &mut self.doc.layers[i - 1];
                let mut img = RgbaImage::new(self.doc.w, self.doc.h);
                lower.composite(&mut img);
                upper.composite(&mut img);
                lower.pixels = Arc::new(img);
                lower.opacity = 100;
                self.doc.active -= 1;
            }
            LayerAction::Rename => unreachable!(),
        }
        self.textures.clear();
    }
    pub fn reorder(&mut self, from: usize, to: usize) {
        if from == to || self.doc.layers[from].locked {
            return;
        }
        self.cancel_gesture();
        self.checkpoint();
        self.stamp = None;
        let l = self.doc.layers.remove(from);
        self.doc.layers.insert(to, l);
        self.doc.active = to;
        self.textures.clear();
    }
    pub fn import_png(&mut self) {
        if !self.doc.can_add() {
            self.status = "Достигнут лимит слоёв".into();
            return;
        }
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("PNG", &["png"])
            .pick_file()
        {
            match files::open(&path) {
                Ok(d) => {
                    let (w, h) = (self.doc.w, self.doc.h);
                    if d.w > w || d.h > h {
                        self.status =
                            "Изображение больше холста. Откройте его через меню «Файл».".into();
                        return;
                    }
                    let mut img = RgbaImage::new(w, h);
                    image::imageops::replace(
                        &mut img,
                        &*d.layers[0].pixels,
                        ((w - d.w) / 2).into(),
                        ((h - d.h) / 2).into(),
                    );
                    self.checkpoint();
                    self.stamp = None;
                    self.doc.insert(img, d.layers[0].name.clone());
                    self.textures.clear();
                }
                Err(e) => self.status = format!("Ошибка импорта · {e:#}"),
            }
        }
    }
    pub fn clear_selected(&mut self) {
        if self.doc.region.is_some() && self.doc.editable() {
            self.checkpoint();
            self.doc.clear_area();
            self.update_active_texture();
        }
    }
    pub fn copy(&mut self, ctx: &Context, cut: bool) {
        if self.doc.region.is_none() || (cut && !self.doc.editable()) {
            return;
        }
        let mut part = Fragment::extract(&self.doc);
        let opacity = self.doc.layers[self.doc.active].opacity as u32;
        for p in part.pixels.pixels_mut() {
            p[3] = ((p[3] as u32 * opacity + 50) / 100) as u8;
        }
        let written = self.os_clipboard.write(ImageData {
            width: part.pixels.width() as usize,
            height: part.pixels.height() as usize,
            bytes: std::borrow::Cow::Borrowed(part.pixels.as_raw()),
        });
        if written.is_err() {
            ctx.copy_image(ColorImage::from_rgba_unmultiplied(
                [part.pixels.width() as usize, part.pixels.height() as usize],
                part.pixels.as_raw(),
            ));
        }
        self.clipboard = Some(part);
        if cut {
            self.clear_selected();
        }
    }
    pub fn paste(&mut self, duplicate: bool) {
        if !self.doc.can_add() {
            self.status = "Достигнут лимит слоёв".into();
            return;
        }
        let part = if duplicate {
            if self.doc.region.is_none() {
                return;
            }
            Fragment::extract(&self.doc)
        } else {
            match self.os_clipboard.read() {
                Ok(img) => {
                    if img.width > files::MAX_SIDE as usize || img.height > files::MAX_SIDE as usize
                    {
                        self.status = "Изображение в буфере слишком большое".into();
                        return;
                    }
                    if let Some(p) = self.clipboard.as_ref().filter(|p| {
                        p.pixels.dimensions() == (img.width as u32, img.height as u32)
                            && p.pixels.as_raw().as_slice() == img.bytes.as_ref()
                    }) {
                        p.clone()
                    } else {
                        let Some(pixels) = RgbaImage::from_raw(
                            img.width as u32,
                            img.height as u32,
                            img.bytes.into_owned(),
                        ) else {
                            return;
                        };
                        let mut fragment = Fragment {
                            mask: vec![1; (pixels.width() * pixels.height()) as usize],
                            pixels,
                            origin: [0, 0],
                        };
                        fragment.center_on(&self.doc);
                        fragment
                    }
                }
                Err(ClipboardError::ContentNotAvailable) => {
                    self.status = "В буфере нет изображения".into();
                    return;
                }
                Err(ClipboardError::ConversionFailure) => {
                    self.status = "Не удалось прочитать изображение из буфера".into();
                    return;
                }
                Err(e) => {
                    if let Some(p) = &self.clipboard {
                        p.clone()
                    } else {
                        self.status = format!("Буфер обмена недоступен · {e}");
                        return;
                    }
                }
            }
        };
        let mut img = RgbaImage::new(self.doc.w, self.doc.h);
        let mask = part.paste(&mut img, 0, 0);
        if !mask.contains(&1) {
            self.status = "Фрагмент за пределами холста".into();
            return;
        }
        self.checkpoint();
        let opacity = if duplicate {
            self.doc.layers[self.doc.active].opacity
        } else {
            100
        };
        self.stamp = None;
        self.doc.insert(img, "Фрагмент".into());
        self.doc.layers[self.doc.active].opacity = opacity;
        self.doc.select(mask, Combine::Replace);
        self.select_tool(Tool::Move);
        self.textures.clear();
    }
    pub fn apply_transform(&mut self, tr: Transform, offset: [i32; 2]) {
        if !self.doc.editable() {
            return;
        }
        self.checkpoint();
        self.doc.transform(tr, offset);
        self.update_active_texture();
    }
    pub fn toggle_selection(&mut self, all: bool) {
        if !all && self.doc.region.is_none() {
            return;
        }
        self.snapshot();
        if all {
            self.doc.select(
                vec![1; (self.doc.w * self.doc.h) as usize],
                Combine::Replace,
            )
        } else {
            self.doc.region = None;
        }
    }
}
