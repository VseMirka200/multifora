use multifora_core::{
    files::formats::{Category, Format},
    operations::{CompressionRequest, ConversionOutputMode, ConversionRequest},
};

use crate::queue::Queue;

/// Предпросмотр использует исходную папку, режим вывода и выбранный формат.
/// Строки вне области операции сохраняют исходные значения.
pub fn refresh_conversion_preview(queue: &mut Queue, req: &ConversionRequest) {
    queue.reset_previews();
    let (ids, _) = queue.selected_ids(true, true);
    for id in ids {
        let row = queue.row(id).expect("selection references a current row");
        if req.route(&row.item.path).is_some() {
            let folder = if req.output_mode == ConversionOutputMode::Ask {
                row.item.folder.clone()
            } else {
                req.output_mode.directory(&row.item.folder, &req.output_dir)
            };
            let preview = queue
                .preview_mut(id)
                .expect("selection references a current row");
            preview.conversion_target = Some(req.target_format);
            preview.folder = folder;
        }
    }
}

pub fn refresh_compression_preview(queue: &mut Queue, req: &CompressionRequest) {
    queue.reset_previews();
    let (ids, _) = queue.selected_ids(true, true);
    for id in ids {
        let row = queue.row(id).expect("selection references a current row");
        if !req.compression_type.supports(&row.item.path) {
            continue;
        }
        let folder = req.directory(&row.item.folder).to_owned();
        queue
            .preview_mut(id)
            .expect("selection references a current row")
            .folder = folder;
    }
}

/// Возвращает форматы выбранных строк без повторов, в порядке реестра.
pub fn source_formats(queue: &Queue, category: Category) -> Vec<Format> {
    let (formats, _) = queue.selected_source_formats();
    category
        .sources()
        .iter()
        .copied()
        .filter(|format| formats.contains(format))
        .collect()
}
