//! Полная свёртка регистра без учёта локали для сравнения строк.
//! Исключения взяты из таблицы CaseFolding Unicode 15.1.
//! Диапазоны чероки и греческих букв обработаны явно.
//! Для остальных символов используется перевод в нижний регистр из стандартной библиотеки.

pub fn push_casefold(ch: char, output: &mut String) {
    let code = u32::from(ch);
    match code {
        0x13a0..=0x13f5 => output.push(ch),
        0x13f8..=0x13fd => output.push(char::from_u32(code - 8).unwrap()),
        0xab70..=0xabbf => output.push(char::from_u32(code - 0x97d0).unwrap()),
        0x1f80..=0x1faf => {
            let base = match code {
                0x1f80..=0x1f8f => 0x1f00,
                0x1f90..=0x1f9f => 0x1f20,
                _ => 0x1f60,
            };
            output.push(char::from_u32(base + (code & 7)).unwrap());
            output.push('\u{3b9}');
        }
        0xb5 => output.push('\u{3bc}'),
        0xdf => output.push_str("\u{73}\u{73}"),
        0x149 => output.push_str("\u{2bc}\u{6e}"),
        0x17f => output.push('\u{73}'),
        0x1f0 => output.push_str("\u{6a}\u{30c}"),
        0x345 => output.push('\u{3b9}'),
        0x390 => output.push_str("\u{3b9}\u{308}\u{301}"),
        0x3b0 => output.push_str("\u{3c5}\u{308}\u{301}"),
        0x3c2 => output.push('\u{3c3}'),
        0x3d0 => output.push('\u{3b2}'),
        0x3d1 => output.push('\u{3b8}'),
        0x3d5 => output.push('\u{3c6}'),
        0x3d6 => output.push('\u{3c0}'),
        0x3f0 => output.push('\u{3ba}'),
        0x3f1 => output.push('\u{3c1}'),
        0x3f5 => output.push('\u{3b5}'),
        0x587 => output.push_str("\u{565}\u{582}"),
        0x1c80 => output.push('\u{432}'),
        0x1c81 => output.push('\u{434}'),
        0x1c82 => output.push('\u{43e}'),
        0x1c83 => output.push('\u{441}'),
        0x1c84 => output.push('\u{442}'),
        0x1c85 => output.push('\u{442}'),
        0x1c86 => output.push('\u{44a}'),
        0x1c87 => output.push('\u{463}'),
        0x1c88 => output.push('\u{a64b}'),
        0x1e96 => output.push_str("\u{68}\u{331}"),
        0x1e97 => output.push_str("\u{74}\u{308}"),
        0x1e98 => output.push_str("\u{77}\u{30a}"),
        0x1e99 => output.push_str("\u{79}\u{30a}"),
        0x1e9a => output.push_str("\u{61}\u{2be}"),
        0x1e9b => output.push('\u{1e61}'),
        0x1e9e => output.push_str("\u{73}\u{73}"),
        0x1f50 => output.push_str("\u{3c5}\u{313}"),
        0x1f52 => output.push_str("\u{3c5}\u{313}\u{300}"),
        0x1f54 => output.push_str("\u{3c5}\u{313}\u{301}"),
        0x1f56 => output.push_str("\u{3c5}\u{313}\u{342}"),
        0x1fb2 => output.push_str("\u{1f70}\u{3b9}"),
        0x1fb3 => output.push_str("\u{3b1}\u{3b9}"),
        0x1fb4 => output.push_str("\u{3ac}\u{3b9}"),
        0x1fb6 => output.push_str("\u{3b1}\u{342}"),
        0x1fb7 => output.push_str("\u{3b1}\u{342}\u{3b9}"),
        0x1fbc => output.push_str("\u{3b1}\u{3b9}"),
        0x1fbe => output.push('\u{3b9}'),
        0x1fc2 => output.push_str("\u{1f74}\u{3b9}"),
        0x1fc3 => output.push_str("\u{3b7}\u{3b9}"),
        0x1fc4 => output.push_str("\u{3ae}\u{3b9}"),
        0x1fc6 => output.push_str("\u{3b7}\u{342}"),
        0x1fc7 => output.push_str("\u{3b7}\u{342}\u{3b9}"),
        0x1fcc => output.push_str("\u{3b7}\u{3b9}"),
        0x1fd2 => output.push_str("\u{3b9}\u{308}\u{300}"),
        0x1fd3 => output.push_str("\u{3b9}\u{308}\u{301}"),
        0x1fd6 => output.push_str("\u{3b9}\u{342}"),
        0x1fd7 => output.push_str("\u{3b9}\u{308}\u{342}"),
        0x1fe2 => output.push_str("\u{3c5}\u{308}\u{300}"),
        0x1fe3 => output.push_str("\u{3c5}\u{308}\u{301}"),
        0x1fe4 => output.push_str("\u{3c1}\u{313}"),
        0x1fe6 => output.push_str("\u{3c5}\u{342}"),
        0x1fe7 => output.push_str("\u{3c5}\u{308}\u{342}"),
        0x1ff2 => output.push_str("\u{1f7c}\u{3b9}"),
        0x1ff3 => output.push_str("\u{3c9}\u{3b9}"),
        0x1ff4 => output.push_str("\u{3ce}\u{3b9}"),
        0x1ff6 => output.push_str("\u{3c9}\u{342}"),
        0x1ff7 => output.push_str("\u{3c9}\u{342}\u{3b9}"),
        0x1ffc => output.push_str("\u{3c9}\u{3b9}"),
        0xfb00 => output.push_str("\u{66}\u{66}"),
        0xfb01 => output.push_str("\u{66}\u{69}"),
        0xfb02 => output.push_str("\u{66}\u{6c}"),
        0xfb03 => output.push_str("\u{66}\u{66}\u{69}"),
        0xfb04 => output.push_str("\u{66}\u{66}\u{6c}"),
        0xfb05 => output.push_str("\u{73}\u{74}"),
        0xfb06 => output.push_str("\u{73}\u{74}"),
        0xfb13 => output.push_str("\u{574}\u{576}"),
        0xfb14 => output.push_str("\u{574}\u{565}"),
        0xfb15 => output.push_str("\u{574}\u{56b}"),
        0xfb16 => output.push_str("\u{57e}\u{576}"),
        0xfb17 => output.push_str("\u{574}\u{56d}"),
        _ => output.extend(ch.to_lowercase()),
    }
}

pub fn casefold(value: &str) -> String {
    if value.is_ascii() {
        return value.to_ascii_lowercase();
    }
    let mut result = String::with_capacity(value.len());
    for ch in value.chars() {
        push_casefold(ch, &mut result);
    }
    result
}
