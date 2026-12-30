//! Traitement unifié des photos des signalements et de leurs réponses.
//!
//! Toutes les images sont ré-encodées en JPEG : cela supprime les métadonnées
//! (dont la position GPS de l'EXIF) et garantit des fichiers de taille
//! raisonnable. Trois variantes sont produites :
//! - l'image pleine taille (2048 px maximum) ;
//! - la vignette du panneau (400 px maximum) ;
//! - la vignette carrée encadrée affichée sur la carte (PNG 144 × 144 px).
use anyhow::{anyhow, Context, Result};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat, RgbImage, Rgba, RgbaImage};
use kamadak_exif::{In, Reader, Tag};
use lazy_static::lazy_static;
use libheif_rs::{ColorSpace, HeifContext, LibHeif, RgbChroma};
use std::io::Cursor;
use std::path::PathBuf;
use uuid::Uuid;

pub const MAX_UPLOAD_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_PHOTOS_PER_TARGET: usize = 8;
pub const MAX_FULL_SIDE: u32 = 2048;
pub const MAX_THUMB_SIDE: u32 = 400;
/// Taille de la photo carrée à l'intérieur du cadre de la vignette carte.
pub const MAP_THUMB_SIZE: u32 = 120;
/// Taille totale de la vignette carte encadrée (photo + marge blanche + contour).
pub const MAP_ICON_SIZE: u32 = 144;

const FULL_QUALITY: u8 = 85;
const THUMB_QUALITY: u8 = 80;

lazy_static! {
    static ref IMAGE_DIR: String = std::env::var("IMAGE_DIR").unwrap_or_else(|_| "/images".to_string());
}

/// Répertoire de stockage des images.
pub fn image_dir() -> &'static str {
    IMAGE_DIR.as_str()
}

/// Chemin local d'un fichier image stocké dans `IMAGE_DIR`.
pub fn image_path(filename: &str) -> PathBuf {
    PathBuf::from(image_dir()).join(filename)
}

/// URL publique d'une image à partir de son nom de fichier.
///
/// Les anciennes lignes de la base peuvent encore contenir un chemin absolu
/// (`/images/123.jpeg`) ou préfixé : on ne conserve que le nom de fichier.
pub fn photo_url(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value == "null" {
        return None;
    }
    if value.starts_with("http://") || value.starts_with("https://") {
        return Some(value.to_string());
    }
    let basename = value.rsplit('/').next().unwrap_or(value);
    if basename.is_empty() {
        return None;
    }
    Some(format!("/images/{}", basename))
}

/// Génère les trois variantes d'une photo ou seulement la vignette carte.
pub struct ProcessedImage {
    pub full: Vec<u8>,
    pub thumb: Vec<u8>,
    pub map: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

pub struct PhotoFilenames {
    pub filename: String,
    pub thumb_filename: String,
    pub map_filename: String,
}

/// Noms de fichiers uniques pour une photo de signalement ou de commentaire.
pub fn photo_filenames(report_id: i32, comment_id: Option<i32>) -> PhotoFilenames {
    let uuid = Uuid::new_v4();
    let prefix = match comment_id {
        Some(comment_id) => format!("c{}_{}", comment_id, uuid),
        None => format!("r{}_{}", report_id, uuid),
    };
    PhotoFilenames {
        filename: format!("{}.jpg", prefix),
        thumb_filename: format!("{}_thumb.jpg", prefix),
        map_filename: format!("{}_map.png", prefix),
    }
}

fn decode_heif(bytes: &[u8]) -> Result<DynamicImage> {
    let lib_heif = LibHeif::new();
    let context = HeifContext::read_from_bytes(bytes)?;
    let handle = context.primary_image_handle()?;
    let decoded_image = lib_heif.decode(&handle, ColorSpace::Rgb(RgbChroma::Rgb), None)?;
    let rgb_data = decoded_image
        .planes()
        .interleaved
        .ok_or_else(|| anyhow!("données d'image HEIC indisponibles"))?
        .data;
    let width = decoded_image.width();
    let height = decoded_image.height();
    let image = RgbImage::from_raw(width, height, rgb_data.into())
        .ok_or_else(|| anyhow!("image HEIC invalide"))?;
    Ok(DynamicImage::ImageRgb8(image))
}

fn apply_orientation(image: DynamicImage, orientation: u32) -> DynamicImage {
    match orientation {
        2 => image.fliph(),
        3 => image.rotate180(),
        4 => image.flipv(),
        5 => image.rotate90().fliph(),
        6 => image.rotate90(),
        7 => image.rotate270().fliph(),
        8 => image.rotate270(),
        _ => image,
    }
}

/// Décode une image (JPEG, PNG, WebP, HEIC) et applique l'orientation EXIF.
pub fn decode_image(bytes: &[u8]) -> Result<DynamicImage> {
    let exif_reader = Reader::new();
    let exif = exif_reader.read_from_container(&mut Cursor::new(bytes)).ok();

    let image = match image::load_from_memory(bytes) {
        Ok(image) => image,
        Err(primary_error) => match decode_heif(bytes) {
            Ok(image) => image,
            Err(_) => return Err(anyhow!("format d'image non reconnu: {}", primary_error)),
        },
    };

    let orientation = exif
        .as_ref()
        .and_then(|data| data.get_field(Tag::Orientation, In::PRIMARY))
        .and_then(|field| field.value.get_uint(0));

    Ok(match orientation {
        Some(value) => apply_orientation(image, value),
        None => image,
    })
}

fn to_rgb_image(image: &DynamicImage) -> RgbImage {
    if image.color().has_alpha() {
        let rgba = image.to_rgba8();
        let mut rgb = RgbImage::new(rgba.width(), rgba.height());
        for (x, y, pixel) in rgba.enumerate_pixels() {
            let alpha = pixel[3] as u32;
            let blend = |channel: u8| -> u8 {
                ((channel as u32 * alpha + 255 * (255 - alpha)) / 255) as u8
            };
            rgb.put_pixel(
                x,
                y,
                image::Rgb([blend(pixel[0]), blend(pixel[1]), blend(pixel[2])]),
            );
        }
        rgb
    } else {
        image.to_rgb8()
    }
}

fn encode_jpeg(image: &DynamicImage, quality: u8) -> Result<Vec<u8>> {
    let rgb = to_rgb_image(image);
    let mut output = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut output, quality);
    encoder
        .encode_image(&rgb)
        .context("encodage JPEG de la photo")?;
    Ok(output)
}

/// Couverture anti-aliasée d'un rectangle aux coins arrondis.
fn rounded_rect_alpha(px: f32, py: f32, left: f32, top: f32, width: f32, height: f32, radius: f32) -> f32 {
    let cx = left + width / 2.0;
    let cy = top + height / 2.0;
    let qx = (px - cx).abs() - (width / 2.0 - radius);
    let qy = (py - cy).abs() - (height / 2.0 - radius);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let distance = outside + qx.max(qy).min(0.0) - radius;
    (0.5 - distance).clamp(0.0, 1.0)
}

/// Compose une source RGBA (prémultipliée) au-dessus d'une autre.
fn blend_over(dst: &mut [f32; 4], rgb: [f32; 3], alpha: f32) {
    let src_a = alpha.clamp(0.0, 1.0);
    if src_a <= 0.0 {
        return;
    }
    let dst_a = dst[3];
    let out_a = src_a + dst_a * (1.0 - src_a);
    if out_a <= 0.0 {
        return;
    }
    for channel in 0..3 {
        dst[channel] = rgb[channel] * src_a + dst[channel] * (1.0 - src_a);
    }
    dst[3] = out_a;
}

/// Dessine la vignette carte : photo carrée avec cadre blanc, contour discret
/// et coins arrondis transparents (PNG).
fn render_map_icon(photo: &DynamicImage) -> Result<Vec<u8>> {
    let size = MAP_ICON_SIZE;
    let photo_size = MAP_THUMB_SIZE;
    let photo_left = (size - photo_size) as f32 / 2.0;
    let photo_top = (size - photo_size) as f32 / 2.0;
    let square = photo.resize_to_fill(
        photo_size,
        photo_size,
        image::imageops::FilterType::Lanczos3,
    );
    let square_rgb = to_rgb_image(&square);

    let mut canvas = RgbaImage::new(size, size);
    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let mut acc = [0.0f32; 4];

            // Ombre douce décalée vers le bas.
            let shadow = rounded_rect_alpha(px, py, 6.0, 8.0, 132.0, 132.0, 16.0);
            blend_over(&mut acc, [0.0, 0.0, 0.0], shadow * 0.16);
            let shadow2 = rounded_rect_alpha(px, py, 5.0, 6.0, 134.0, 134.0, 16.0);
            blend_over(&mut acc, [0.0, 0.0, 0.0], shadow2 * 0.10);

            // Contour sombre puis cadre blanc.
            let outline = rounded_rect_alpha(px, py, 4.0, 4.0, 136.0, 136.0, 16.0);
            blend_over(&mut acc, [0.06, 0.09, 0.16], outline * 0.45);
            let card = rounded_rect_alpha(px, py, 5.0, 5.0, 134.0, 134.0, 15.0);
            blend_over(&mut acc, [1.0, 1.0, 1.0], card);

            // Photo intérieure, coins arrondis.
            if x >= photo_left as u32 && y >= photo_top as u32 {
                let ix = x as i64 - photo_left as i64;
                let iy = y as i64 - photo_top as i64;
                if ix >= 0 && iy >= 0 && (ix as u32) < photo_size && (iy as u32) < photo_size {
                    let mask = rounded_rect_alpha(
                        px,
                        py,
                        photo_left,
                        photo_top,
                        photo_size as f32,
                        photo_size as f32,
                        10.0,
                    );
                    let pixel = square_rgb.get_pixel(ix as u32, iy as u32);
                    let rgb = [
                        pixel[0] as f32 / 255.0,
                        pixel[1] as f32 / 255.0,
                        pixel[2] as f32 / 255.0,
                    ];
                    blend_over(&mut acc, rgb, mask);
                }
            }

            if acc[3] > 0.0 {
                let out = [
                    ((acc[0] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8,
                    ((acc[1] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8,
                    ((acc[2] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8,
                    (acc[3].clamp(0.0, 1.0) * 255.0).round() as u8,
                ];
                canvas.put_pixel(x, y, Rgba(out));
            }
        }
    }

    let mut output = Vec::new();
    DynamicImage::ImageRgba8(canvas)
        .write_to(&mut Cursor::new(&mut output), ImageFormat::Png)
        .context("encodage PNG de la vignette carte")?;
    Ok(output)
}

fn resize_to_fit(image: DynamicImage, max_side: u32) -> DynamicImage {
    if image.width() > max_side || image.height() > max_side {
        image.resize(max_side, max_side, image::imageops::FilterType::Lanczos3)
    } else {
        image
    }
}

/// Prépare une photo téléversée pour le stockage.
pub fn process_image(bytes: &[u8]) -> Result<ProcessedImage> {
    if bytes.is_empty() {
        return Err(anyhow!("photo vide"));
    }
    if bytes.len() > MAX_UPLOAD_BYTES {
        return Err(anyhow!("photo trop volumineuse"));
    }

    let original = decode_image(bytes)?;
    let width = original.width();
    let height = original.height();

    let full = resize_to_fit(original, MAX_FULL_SIDE);
    let thumb = resize_to_fit(full.clone(), MAX_THUMB_SIDE);
    let map = render_map_icon(&thumb)?;

    Ok(ProcessedImage {
        full: encode_jpeg(&full, FULL_QUALITY)?,
        thumb: encode_jpeg(&thumb, THUMB_QUALITY)?,
        map,
        width,
        height,
    })
}

/// Génère uniquement la vignette encadrée de la carte (utilisé pour les photos
/// existantes migrées qui n'ont pas encore cette variante).
pub fn make_map_thumbnail(bytes: &[u8]) -> Result<Vec<u8>> {
    let image = decode_image(bytes)?;
    render_map_icon(&image)
}

const DIGIT_FONT: [[[u8; 5]; 7]; 10] = [
    [
        [0, 1, 1, 1, 0],
        [1, 0, 0, 0, 1],
        [1, 0, 0, 1, 1],
        [1, 0, 1, 0, 1],
        [1, 1, 0, 0, 1],
        [1, 0, 0, 0, 1],
        [0, 1, 1, 1, 0],
    ],
    [
        [0, 0, 1, 0, 0],
        [0, 1, 1, 0, 0],
        [0, 0, 1, 0, 0],
        [0, 0, 1, 0, 0],
        [0, 0, 1, 0, 0],
        [0, 0, 1, 0, 0],
        [0, 1, 1, 1, 0],
    ],
    [
        [0, 1, 1, 1, 0],
        [1, 0, 0, 0, 1],
        [0, 0, 0, 0, 1],
        [0, 0, 0, 1, 0],
        [0, 0, 1, 0, 0],
        [0, 1, 0, 0, 0],
        [1, 1, 1, 1, 1],
    ],
    [
        [1, 1, 1, 1, 0],
        [0, 0, 0, 0, 1],
        [0, 0, 0, 0, 1],
        [0, 1, 1, 1, 0],
        [0, 0, 0, 0, 1],
        [0, 0, 0, 0, 1],
        [1, 1, 1, 1, 0],
    ],
    [
        [0, 0, 0, 1, 0],
        [0, 0, 1, 1, 0],
        [0, 1, 0, 1, 0],
        [1, 0, 0, 1, 0],
        [1, 1, 1, 1, 1],
        [0, 0, 0, 1, 0],
        [0, 0, 0, 1, 0],
    ],
    [
        [1, 1, 1, 1, 1],
        [1, 0, 0, 0, 0],
        [1, 1, 1, 1, 0],
        [0, 0, 0, 0, 1],
        [0, 0, 0, 0, 1],
        [1, 0, 0, 0, 1],
        [0, 1, 1, 1, 0],
    ],
    [
        [0, 0, 1, 1, 0],
        [0, 1, 0, 0, 0],
        [1, 0, 0, 0, 0],
        [1, 1, 1, 1, 0],
        [1, 0, 0, 0, 1],
        [1, 0, 0, 0, 1],
        [0, 1, 1, 1, 0],
    ],
    [
        [1, 1, 1, 1, 1],
        [0, 0, 0, 0, 1],
        [0, 0, 0, 1, 0],
        [0, 0, 1, 0, 0],
        [0, 1, 0, 0, 0],
        [0, 1, 0, 0, 0],
        [0, 1, 0, 0, 0],
    ],
    [
        [0, 1, 1, 1, 0],
        [1, 0, 0, 0, 1],
        [1, 0, 0, 0, 1],
        [0, 1, 1, 1, 0],
        [1, 0, 0, 0, 1],
        [1, 0, 0, 0, 1],
        [0, 1, 1, 1, 0],
    ],
    [
        [0, 1, 1, 1, 0],
        [1, 0, 0, 0, 1],
        [1, 0, 0, 0, 1],
        [0, 1, 1, 1, 1],
        [0, 0, 0, 0, 1],
        [0, 0, 0, 1, 0],
        [0, 1, 1, 0, 0],
    ],
];

fn blend_pixel(src: &mut [f32; 4], pixel: &Rgba<u8>) {
    if pixel[3] == 0 {
        return;
    }
    let rgb = [
        pixel[0] as f32 / 255.0,
        pixel[1] as f32 / 255.0,
        pixel[2] as f32 / 255.0,
    ];
    blend_over(src, rgb, pixel[3] as f32 / 255.0);
}

/// Compose la vignette carte d'un signalement qui possède plusieurs photos :
/// cartes empilées derrière la photo principale et pastille avec le nombre.
pub fn compose_stacked_map_icon(base_icon_png: &[u8], count: u32) -> Result<Vec<u8>> {
    let base = image::load_from_memory(base_icon_png)
        .context("lecture de la vignette carte existante")?
        .to_rgba8();
    let size = MAP_ICON_SIZE;
    let top_size = 124u32;
    let top = image::imageops::resize(&base, top_size, top_size, image::imageops::FilterType::Lanczos3);

    let badge_center = 124.0f32;
    let label = if count > 99 { "99".to_string() } else { count.to_string() };
    let digit_scale = if label.len() > 1 { 2u32 } else { 3u32 };
    let digit_gap = 2u32 * digit_scale;
    let text_width = (label.len() as u32) * 5 * digit_scale
        + (label.len().saturating_sub(1) as u32) * digit_gap;
    let text_height = 7 * digit_scale;
    let text_left = badge_center - text_width as f32 / 2.0;
    let text_top = badge_center - text_height as f32 / 2.0;

    let mut canvas = RgbaImage::new(size, size);
    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let mut acc = [0.0f32; 4];

            // Cartes empilées derrière la photo principale.
            if count >= 3 {
                let shadow = rounded_rect_alpha(px, py, 18.0, 20.0, 118.0, 118.0, 16.0);
                blend_over(&mut acc, [0.0, 0.0, 0.0], shadow * 0.14);
                let outline = rounded_rect_alpha(px, py, 18.0, 18.0, 118.0, 118.0, 16.0);
                blend_over(&mut acc, [0.06, 0.09, 0.16], outline * 0.35);
                let card = rounded_rect_alpha(px, py, 19.0, 19.0, 116.0, 116.0, 15.0);
                blend_over(&mut acc, [1.0, 1.0, 1.0], card);
            }
            if count >= 2 {
                let shadow = rounded_rect_alpha(px, py, 12.0, 14.0, 118.0, 118.0, 16.0);
                blend_over(&mut acc, [0.0, 0.0, 0.0], shadow * 0.16);
                let outline = rounded_rect_alpha(px, py, 12.0, 12.0, 118.0, 118.0, 16.0);
                blend_over(&mut acc, [0.06, 0.09, 0.16], outline * 0.40);
                let card = rounded_rect_alpha(px, py, 13.0, 13.0, 116.0, 116.0, 15.0);
                blend_over(&mut acc, [1.0, 1.0, 1.0], card);
            }

            // Photo principale (vignette déjà encadrée, légèrement réduite).
            if x >= 2 && y >= 2 && x < 2 + top_size && y < 2 + top_size {
                let pixel = top.get_pixel(x - 2, y - 2);
                blend_pixel(&mut acc, pixel);
            }

            // Pastille du nombre de photos.
            if count >= 2 {
                let dx = px - badge_center;
                let dy = py - badge_center;
                let dist = (dx * dx + dy * dy).sqrt();
                let ring = (18.0 - dist).clamp(0.0, 1.0);
                blend_over(&mut acc, [1.0, 1.0, 1.0], ring);
                let fill = (15.5 - dist).clamp(0.0, 1.0);
                blend_over(&mut acc, [185.0 / 255.0, 28.0 / 255.0, 28.0 / 255.0], fill);
            }

            if acc[3] > 0.0 {
                let out = [
                    ((acc[0] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8,
                    ((acc[1] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8,
                    ((acc[2] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8,
                    (acc[3].clamp(0.0, 1.0) * 255.0).round() as u8,
                ];
                canvas.put_pixel(x, y, Rgba(out));
            }
        }
    }

    // Chiffres de la pastille (police bitmap 5×7).
    for (index, character) in label.chars().enumerate() {
        let Some(digit) = character.to_digit(10) else { continue; };
        let glyph = &DIGIT_FONT[digit as usize];
        // Position horizontale : chaque caractère avance de 5 + gap cases.
        let advance = (5 + 2) * digit_scale;
        let glyph_left = (text_left.round() as i32) + index as i32 * advance as i32;
        let glyph_top = text_top.round() as i32;
        for (row, bits) in glyph.iter().enumerate() {
            for (col, bit) in bits.iter().enumerate() {
                if *bit == 0 {
                    continue;
                }
                for sy in 0..digit_scale {
                    for sx in 0..digit_scale {
                        let gx = glyph_left + (col as u32 * digit_scale + sx) as i32;
                        let gy = glyph_top + (row as u32 * digit_scale + sy) as i32;
                        if gx >= 0 && gy >= 0 && (gx as u32) < size && (gy as u32) < size {
                            let existing = *canvas.get_pixel(gx as u32, gy as u32);
                            let mut acc = [
                                existing[0] as f32 / 255.0 * existing[3] as f32 / 255.0,
                                existing[1] as f32 / 255.0 * existing[3] as f32 / 255.0,
                                existing[2] as f32 / 255.0 * existing[3] as f32 / 255.0,
                                existing[3] as f32 / 255.0,
                            ];
                            blend_over(&mut acc, [1.0, 1.0, 1.0], 1.0);
                            let out = [
                                ((acc[0] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8,
                                ((acc[1] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8,
                                ((acc[2] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8,
                                255,
                            ];
                            canvas.put_pixel(gx as u32, gy as u32, Rgba(out));
                        }
                    }
                }
            }
        }
    }

    let mut output = Vec::new();
    DynamicImage::ImageRgba8(canvas)
        .write_to(&mut Cursor::new(&mut output), ImageFormat::Png)
        .context("encodage PNG de la pile de photos")?;
    Ok(output)
}

/// Échantillonne une vignette carte avec interpolation bilinéaire.
/// Retourne une couleur RGBA prémultipliée.
fn sample_card_bilinear(card: &RgbaImage, sx: f32, sy: f32) -> [f32; 4] {
    let x0 = sx.floor() as i32;
    let y0 = sy.floor() as i32;
    let fx = sx - x0 as f32;
    let fy = sy - y0 as f32;
    let mut acc = [0.0f32; 4];
    let samples = [
        (0, 0, (1.0 - fx) * (1.0 - fy)),
        (1, 0, fx * (1.0 - fy)),
        (0, 1, (1.0 - fx) * fy),
        (1, 1, fx * fy),
    ];
    for (ox, oy, weight) in samples {
        if weight <= 0.0 {
            continue;
        }
        let px = x0 + ox;
        let py = y0 + oy;
        if px < 0 || py < 0 || px >= card.width() as i32 || py >= card.height() as i32 {
            continue;
        }
        let pixel = card.get_pixel(px as u32, py as u32);
        let alpha = pixel[3] as f32 / 255.0;
        acc[0] += (pixel[0] as f32 / 255.0) * alpha * weight;
        acc[1] += (pixel[1] as f32 / 255.0) * alpha * weight;
        acc[2] += (pixel[2] as f32 / 255.0) * alpha * weight;
        acc[3] += alpha * weight;
    }
    acc
}

/// Compose l'éventail des vignettes carte d'un signalement ayant plusieurs
/// photos : chaque photo est pivotée autour du point d'ancrage et répartie
/// sur un arc pour que toutes restent visibles.
pub fn compose_fan_map_icon(cards: &[Vec<u8>]) -> Result<Vec<u8>> {
    if cards.is_empty() {
        return Err(anyhow!("aucune vignette carte pour l'éventail"));
    }
    let decoded: Vec<RgbaImage> = cards
        .iter()
        .map(|bytes| {
            Ok(image::load_from_memory(bytes)
                .context("lecture d'une vignette carte de l'éventail")?
                .to_rgba8())
        })
        .collect::<Result<Vec<_>>>()?;

    let count = decoded.len();
    let card_size = MAP_ICON_SIZE as f32;
    let step_deg = 20.0f32;
    let radius_cards = 2.4f32;
    let center_index = (count as f32 - 1.0) / 2.0;

    let mut placements = Vec::with_capacity(count);
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for (index, card) in decoded.iter().enumerate() {
        let angle_deg = (index as f32 - center_index) * step_deg;
        let angle = angle_deg.to_radians();
        let center_x = radius_cards * angle.sin() * card_size;
        // Léger arc vers le bas : la photo du centre est la plus haute.
        let center_y = radius_cards * (1.0 - angle.cos()) * card_size;
        let cos = angle.cos().abs();
        let sin = angle.sin().abs();
        let half_w = card.width() as f32 / 2.0;
        let half_h = card.height() as f32 / 2.0;
        let extent_x = half_w * cos + half_h * sin;
        let extent_y = half_w * sin + half_h * cos;
        min_x = min_x.min(center_x - extent_x);
        max_x = max_x.max(center_x + extent_x);
        min_y = min_y.min(center_y - extent_y);
        max_y = max_y.max(center_y + extent_y);
        placements.push((center_x, center_y, angle));
    }

    let padding = 2.0f32;
    let width = ((max_x - min_x) + padding * 2.0).ceil().max(1.0) as u32;
    let height = ((max_y - min_y) + padding * 2.0).ceil().max(1.0) as u32;
    let shift_x = width as f32 / 2.0 - (min_x + max_x) / 2.0;
    let shift_y = height as f32 / 2.0 - (min_y + max_y) / 2.0;

    let mut canvas = vec![[0.0f32; 4]; (width * height) as usize];
    // Dessine les cartes extérieures d'abord, la carte centrale au-dessus.
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|&a, &b| {
        let da = (a as f32 - center_index).abs();
        let db = (b as f32 - center_index).abs();
        db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
    });

    for &index in &order {
        let (center_x, center_y, angle) = placements[index];
        let center_x = center_x + shift_x;
        let center_y = center_y + shift_y;
        let card = &decoded[index];
        let cos = angle.cos();
        let sin = angle.sin();
        let half_w = card.width() as f32 / 2.0;
        let half_h = card.height() as f32 / 2.0;
        let extent_x = half_w * cos.abs() + half_h * sin.abs();
        let extent_y = half_w * sin.abs() + half_h * cos.abs();
        let x_start = (center_x - extent_x - 1.0).floor().max(0.0) as i32;
        let x_end = (center_x + extent_x + 1.0).ceil().min(width as f32) as i32;
        let y_start = (center_y - extent_y - 1.0).floor().max(0.0) as i32;
        let y_end = (center_y + extent_y + 1.0).ceil().min(height as f32) as i32;

        for y in y_start..y_end {
            for x in x_start..x_end {
                let dx = x as f32 + 0.5 - center_x;
                let dy = y as f32 + 0.5 - center_y;
                // Rotation inverse pour retrouver le pixel source.
                let sx = cos * dx + sin * dy + half_w - 0.5;
                let sy = -sin * dx + cos * dy + half_h - 0.5;
                let sample = sample_card_bilinear(card, sx, sy);
                if sample[3] <= 0.0 {
                    continue;
                }
                let dst = &mut canvas[(y as u32 * width + x as u32) as usize];
                let keep = 1.0 - sample[3];
                dst[0] = sample[0] + dst[0] * keep;
                dst[1] = sample[1] + dst[1] * keep;
                dst[2] = sample[2] + dst[2] * keep;
                dst[3] = sample[3] + dst[3] * keep;
            }
        }
    }

    let mut output_image = RgbaImage::new(width, height);
    for (index, acc) in canvas.iter().enumerate() {
        if acc[3] <= 0.0 {
            continue;
        }
        let out = [
            ((acc[0] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8,
            ((acc[1] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8,
            ((acc[2] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8,
            (acc[3].clamp(0.0, 1.0) * 255.0).round() as u8,
        ];
        let x = (index as u32 % width) as u32;
        let y = (index as u32 / width) as u32;
        output_image.put_pixel(x, y, Rgba(out));
    }

    // Limite l'encombrement de l'éventail lorsqu'il y a beaucoup de photos.
    if count > 4 {
        let scale = (4.0 / count as f32).sqrt();
        let new_width = ((width as f32 * scale).round() as u32).max(1);
        let new_height = ((height as f32 * scale).round() as u32).max(1);
        output_image = image::imageops::resize(
            &output_image,
            new_width,
            new_height,
            image::imageops::FilterType::Lanczos3,
        );
    }

    let mut output = Vec::new();
    DynamicImage::ImageRgba8(output_image)
        .write_to(&mut Cursor::new(&mut output), ImageFormat::Png)
        .context("encodage PNG de l'éventail de photos")?;
    Ok(output)
}

/// Décode et prépare les photos hors du thread asynchrone.
pub async fn process_image_async(bytes: Vec<u8>) -> Result<ProcessedImage> {
    tokio::task::spawn_blocking(move || process_image(&bytes))
        .await
        .context("traitement de l'image interrompu")?
}

/// Génère la vignette carte hors du thread asynchrone.
pub async fn make_map_thumbnail_async(bytes: Vec<u8>) -> Result<Vec<u8>> {
    tokio::task::spawn_blocking(move || make_map_thumbnail(&bytes))
        .await
        .context("génération de la vignette carte interrompue")?
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};

    fn jpeg_fixture(width: u32, height: u32) -> Vec<u8> {
        let image: RgbImage = ImageBuffer::from_fn(width, height, |x, y| {
            Rgb([(x % 256) as u8, (y % 256) as u8, 128])
        });
        encode_jpeg(&DynamicImage::ImageRgb8(image), 90).unwrap()
    }

    fn jpeg_dimensions(bytes: &[u8]) -> (u32, u32) {
        let image = image::load_from_memory(bytes).unwrap();
        (image.width(), image.height())
    }

    #[test]
    fn produit_les_trois_variantes_aux_bonnes_tailles() {
        let source = jpeg_fixture(3000, 1500);
        let processed = process_image(&source).unwrap();

        assert_eq!((processed.width, processed.height), (3000, 1500));
        assert_eq!(jpeg_dimensions(&processed.full), (2048, 1024));
        assert_eq!(jpeg_dimensions(&processed.thumb), (400, 200));
        let map = image::load_from_memory(&processed.map).unwrap();
        assert_eq!((map.width(), map.height()), (MAP_ICON_SIZE, MAP_ICON_SIZE));
        assert_eq!(map.color(), image::ColorType::Rgba8);
        assert!(!processed.full.is_empty());
    }

    #[test]
    fn ne_ragrandit_pas_une_petite_image() {
        let source = jpeg_fixture(100, 80);
        let processed = process_image(&source).unwrap();
        assert_eq!(jpeg_dimensions(&processed.full), (100, 80));
        let map = image::load_from_memory(&processed.map).unwrap();
        assert_eq!((map.width(), map.height()), (MAP_ICON_SIZE, MAP_ICON_SIZE));
    }

    #[test]
    fn rejette_un_contenu_invalide() {
        assert!(process_image(b"").is_err());
        assert!(process_image(b"pas une image").is_err());
    }

    #[test]
    fn la_vignette_carte_est_un_carre_centre() {
        let source = jpeg_fixture(400, 200);
        let map = make_map_thumbnail(&source).unwrap();
        let icon = image::load_from_memory(&map).unwrap().to_rgba8();
        assert_eq!((icon.width(), icon.height()), (MAP_ICON_SIZE, MAP_ICON_SIZE));
        // Coins transparents, centre opaque (photo).
        assert_eq!(icon.get_pixel(0, 0)[3], 0);
        assert_eq!(icon.get_pixel(MAP_ICON_SIZE / 2, MAP_ICON_SIZE / 2)[3], 255);
    }

    #[test]
    fn compose_une_pile_de_photos_avec_pastille() {
        let source = jpeg_fixture(400, 400);
        let processed = process_image(&source).unwrap();
        let stacked = compose_stacked_map_icon(&processed.map, 3).unwrap();
        let icon = image::load_from_memory(&stacked).unwrap().to_rgba8();
        assert_eq!((icon.width(), icon.height()), (MAP_ICON_SIZE, MAP_ICON_SIZE));
        assert_eq!(icon.get_pixel(0, 0)[3], 0);
        // La pastille rouge est présente en bas à droite.
        let has_badge = icon.enumerate_pixels().any(|(x, y, p)| {
            x > 100 && y > 100 && p[0] > 150 && p[1] < 80 && p[2] < 80
        });
        assert!(has_badge);
    }

    #[test]
    fn deploie_plusieurs_photos_en_eventail() {
        let source = jpeg_fixture(400, 400);
        let processed = process_image(&source).unwrap();
        let fan = compose_fan_map_icon(&[processed.map.clone(), processed.map.clone()]).unwrap();
        let image = image::load_from_memory(&fan).unwrap().to_rgba8();
        assert!(image.width() > image.height());
        assert!(image.width() > MAP_ICON_SIZE);
        // Le fond reste transparent.
        assert_eq!(image.get_pixel(0, 0)[3], 0);
        // Au moins deux centres de cartes opaques distincts.
        let opaque_pixels = image.enumerate_pixels().filter(|(_, _, p)| p[3] == 255).count();
        assert!(opaque_pixels > (MAP_ICON_SIZE * MAP_ICON_SIZE) as usize);
    }

    #[test]
    fn normalise_les_urls_de_photos() {
        assert_eq!(photo_url("/images/123.jpeg").as_deref(), Some("/images/123.jpeg"));
        assert_eq!(photo_url("123.jpeg").as_deref(), Some("/images/123.jpeg"));
        assert_eq!(photo_url("null"), None);
        assert_eq!(photo_url("  "), None);
    }
}
