use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

pub(super) fn multiple(path: &Path, format: &str) -> io::Result<bool> {
    let mut file = File::open(path)?;
    match format {
        "PNG" => png(&mut file),
        "WEBP" => webp(&mut file),
        "TIFF" => tiff(&mut file),
        "JPG" | "JPEG" => jpeg(&mut file),
        _ => Ok(false),
    }
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Не удалось определить число кадров изображения",
    )
}

fn read<const N: usize>(file: &mut File) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn png(file: &mut File) -> io::Result<bool> {
    if read::<8>(file)? != *b"\x89PNG\r\n\x1a\n" {
        return Err(invalid());
    }
    loop {
        let length = u32::from_be_bytes(read(file)?);
        match &read::<4>(file)? {
            b"acTL" if length == 8 => return Ok(u32::from_be_bytes(read(file)?) > 1),
            b"acTL" => return Err(invalid()),
            b"IDAT" | b"IEND" => return Ok(false),
            _ => file.seek_relative(i64::from(length) + 4)?,
        }
    }
}

fn webp(file: &mut File) -> io::Result<bool> {
    let header = read::<16>(file)?;
    if &header[..4] != b"RIFF" || &header[8..12] != b"WEBP" {
        return Err(invalid());
    }
    match &header[12..] {
        b"VP8X" => {
            if u32::from_le_bytes(read(file)?) != 10 {
                return Err(invalid());
            }
            Ok(read::<1>(file)?[0] & 0x02 != 0)
        }
        b"VP8 " | b"VP8L" => Ok(false),
        _ => Err(invalid()),
    }
}

fn tiff(file: &mut File) -> io::Result<bool> {
    let little = match &read::<2>(file)? {
        b"II" => true,
        b"MM" => false,
        _ => return Err(invalid()),
    };
    let u16 = if little {
        u16::from_le_bytes
    } else {
        u16::from_be_bytes
    };
    let u32 = if little {
        u32::from_le_bytes
    } else {
        u32::from_be_bytes
    };
    let u64 = if little {
        u64::from_le_bytes
    } else {
        u64::from_be_bytes
    };
    match u16(read(file)?) {
        42 => {
            let first = u32(read(file)?);
            if first < 8 {
                return Err(invalid());
            }
            file.seek(SeekFrom::Start(u64::from(first)))?;
            let count = u16(read(file)?);
            file.seek_relative(i64::from(count) * 12)?;
            Ok(u32(read(file)?) != 0)
        }
        43 => {
            if u16(read(file)?) != 8 || u16(read(file)?) != 0 {
                return Err(invalid());
            }
            let first = u64(read(file)?);
            if first < 16 {
                return Err(invalid());
            }
            file.seek(SeekFrom::Start(first))?;
            let count = u64(read(file)?);
            let bytes = count
                .checked_mul(20)
                .and_then(|bytes| i64::try_from(bytes).ok())
                .ok_or_else(invalid)?;
            file.seek_relative(bytes)?;
            Ok(u64(read(file)?) != 0)
        }
        _ => Err(invalid()),
    }
}

fn jpeg(file: &mut File) -> io::Result<bool> {
    if read::<2>(file)? != [0xff, 0xd8] {
        return Err(invalid());
    }
    loop {
        if read::<1>(file)?[0] != 0xff {
            return Err(invalid());
        }
        let mut marker = read::<1>(file)?[0];
        while marker == 0xff {
            marker = read::<1>(file)?[0];
        }
        match marker {
            0xda | 0xd9 => return Ok(false),
            0x01 => continue,
            _ => {}
        }
        let length = i64::from(u16::from_be_bytes(read(file)?));
        if length < 2 {
            return Err(invalid());
        }
        if marker == 0xe2 && length >= 6 {
            if read::<4>(file)? == *b"MPF\0" {
                return Ok(true);
            }
            file.seek_relative(length - 6)?;
        } else {
            file.seek_relative(length - 2)?;
        }
    }
}
