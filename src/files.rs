use crate::paint::{Document, Layer};
use anyhow::{Context, Result, ensure};
use image::{ImageFormat, ImageReader, RgbaImage};
use serde_json::{Map, json};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

const MAGIC: &[u8; 8] = b"VELLUM02";
pub const MAX_SIDE: u32 = 4096;
fn dimensions(w: u32, h: u32) -> Result<()> {
    ensure!(
        w > 0 && h > 0 && w <= MAX_SIDE && h <= MAX_SIDE,
        "Размер холста должен быть от 1 до {MAX_SIDE} пикселей по каждой стороне"
    );
    Ok(())
}
fn integer(r: &mut impl Read) -> Result<u32> {
    let mut b = [0; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}
fn block(r: &mut impl Read, limit: usize) -> Result<Vec<u8>> {
    let len = integer(r)? as usize;
    ensure!(len <= limit, "Повреждённый блок проекта");
    let mut data = vec![0; len];
    r.read_exact(&mut data)?;
    Ok(data)
}
fn put(w: &mut impl Write, b: &[u8]) -> Result<()> {
    w.write_all(&(b.len() as u32).to_le_bytes())?;
    w.write_all(b)?;
    Ok(())
}

pub fn project(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("vellum"))
}
pub fn open(path: &Path) -> Result<Document> {
    if !project(path) {
        let reader = ImageReader::open(path)?.with_guessed_format()?;
        let (w, h) = reader.into_dimensions()?;
        dimensions(w, h)?;
        let img = ImageReader::open(path)?
            .with_guessed_format()?
            .decode()?
            .into_rgba8();
        return Ok(Document::from_image(
            img,
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
        ));
    }
    let mut r = BufReader::new(File::open(path)?);
    let mut signature = [0; 8];
    r.read_exact(&mut signature)?;
    let legacy = &signature == b"VELLUM01";
    ensure!(legacy || &signature == MAGIC, "Неизвестная версия проекта");
    let (w, h) = (integer(&mut r)?, integer(&mut r)?);
    dimensions(w, h)?;
    let count = integer(&mut r)?;
    let active = integer(&mut r)? as usize;
    ensure!(
        count > 0
            && count <= 128
            && active < count as usize
            && u64::from(w) * u64::from(h) * u64::from(count) <= 96 * 1024 * 1024,
        "Недопустимый размер проекта"
    );
    let title = if legacy {
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into()
    } else {
        String::from_utf8(block(&mut r, 65536)?)?
    };
    let mut layers = Vec::new();
    for _ in 0..count {
        let name = String::from_utf8(block(&mut r, 65536)?)?;
        let visible = integer(&mut r)? != 0;
        let (locked, opacity) = if legacy {
            (false, 100)
        } else {
            let mut flags = [0; 2];
            r.read_exact(&mut flags)?;
            ensure!(flags[1] <= 100, "Некорректная непрозрачность");
            (flags[0] != 0, flags[1])
        };
        let data = block(&mut r, (w * h * 5) as usize + 65536)?;
        let mut reader = ImageReader::new(Cursor::new(&data));
        reader.set_format(ImageFormat::Png);
        ensure!(
            reader.into_dimensions()? == (w, h),
            "Размер слоя отличается от холста"
        );
        let img = image::load_from_memory_with_format(&data, ImageFormat::Png)?.into_rgba8();
        layers.push(Layer {
            name,
            visible,
            locked,
            opacity,
            pixels: Arc::new(img),
        });
    }
    Ok(Document {
        w,
        h,
        layers,
        active,
        region: None,
        revision: 0,
        title,
    })
}
pub fn save(path: &Path, d: &Document) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().context("Требуется каталог")?)?;
    {
        let mut w = BufWriter::new(tmp.as_file_mut());
        {
            w.write_all(MAGIC)?;
            for n in [d.w, d.h, d.layers.len() as u32, d.active as u32] {
                w.write_all(&n.to_le_bytes())?;
            }
            put(&mut w, d.title.as_bytes())?;
            for l in &d.layers {
                put(&mut w, l.name.as_bytes())?;
                w.write_all(&(l.visible as u32).to_le_bytes())?;
                w.write_all(&[l.locked as u8, l.opacity])?;
                let mut bytes = Cursor::new(Vec::new());
                l.pixels.write_to(&mut bytes, ImageFormat::Png)?;
                put(&mut w, &bytes.into_inner())?;
            }
        }
        w.flush()?;
    }
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
fn crop(img: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let (mut x, mut y, mut right, mut bottom) = (img.width(), img.height(), 0, 0);
    for (i, j, p) in img.enumerate_pixels() {
        if p[3] != 0 {
            x = x.min(i);
            y = y.min(j);
            right = right.max(i + 1);
            bottom = bottom.max(j + 1);
        }
    }
    (right > x && bottom > y).then(|| (x, y, right - x, bottom - y))
}
pub fn spine(dir: &Path, d: &Document) -> Result<PathBuf> {
    let stage = tempfile::tempdir_in(dir)?;
    let images = stage.path().join("images");
    std::fs::create_dir(&images)?;
    let mut slots = Vec::new();
    let mut attachments = Map::new();
    for (i, l) in d.layers.iter().enumerate().filter(|(_, l)| l.visible) {
        let mut rendered = RgbaImage::new(d.w, d.h);
        l.composite(&mut rendered);
        let Some((x, y, w, h)) = crop(&rendered) else {
            continue;
        };
        let label: String = l
            .name
            .chars()
            .take(50)
            .map(|c| {
                if c.is_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let name = format!("{:02}_{}", i + 1, label);
        image::imageops::crop_imm(&rendered, x, y, w, h)
            .to_image()
            .save(images.join(format!("{name}.png")))?;
        slots.push(json!({"name":name,"bone":"root","attachment":name}));
        attachments.insert(name.clone(),json!({(name):{"x":x as f64+(w as f64-d.w as f64)/2.,"y":(d.h as f64-h as f64)/2.-y as f64,"width":w,"height":h}}));
    }
    ensure!(
        !slots.is_empty(),
        "Для экспорта нужен хотя бы один видимый непустой слой"
    );
    let skeleton = json!({"skeleton":{"images":"./images/","spine":"4.2.00"},"bones":[{"name":"root"}],"slots":slots,"skins":[{"name":"default","attachments":attachments}],"animations":{}});
    std::fs::write(
        stage.path().join("skeleton.json"),
        serde_json::to_vec_pretty(&skeleton)?,
    )?;
    for i in 1.. {
        let path = dir.join(if i == 1 {
            "Vellum-Spine".into()
        } else {
            format!("Vellum-Spine-{i}")
        });
        if !path.exists() {
            std::fs::rename(stage.path(), &path)?;
            return Ok(path);
        }
    }
    unreachable!()
}

pub fn png(path: &Path, d: &Document, size: [u32; 2], background: Option<[u8; 3]>) -> Result<()> {
    dimensions(size[0], size[1])?;
    let mut img = d.flatten();
    if let Some([r, g, b]) = background {
        let mut opaque = RgbaImage::from_pixel(d.w, d.h, image::Rgba([r, g, b, 255]));
        for (dst, src) in opaque.pixels_mut().zip(img.pixels()) {
            crate::paint::over(dst, *src);
        }
        img = opaque;
    }
    if img.dimensions() != (size[0], size[1]) {
        img = image::imageops::resize(&img, size[0], size[1], image::imageops::FilterType::Nearest);
    }
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().context("Требуется каталог")?)?;
    img.write_to(temp.as_file_mut(), ImageFormat::Png)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}
