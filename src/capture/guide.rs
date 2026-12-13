//! In-memory coordinate guide and hotspot details for one vision call.
use super::inventory::{Rect, Size, Targets};
use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{
    ImageEncoder, ImageFormat, ImageReader, Rgb, RgbImage,
    codecs::jpeg::JpegEncoder,
    imageops::{self, FilterType::Lanczos3},
};
use serde_json::{Value, json};
use std::{collections::HashSet, io::Cursor};

pub const REVISION: &str = "native-viewport-3";

pub(super) fn frame_height((width, height): Size, native: Option<Size>) -> Option<u32> {
    let (w, h) = native?;
    let frame = (width as f64 * h as f64 / w as f64).round_ties_even();
    let footer = height as f64 - frame;
    (frame > 0.
        && [0., 120., width as f64 / 12.]
            .into_iter()
            .any(|mark| (footer - mark).abs() <= 3f64.max(width as f64 * 0.005)))
    .then_some((frame as u32).min(height))
}

// Tiny numeric labels avoid requiring a system font or writing temporary files.
fn label(guide: &mut RgbImage, x: u32, y: u32, n: u32) {
    const DIGITS: [[u8; 5]; 10] = [
        [7, 5, 5, 5, 7],
        [2, 6, 2, 2, 7],
        [7, 1, 7, 4, 7],
        [7, 1, 7, 1, 7],
        [5, 5, 7, 1, 1],
        [7, 4, 7, 1, 7],
        [7, 4, 7, 5, 7],
        [7, 1, 1, 1, 1],
        [7, 5, 7, 5, 7],
        [7, 5, 7, 1, 7],
    ];
    for (i, digit) in n.to_string().bytes().enumerate() {
        for (row, bits) in DIGITS[(digit - b'0') as usize].iter().enumerate() {
            for col in 0..3 {
                if bits & (4 >> col) != 0 {
                    for dx in 0..2 {
                        for dy in 0..2 {
                            guide.put_pixel(
                                x + i as u32 * 8 + col * 2 + dx,
                                y + row as u32 * 2 + dy,
                                Rgb([0, 0, 100]),
                            );
                        }
                    }
                }
            }
        }
    }
}

fn grid(img: &RgbImage, frame: u32) -> Result<Vec<u8>> {
    let scale = (1000. / img.width().max(img.height()) as f64).min(1.);
    let w = ((img.width() as f64 * scale).round() as u32).max(1);
    let h = ((img.height() as f64 * scale).round() as u32).max(1);
    let ph = ((h as f64 * frame as f64 / img.height() as f64).round() as u32).clamp(1, h);
    let small = imageops::resize(img, w, h, Lanczos3);
    let mut guide = RgbImage::from_pixel(w + 50, h + 42, Rgb([255; 3]));
    imageops::replace(&mut guide, &small, 27, 27);
    let blend = |px: &mut Rgb<u8>| {
        for (v, c) in px.0.iter_mut().zip([15, 102, 193]) {
            *v = ((*v as u16 * 167 + c * 88) / 255) as u8;
        }
    };
    for pct in (0..=100).step_by(10) {
        let x = 27 + ((w - 1) * pct + 50) / 100;
        let y = 27 + ((ph - 1) * pct + 50) / 100;
        for row in 27..27 + ph {
            blend(guide.get_pixel_mut(x, row));
        }
        for col in 27..27 + w {
            blend(guide.get_pixel_mut(col, y));
        }
        let width = 8 * pct.to_string().len() as u32;
        label(&mut guide, x - width / 2, 7, pct);
        label(&mut guide, 25 - width, y - 5, pct);
    }
    let mut bytes = vec![];
    JpegEncoder::new_with_quality(&mut bytes, 83).write_image(
        guide.as_raw(),
        guide.width(),
        guide.height(),
        image::ExtendedColorType::Rgb8,
    )?;
    Ok(bytes)
}

pub(super) fn crop(img: &RgbImage, h: u32, [x, y, w, height]: Rect) -> Option<RgbImage> {
    let pos = |pct: u32, size: u32| {
        ((pct as f64 * size as f64 / 100_000.).round_ties_even() as u32).min(size)
    };
    let (left, top, right, bottom) = (
        pos(x, img.width()),
        pos(y, h),
        pos(x + w, img.width()),
        pos(y + height, h),
    );
    if left >= right || top >= bottom {
        return None;
    }
    let pad = (bottom - top).clamp(18, 60);
    let (a, b) = (left.saturating_sub(pad), top.saturating_sub(pad));
    let mut detail = imageops::crop_imm(
        img,
        a,
        b,
        (right + pad).min(img.width()) - a,
        (bottom + pad).min(h) - b,
    )
    .to_image();
    for (dx, dy, pixel) in detail.enumerate_pixels_mut() {
        let (u, v) = (a + dx, b + dy);
        if (left..right).contains(&u)
            && (top..bottom).contains(&v)
            && (u - left < 2 || v - top < 2 || right - u <= 2 || bottom - v <= 2)
        {
            *pixel = Rgb([255, 0, 180]);
        }
    }
    let size = |n: u32| {
        (n as f64 * (960. / detail.width().max(detail.height()) as f64).min(2.))
            .round()
            .max(1.) as u32
    };
    Some(imageops::resize(
        &detail,
        size(detail.width()),
        size(detail.height()),
        Lanczos3,
    ))
}

fn image_part(bytes: &[u8], mime: &str) -> Value {
    json!({"type":"image_url","image_url":{"url":format!("data:{mime};base64,{}",STANDARD.encode(bytes))}})
}

pub struct Guide {
    pub parts: Vec<Value>,
    pub has_frame: bool,
    pub details: HashSet<String>,
}
impl Guide {
    pub fn new(bytes: &[u8], mime: &str, targets: &Targets, native: Option<Size>) -> Result<Self> {
        let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
        let (w, h) = reader.into_dimensions()?;
        ensure!(
            w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 40_000_000,
            "Invalid or oversized image"
        );
        let keys = serde_json::to_string(&targets.keys().collect::<Vec<_>>())?;
        let mut parts = vec![
            json!({"type":"text","text":format!("{}\nTarget keys: {keys}",super::vision::PROMPT.trim())}),
            image_part(bytes, mime),
        ];
        let mut details = HashSet::new();
        let frame = frame_height((w, h), native);
        if let Some(f) = frame {
            let img = image::load_from_memory(bytes)?.into_rgb8();
            parts.push(json!({"type":"text","text":"Coordinate guide. The blue grid marks 10% intervals of the product viewport from its top left."}));
            parts.push(image_part(&grid(&img, f)?, "image/jpeg"));
            for (key, rect) in targets {
                if let Some(detail) = crop(&img, f, *rect) {
                    let mut buf = Cursor::new(vec![]);
                    detail.write_to(&mut buf, ImageFormat::Png)?;
                    parts.push(json!({"type":"text","text":format!("Detail for {key}. Read the control inside the pink outline.")}));
                    parts.push(image_part(buf.get_ref(), "image/png"));
                    details.insert(key.clone());
                }
            }
        }
        Ok(Self {
            parts,
            has_frame: frame.is_some(),
            details,
        })
    }
}
