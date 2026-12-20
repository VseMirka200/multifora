//! Диапазоны назначенных скалярных значений Unicode 15.1 в виде пар «смещение, длина» формата LEB128.
use std::fmt::Write;

use multifora_core::unicode::push_casefold;

fn read_varint(bytes: &mut impl Iterator<Item = u8>) -> Option<u32> {
    let mut value = 0;
    let mut byte = bytes.next()?;
    for shift in (0..32).step_by(7) {
        value |= u32::from(byte & 127) << shift;
        if byte < 128 {
            return Some(value);
        }
        byte = bytes.next().expect("truncated range");
    }
    panic!("invalid range");
}

// Проверяет сопоставление регистра всех назначенных символов Unicode по архивному эталону.
#[test]
fn assigned_scalars_match_archived_casefold() {
    let mut bytes = include_bytes!("fixtures/unicode-15.1-ranges.bin")
        .iter()
        .copied();
    let mut next = 0;
    let mut count = 0;
    let mut hash = 0xcbf29ce484222325_u64;
    let mut folded = String::new();
    let mut line = String::new();
    while let Some(gap) = read_varint(&mut bytes) {
        let length = read_varint(&mut bytes).unwrap();
        let first = next + gap;
        next = first + length;
        for value in first..next {
            folded.clear();
            line.clear();
            push_casefold(char::from_u32(value).unwrap(), &mut folded);
            for (index, ch) in folded.chars().enumerate() {
                if index != 0 {
                    line.push(',');
                }
                write!(&mut line, "{:x}", u32::from(ch)).unwrap();
            }
            for byte in line.bytes().chain(*b"\n") {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
            }
            count += 1;
        }
    }
    assert_eq!(count, 287346);
    assert_eq!(hash, 0xd5d566351e416e62);
}
