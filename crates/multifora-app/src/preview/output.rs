use multifora_core::{
    files::formats::{route_for_path, Category, CompressionKind, Format},
    operations::{CompressionRequest, ConversionOutputMode, ConversionRequest, ImageOutputMode},
};

use crate::queue::Queue;

/// Предпросмотр использует исходную папку, режим вывода и выбранный формат.
/// Строки вне области операции сохраняют исходные значения.
pub fn refresh_conversion_preview(queue: &mut Queue, req: &ConversionRequest) {
    queue.reset_previews();
    let (ids, _) = queue.selected_ids(true, true);
    for id in ids {
        let row = queue
            .row_mut(id)
            .expect("selection references a current row");
        if route_for_path(&row.item.path, req.target_format, Some(req.conversion_type)).is_some()
            && req
                .source_format
                .is_none_or(|format| format.matches_path(&row.item.path))
        {
            row.preview.conversion_target = Some(req.target_format);
            row.preview.folder = if req.output_mode == ConversionOutputMode::Ask {
                row.item.folder.clone()
            } else {
                req.output_mode.directory(&row.item.folder, &req.output_dir)
            };
        }
    }
}

pub fn refresh_compression_preview(queue: &mut Queue, req: &CompressionRequest) {
    queue.reset_previews();
    let (ids, _) = queue.selected_ids(true, true);
    for id in ids {
        let row = queue
            .row_mut(id)
            .expect("selection references a current row");
        if !req.compression_type.supports(&row.item.path) {
            continue;
        }
        row.preview.folder = match req.compression_type {
            CompressionKind::Image
                if req.image_output_mode == ImageOutputMode::Custom
                    && !req.image_output_dir.as_os_str().is_empty() =>
            {
                req.image_output_dir.clone()
            }
            CompressionKind::Pdf
                if !req.replace_pdf && !req.pdf_output_dir.as_os_str().is_empty() =>
            {
                req.pdf_output_dir.clone()
            }
            _ => row.item.folder.clone(),
        };
    }
}

/// Возвращает форматы выбранных строк без повторов, в порядке реестра.
pub fn source_formats(queue: &Queue, category: Category) -> Vec<Format> {
    let files = queue.selected_files(false, true);
    category
        .sources()
        .iter()
        .copied()
        .filter(|format| files.iter().any(|file| format.matches_path(&file.path)))
        .collect()
}
