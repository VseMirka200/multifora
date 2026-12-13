//! Machine-readable comparison with the original Python registry in migration CI.
use std::path::Path;

use multifora_core::formats::{
    known_extensions, route, Category, CompressionKind, FileType, Format,
};

fn main() {
    for format in Format::ALL {
        println!(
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
        println!(
            "category|{}|{}|{}",
            category.id(),
            labels(category.sources()),
            labels(category.targets())
        );
        for source in Format::ALL {
            println!(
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
                println!(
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
        println!(
            "extension|{}|{}|{}|{}",
            ext,
            FileType::from_path(path, true).id(),
            u8::from(CompressionKind::Image.supports(path)),
            u8::from(CompressionKind::Pdf.supports(path))
        );
    }
}
