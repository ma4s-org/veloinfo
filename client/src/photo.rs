//! Logique pure de préparation des photos (orientation EXIF, noms de fichiers).

pub const MAX_SIDE: u32 = 2048;
pub const JPEG_QUALITY: f64 = 0.85;

pub fn is_decodable_type(mime: &str) -> bool {
    matches!(
        mime,
        "image/jpeg" | "image/png" | "image/webp" | "image/bmp" | "image/gif"
    )
}

pub fn is_jpeg_mime_or_name(mime: &str, name: &str) -> bool {
    mime == "image/jpeg"
        || name.to_ascii_lowercase().ends_with(".jpg")
        || name.to_ascii_lowercase().ends_with(".jpeg")
}

pub fn jpeg_output_name(original: &str) -> String {
    let base = original.rsplit('/').next().unwrap_or("photo");
    let stem = base.rsplit_once('.').map(|(s, _)| s).unwrap_or(base);
    let stem = if stem.is_empty() { "photo" } else { stem };
    format!("{stem}.jpg")
}

pub fn scaled_dimensions(width: u32, height: u32, max_side: u32) -> (u32, u32) {
    let max_dim = width.max(height).max(1) as f64;
    let scale = (max_side as f64 / max_dim).min(1.0);
    (
        ((width as f64 * scale).round() as u32).max(1),
        ((height as f64 * scale).round() as u32).max(1),
    )
}

fn be_u16(bytes: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*bytes.get(off)?, *bytes.get(off + 1)?]))
}

fn u16_at(bytes: &[u8], off: usize, le: bool) -> Option<u16> {
    let b = [*bytes.get(off)?, *bytes.get(off + 1)?];
    Some(if le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
}

fn u32_at(bytes: &[u8], off: usize, le: bool) -> Option<u32> {
    let b = [
        *bytes.get(off)?,
        *bytes.get(off + 1)?,
        *bytes.get(off + 2)?,
        *bytes.get(off + 3)?,
    ];
    Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
}

/// Lit l'orientation EXIF dans un TIFF embarqué. Retourne 1 si absente/invalide.
pub fn parse_tiff_orientation(bytes: &[u8], tiff_start: usize) -> u16 {
    if tiff_start + 8 > bytes.len() {
        return 1;
    }
    let Some(byte_order) = u16_at(bytes, tiff_start, false) else {
        return 1;
    };
    let le = byte_order == 0x4949;
    if !le && byte_order != 0x4d4d {
        return 1;
    }
    if u16_at(bytes, tiff_start + 2, le) != Some(42) {
        return 1;
    }
    let Some(offset) = u32_at(bytes, tiff_start + 4, le) else {
        return 1;
    };
    let Some(ifd) = tiff_start.checked_add(offset as usize) else {
        return 1;
    };
    if ifd + 2 > bytes.len() {
        return 1;
    }
    let Some(count) = u16_at(bytes, ifd, le) else {
        return 1;
    };
    for i in 0..count as usize {
        let Some(entry) = ifd.checked_add(2 + i * 12) else {
            break;
        };
        if entry + 12 > bytes.len() {
            break;
        }
        if u16_at(bytes, entry, le) == Some(0x0112) {
            let value = u16_at(bytes, entry + 8, le).unwrap_or(1);
            return if (1..=8).contains(&value) { value } else { 1 };
        }
    }
    1
}

/// Lit l'orientation EXIF d'un JPEG. Retourne 1 si absente ou illisible.
pub fn jpeg_orientation(bytes: &[u8]) -> u16 {
    if bytes.len() < 4 || be_u16(bytes, 0) != Some(0xffd8) {
        return 1;
    }
    let mut offset = 2usize;
    while offset + 4 <= bytes.len() {
        if bytes[offset] != 0xff {
            offset += 1;
            continue;
        }
        offset += 1;
        while offset < bytes.len() && bytes[offset] == 0xff {
            offset += 1;
        }
        if offset >= bytes.len() {
            break;
        }
        let marker = bytes[offset];
        offset += 1;
        if marker == 0xd8 || marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            continue;
        }
        if marker == 0xda || marker == 0xd9 {
            break;
        }
        let Some(length) = be_u16(bytes, offset) else {
            break;
        };
        let segment_start = offset + 2;
        if marker == 0xe1 && length >= 8 && segment_start + 6 <= bytes.len() {
            if &bytes[segment_start..segment_start + 6] == b"Exif\0\0" {
                return parse_tiff_orientation(bytes, segment_start + 6);
            }
        }
        offset = offset.saturating_add(length as usize);
        if offset > bytes.len() {
            break;
        }
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_jpeg_with_tiff(tiff: &[u8]) -> Vec<u8> {
        let mut out = vec![0xff, 0xd8];
        let payload_len = 6 + tiff.len();
        out.extend_from_slice(&[0xff, 0xe1]);
        out.extend_from_slice(&((payload_len + 2) as u16).to_be_bytes());
        out.extend_from_slice(b"Exif\0\0");
        out.extend_from_slice(tiff);
        out.extend_from_slice(&[0xff, 0xd9]);
        out
    }

    fn tiff_with_orientation(le: bool, orientation: u16) -> Vec<u8> {
        let mut out = Vec::new();
        if le {
            out.extend_from_slice(b"II");
            out.extend_from_slice(&42u16.to_le_bytes());
            out.extend_from_slice(&8u32.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&0x0112u16.to_le_bytes());
            out.extend_from_slice(&3u16.to_le_bytes());
            out.extend_from_slice(&1u32.to_le_bytes());
            out.extend_from_slice(&orientation.to_le_bytes());
            out.extend_from_slice(&[0, 0]);
            out.extend_from_slice(&0u32.to_le_bytes());
        } else {
            out.extend_from_slice(b"MM");
            out.extend_from_slice(&42u16.to_be_bytes());
            out.extend_from_slice(&8u32.to_be_bytes());
            out.extend_from_slice(&1u16.to_be_bytes());
            out.extend_from_slice(&0x0112u16.to_be_bytes());
            out.extend_from_slice(&3u16.to_be_bytes());
            out.extend_from_slice(&1u32.to_be_bytes());
            out.extend_from_slice(&orientation.to_be_bytes());
            out.extend_from_slice(&[0, 0]);
            out.extend_from_slice(&0u32.to_be_bytes());
        }
        out
    }

    #[test]
    fn lit_orientation_tiff_petit_et_gros_boutiste() {
        assert_eq!(parse_tiff_orientation(&tiff_with_orientation(true, 6), 0), 6);
        assert_eq!(parse_tiff_orientation(&tiff_with_orientation(false, 3), 0), 3);
        assert_eq!(parse_tiff_orientation(&tiff_with_orientation(true, 42), 0), 1);
        assert_eq!(parse_tiff_orientation(b"bad", 0), 1);
    }

    #[test]
    fn lit_orientation_jpeg_et_ignore_si_absente() {
        let jpeg = make_jpeg_with_tiff(&tiff_with_orientation(true, 8));
        assert_eq!(jpeg_orientation(&jpeg), 8);
        assert_eq!(jpeg_orientation(&[0xff, 0xd8, 0xff, 0xd9]), 1);
        assert_eq!(jpeg_orientation(b"not jpeg"), 1);
    }

    #[test]
    fn compression_nom_et_dimensions() {
        assert!(is_decodable_type("image/jpeg"));
        assert!(!is_decodable_type("image/heic"));
        assert!(is_jpeg_mime_or_name("image/jpeg", "x.bin"));
        assert!(is_jpeg_mime_or_name("", "photo.JPG"));
        assert!(!is_jpeg_mime_or_name("image/png", "photo.png"));
        assert_eq!(jpeg_output_name("vacances.HEIC"), "vacances.jpg");
        assert_eq!(jpeg_output_name("sans_extension"), "sans_extension.jpg");
        assert_eq!(scaled_dimensions(4000, 3000, 2048), (2048, 1536));
        assert_eq!(scaled_dimensions(800, 600, 2048), (800, 600));
        assert_eq!(scaled_dimensions(1, 1, 2048), (1, 1));
    }
    #[test]
    fn jpeg_ignore_les_autres_segments_avant_exif() {
        // APP0 JFIF vide, puis APP1 EXIF orientation 3
        let mut jpeg = vec![0xff, 0xd8];
        jpeg.extend_from_slice(&[0xff, 0xe0, 0x00, 0x10]);
        jpeg.extend_from_slice(&[b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0]);
        let tiff = tiff_with_orientation(true, 3);
        jpeg.extend_from_slice(&[0xff, 0xe1]);
        jpeg.extend_from_slice(&((6 + tiff.len() + 2) as u16).to_be_bytes());
        jpeg.extend_from_slice(b"Exif\0\0");
        jpeg.extend_from_slice(&tiff);
        jpeg.extend_from_slice(&[0xff, 0xda, 0x00, 0x02, 0xff, 0xd9]);
        assert_eq!(jpeg_orientation(&jpeg), 3);
    }

    #[test]
    fn orientation_invalide_ou_tronquee_retombe_sur_1() {
        assert_eq!(parse_tiff_orientation(&tiff_with_orientation(true, 2)[..6], 0), 1);
        assert_eq!(jpeg_orientation(&[0xff, 0xd8, 0xff, 0xe1, 0x00, 0x08, b'E', b'x', b'i', b'f']), 1);
        assert_eq!(jpeg_orientation(&[0xff, 0xd8, 0xff]), 1);
        let mut tiff = tiff_with_orientation(false, 5);
        // corrompre l'offset IFD pour dépasser la fin
        tiff[4..8].copy_from_slice(&0xffff_ffffu32.to_be_bytes());
        assert_eq!(parse_tiff_orientation(&tiff, 0), 1);
    }

    #[test]
    fn dimensions_paysage_portrait_et_limites() {
        assert_eq!(scaled_dimensions(3000, 4000, 2048), (1536, 2048));
        assert_eq!(scaled_dimensions(0, 0, 2048), (1, 1));
        assert_eq!(jpeg_output_name("a/b/photo.jpeg"), "photo.jpg");
        assert_eq!(jpeg_output_name(".hidden"), "photo.jpg");
    }

}
