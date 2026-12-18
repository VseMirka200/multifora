//! Порядок страниц и отменяемая генерация миниатюр PDF и DOCX.
use crate::controller::Resources;
use multifora_core::{
    formats::{Engine, Format},
    merge::{FileStamp, PageIndex},
};
use multifora_platform::{
    craft::{CraftBridge, CraftOperation, CraftRunner, EngineLocator, InstalledRunner},
    filesystem::ScratchDir,
    metadata::file_stamp,
    worker::Cancellation,
};
use std::{
    collections::HashSet,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender, TrySendError},
    thread,
    time::Duration,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub path: PathBuf,
    pub stamp: FileStamp,
}

pub fn sources(paths: &[PathBuf]) -> io::Result<Vec<Source>> {
    paths
        .iter()
        .map(|path| {
            Ok(Source {
                path: path.clone(),
                stamp: file_stamp(path)?,
            })
        })
        .collect()
}

#[derive(Debug, Default)]
pub struct PageOrder {
    pub pages: Vec<PageIndex>,
    pub selected: HashSet<PageIndex>,
}
impl PageOrder {
    pub fn move_page(&mut self, from: usize, to: usize) {
        if from.max(to) >= self.pages.len() {
            return;
        }
        match from.cmp(&to) {
            std::cmp::Ordering::Less => self.pages[from..=to].rotate_left(1),
            std::cmp::Ordering::Greater => self.pages[to..=from].rotate_right(1),
            std::cmp::Ordering::Equal => {}
        }
    }

    /// Выбор учитывается при наличии двух или более выбранных страниц.
    /// Пустой список обозначает естественный порядок всех страниц.
    pub fn custom_order(&self) -> Vec<PageIndex> {
        if self.selected.len() < 2 {
            return if self.pages.windows(2).all(|pair| pair[0] < pair[1]) {
                Vec::new()
            } else {
                self.pages.clone()
            };
        }
        let pages: Vec<_> = self
            .pages
            .iter()
            .copied()
            .filter(|page| self.selected.contains(page))
            .collect();
        if pages.len() == self.pages.len() && pages.windows(2).all(|pair| pair[0] < pair[1]) {
            Vec::new()
        } else {
            pages
        }
    }
}

pub struct Thumbnail {
    pub index: PageIndex,
    pub png: Vec<u8>,
}

pub enum PreviewEvent {
    Page(Thumbnail),
    Finished(io::Result<()>),
}

pub struct PreviewJob {
    pub events: Receiver<PreviewEvent>,
    pub cancel: Cancellation,
}
impl Drop for PreviewJob {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

fn send(
    sender: &SyncSender<PreviewEvent>,
    mut event: PreviewEvent,
    cancel: &Cancellation,
) -> io::Result<()> {
    loop {
        cancel.checkpoint()?;
        match sender.try_send(event) {
            Ok(()) => return Ok(()),
            Err(TrySendError::Full(value)) => {
                event = value;
                thread::sleep(Duration::from_millis(10));
            }
            Err(TrySendError::Disconnected(_)) => {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "Preview closed"))
            }
        }
    }
}

fn verify(source: &Source) -> io::Result<()> {
    if file_stamp(&source.path)? != source.stamp {
        return Err(io::Error::other(format!(
            "Исходный документ изменился: {}",
            source.path.display()
        )));
    }
    Ok(())
}

fn copy_for_preview(source: &Path, target: &Path, cancel: &Cancellation) -> io::Result<()> {
    let mut source = fs::File::open(source)?;
    let mut target = fs::File::create(target)?;
    let mut buffer = [0; 64 * 1024];
    loop {
        cancel.checkpoint()?;
        let count = source.read(&mut buffer)?;
        if count == 0 {
            return Ok(());
        }
        target.write_all(&buffer[..count])?;
    }
}

pub fn start_preview(resources: Resources, documents: Vec<Source>) -> io::Result<PreviewJob> {
    let (sender, events) = mpsc::sync_channel(8);
    let cancel = Cancellation::default();
    let token = cancel.clone();
    thread::Builder::new()
        .name("multifora-page-preview".into())
        .spawn(move || {
            let result = render(resources, &documents, &token, &sender);
            let _ = send(&sender, PreviewEvent::Finished(result), &token);
        })?;
    Ok(PreviewJob { events, cancel })
}

fn render(
    resources: Resources,
    documents: &[Source],
    cancel: &Cancellation,
    sender: &SyncSender<PreviewEvent>,
) -> io::Result<()> {
    let locator = EngineLocator::new(resources.root.join("engines"), resources.engine_cache)?;
    // Предпросмотр использует уже установленные движки, чтобы избежать неожиданной загрузки.
    // Объединение документов по-прежнему может устанавливать движки по требованию.
    locator.require(Engine::PdfCraft)?;
    if documents
        .iter()
        .any(|source| Format::Docx.matches_path(&source.path))
    {
        locator.require(Engine::WordCraft)?;
    }
    let mut bridge = CraftBridge::new(InstalledRunner { locator });
    render_documents(&mut bridge, documents, cancel, sender)
}

fn render_documents(
    bridge: &mut CraftBridge<impl CraftRunner>,
    documents: &[Source],
    cancel: &Cancellation,
    sender: &SyncSender<PreviewEvent>,
) -> io::Result<()> {
    for (index, source) in documents.iter().enumerate() {
        cancel.checkpoint()?;
        verify(source)?;
        let scratch = ScratchDir::new(&std::env::temp_dir())?;
        let docx = Format::Docx.matches_path(&source.path);
        let input = scratch
            .path()
            .join(if docx { "input.docx" } else { "input.pdf" });
        // Движок может открыть документ без разрешения на удаление. Передаём ему копию.
        copy_for_preview(&source.path, &input, cancel)?;
        verify(source)?;
        let pdf = if docx {
            let path = scratch.path().join("converted.pdf");
            bridge.produce(
                Engine::WordCraft,
                CraftOperation::Convert { input: &input },
                &path,
                cancel,
            )?;
            path
        } else {
            input
        };
        let count = bridge.page_count(Engine::PdfCraft, &pdf, cancel)?;
        for page in 0..count {
            cancel.checkpoint()?;
            verify(source)?;
            let path = scratch.path().join(format!("preview-{index}-{page}.png"));
            bridge.produce(
                Engine::PdfCraft,
                CraftOperation::Render {
                    input: &pdf,
                    page,
                    dpi: 36,
                },
                &path,
                cancel,
            )?;
            let image = image::open(&path)
                .map_err(io::Error::other)?
                .thumbnail(140, 140);
            let mut png = std::io::Cursor::new(Vec::new());
            image
                .write_to(&mut png, image::ImageFormat::Png)
                .map_err(io::Error::other)?;
            fs::remove_file(path)?;
            send(
                sender,
                PreviewEvent::Page(Thumbnail {
                    index: (index, page),
                    png: png.into_inner(),
                }),
                cancel,
            )?;
        }
        verify(source)?;
    }
    for source in documents {
        verify(source)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn preview_engine_lock_allows_deleting_original_document() {
        use multifora_platform::craft::CliOutput;
        use std::{ffi::OsString, os::windows::fs::OpenOptionsExt};

        struct LockingEngine(PathBuf);
        impl CraftRunner for LockingEngine {
            fn run(
                &mut self,
                _engine: Engine,
                args: &[OsString],
                _timeout: Duration,
                _cancel: &Cancellation,
            ) -> io::Result<CliOutput> {
                let mut input = fs::OpenOptions::new()
                    .read(true)
                    .share_mode(0)
                    .open(&args[1])?;
                let mut content = Vec::new();
                input.read_to_end(&mut content)?;
                assert_eq!(content, b"example document");
                fs::remove_file(&self.0)?;
                drop(input);
                Err(io::Error::from(io::ErrorKind::Interrupted))
            }
        }

        let scratch = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let (sender, _events) = mpsc::sync_channel(1);
        for name in ["original.pdf", "original.docx"] {
            let path = scratch.path().join(name);
            fs::write(&path, b"example document").unwrap();
            let documents = sources(std::slice::from_ref(&path)).unwrap();
            let mut bridge = CraftBridge::new(LockingEngine(path.clone()));
            let error =
                render_documents(&mut bridge, &documents, &Cancellation::default(), &sender)
                    .unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::Interrupted, "{name}: {error}");
            assert!(!path.exists());
        }
    }

    #[test]
    fn original_order_is_whole_document_and_single_selection_does_not_limit() {
        let mut order = PageOrder {
            pages: vec![(0, 0), (0, 1), (1, 0)],
            ..Default::default()
        };
        assert!(order.custom_order().is_empty());
        order.selected.insert((0, 1));
        assert!(order.custom_order().is_empty());
        order.selected.insert((1, 0));
        assert_eq!(order.custom_order(), vec![(0, 1), (1, 0)]);
        order.move_page(2, 0);
        assert_eq!(order.custom_order(), vec![(1, 0), (0, 1)]);
        order.selected.clear();
        assert_eq!(order.custom_order(), vec![(1, 0), (0, 0), (0, 1)]);
    }
    #[test]
    fn changed_input_is_rejected() {
        let scratch = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let path = scratch.path().join("source.pdf");
        fs::write(&path, b"first").unwrap();
        let source = sources(std::slice::from_ref(&path)).unwrap().remove(0);
        verify(&source).unwrap();
        fs::write(&path, b"changed length").unwrap();
        assert!(verify(&source).is_err());
    }
}
