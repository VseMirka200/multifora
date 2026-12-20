//! Контрольная сумма архивного реестра форматов.
use std::{fmt::Write, path::Path};

use multifora_core::formats::{
    known_extensions, route, Category, CompressionKind, FileType, Format,
};

// Проверяет соответствие параметров реестра архивному эталону интеграции.
#[test]
fn registry_matches_archived_contract() {
    let mut output = String::new();
    macro_rules! record {
        ($($arg:tt)*) => {
            writeln!(&mut output, $($arg)*).unwrap()
        };
    }
    for format in Format::ALL {
        record!(
            "format|{}|{}|{}",
            format.label(),
            format.extensions().join(","),
            format.suffix()
        );
    }
    for category in Category::ALL {
        let labels = |formats: &[Format]| {
            formats
                .iter()
                .map(|format| format.label())
                .collect::<Vec<_>>()
                .join(",")
        };
        record!(
            "category|{}|{}|{}",
            category.id(),
            labels(category.sources()),
            labels(category.targets())
        );
        for source in Format::ALL {
            record!(
                "targets|{}|{}|{}",
                category.id(),
                source.label(),
                labels(&category.compatible_targets(source))
            );
        }
    }
    for category in std::iter::once(None).chain(Category::ALL.into_iter().map(Some)) {
        for source in Format::ALL {
            for target in Format::ALL {
                let (engine, operation) = route(source, target, category)
                    .map_or(("-", "-"), |r| (r.engine.id(), r.operation.id()));
                record!(
                    "route|{}|{}|{}|{}|{}",
                    category.map_or("-", Category::id),
                    source.label(),
                    target.label(),
                    engine,
                    operation
                );
            }
        }
    }
    for ext in known_extensions() {
        let name = format!("file{ext}");
        let path = Path::new(&name);
        record!(
            "extension|{}|{}|{}|{}",
            ext,
            FileType::from_path(path, true).id(),
            u8::from(CompressionKind::Image.supports(path)),
            u8::from(CompressionKind::Pdf.supports(path))
        );
    }
    assert_eq!(output.lines().count(), 5396);
    let digest = output.bytes().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    });
    assert_eq!(digest, 0xcc42bd786ea5e0ae);
}
