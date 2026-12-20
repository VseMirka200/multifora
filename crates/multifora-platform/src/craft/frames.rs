//! Чтение кадров и страниц из заголовков без декодирования пикселей.
//! Ошибки повреждённых или неизвестных контейнеров сообщает сам CLI.
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

pub(super) fn multiple_frames(path: &Path) -> io::Result<bool> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut signature = [0; 12];
    if file.read_exact(&mut signature).is_err() {
        return Ok(false);
    }
    if signature[..8] == *b"\x89PNG\r\n\x1a\n" {
        file.seek(SeekFrom::Start(8))?;
        while file.stream_position()? <= len.saturating_sub(12) {
            let mut chunk = [0; 8];
            file.read_exact(&mut chunk)?;
            let n = u64::from(u32::from_be_bytes(chunk[..4].try_into().unwrap()));
            let end = file.stream_position()?.saturating_add(n).saturating_add(4);
            if end > len {
                return Ok(false);
            }
            match &chunk[4..] {
                b"acTL" if n == 8 => {
                    let mut count = [0; 4];
                    file.read_exact(&mut count)?;
                    return Ok(u32::from_be_bytes(count) > 1);
                }
                b"IDAT" | b"IEND" => return Ok(false),
                _ => {
                    file.seek(SeekFrom::Start(end))?;
                }
            }
        }
    } else if signature[..4] == *b"RIFF" && signature[8..] == *b"WEBP" {
        let mut frames = 0;
        while file.stream_position()? <= len.saturating_sub(8) {
            let mut chunk = [0; 8];
            file.read_exact(&mut chunk)?;
            let n = u64::from(u32::from_le_bytes(chunk[4..].try_into().unwrap()));
            let end = file
                .stream_position()?
                .saturating_add(n)
                .saturating_add(n % 2);
            if end > len {
                return Ok(false);
            }
            if &chunk[..4] == b"ANMF" {
                frames += 1;
                if frames > 1 {
                    return Ok(true);
                }
            }
            file.seek(SeekFrom::Start(end))?;
        }
    } else if signature[..2] == *b"II" || signature[..2] == *b"MM" {
        let little = signature[..2] == *b"II";
        let u16_at = |b: [u8; 2]| {
            if little {
                u16::from_le_bytes(b)
            } else {
                u16::from_be_bytes(b)
            }
        };
        let u32_at = |b: [u8; 4]| {
            if little {
                u32::from_le_bytes(b)
            } else {
                u32::from_be_bytes(b)
            }
        };
        let u64_at = |b: [u8; 8]| {
            if little {
                u64::from_le_bytes(b)
            } else {
                u64::from_be_bytes(b)
            }
        };
        let (offset, count_size, entry_size, next_size) =
            match u16_at(signature[2..4].try_into().unwrap()) {
                42 => (
                    u64::from(u32_at(signature[4..8].try_into().unwrap())),
                    2,
                    12,
                    4,
                ),
                43 if u16_at(signature[4..6].try_into().unwrap()) == 8
                    && signature[6..8] == [0, 0] =>
                {
                    file.seek(SeekFrom::Start(8))?;
                    let mut offset = [0; 8];
                    file.read_exact(&mut offset)?;
                    (u64_at(offset), 8, 20, 8)
                }
                _ => return Ok(false),
            };
        if offset == 0 || offset.saturating_add(count_size) > len {
            return Ok(false);
        }
        file.seek(SeekFrom::Start(offset))?;
        let count = if count_size == 2 {
            let mut b = [0; 2];
            file.read_exact(&mut b)?;
            u64::from(u16_at(b))
        } else {
            let mut b = [0; 8];
            file.read_exact(&mut b)?;
            u64_at(b)
        };
        let next = offset
            .saturating_add(count_size)
            .saturating_add(count.saturating_mul(entry_size));
        if next.saturating_add(next_size) > len {
            return Ok(false);
        }
        file.seek(SeekFrom::Start(next))?;
        let offset = if next_size == 4 {
            let mut b = [0; 4];
            file.read_exact(&mut b)?;
            u64::from(u32_at(b))
        } else {
            let mut b = [0; 8];
            file.read_exact(&mut b)?;
            u64_at(b)
        };
        return Ok(offset > 0 && offset < len);
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filesystem::ScratchDir;

    // Проверяет распознавание APNG, WebP и TIFF по структуре файла без декодирования пикселей.
    #[test]
    fn detect_apng_webp_and_tiff_without_decoding_pixels() {
        let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let apng = dir.path().join("animation.png");
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.extend_from_slice(&8_u32.to_be_bytes());
        bytes.extend_from_slice(b"acTL");
        bytes.extend_from_slice(&2_u32.to_be_bytes());
        bytes.extend_from_slice(&0_u32.to_be_bytes());
        bytes.extend_from_slice(&0_u32.to_be_bytes());
        std::fs::write(&apng, &bytes).unwrap();
        assert!(multiple_frames(&apng).unwrap());
        bytes[16..20].copy_from_slice(&1_u32.to_be_bytes());
        std::fs::write(&apng, &bytes).unwrap();
        assert!(!multiple_frames(&apng).unwrap());

        let webp = dir.path().join("animation.webp");
        let mut bytes = b"RIFF\x14\0\0\0WEBP".to_vec();
        bytes.extend_from_slice(b"ANMF\0\0\0\0ANMF\0\0\0\0");
        std::fs::write(&webp, bytes).unwrap();
        assert!(multiple_frames(&webp).unwrap());

        let tiff = dir.path().join("pages.tiff");
        let mut bytes = b"II\x2a\0\x08\0\0\0".to_vec();
        bytes.extend_from_slice(&0_u16.to_le_bytes());
        bytes.extend_from_slice(&14_u32.to_le_bytes());
        bytes.extend_from_slice(&0_u16.to_le_bytes());
        bytes.extend_from_slice(&0_u32.to_le_bytes());
        std::fs::write(&tiff, &bytes).unwrap();
        assert!(multiple_frames(&tiff).unwrap());
        bytes[10..14].copy_from_slice(&0_u32.to_le_bytes());
        std::fs::write(&tiff, &bytes).unwrap();
        assert!(!multiple_frames(&tiff).unwrap());
    }
}
